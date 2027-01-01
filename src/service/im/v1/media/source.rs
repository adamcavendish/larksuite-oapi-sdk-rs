use std::fs::{File, OpenOptions};
use std::io::{Read, Seek};
#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;

use super::check_size;
use crate::LarkError;

async fn blocking_read(
    read: impl FnOnce() -> Result<Vec<u8>, LarkError> + Send + 'static,
) -> Result<Vec<u8>, LarkError> {
    tokio::task::spawn_blocking(read)
        .await
        .map_err(|error| LarkError::UploadReaderStopped {
            panicked: error.is_panic(),
        })?
}

pub(super) async fn read_path(path: PathBuf, limit: u64) -> Result<Vec<u8>, LarkError> {
    blocking_read(move || {
        let mut options = OpenOptions::new();
        options.read(true);
        #[cfg(unix)]
        {
            // Opening a FIFO for reading otherwise waits for a writer, before
            // the handle can be checked. Never acquire a controlling terminal.
            options.custom_flags(libc::O_NONBLOCK | libc::O_NOCTTY);
        }
        read_file(options.open(path)?, limit)
    })
    .await
}

pub(super) async fn read_handle(file: File, limit: u64) -> Result<Vec<u8>, LarkError> {
    blocking_read(move || read_file(file, limit)).await
}

fn read_file(mut file: File, limit: u64) -> Result<Vec<u8>, LarkError> {
    let metadata = file.metadata()?;
    if !metadata.is_file() {
        return Err(LarkError::invalid("source", "expected a regular file"));
    }
    if metadata.len() > limit {
        return Err(super::oversized());
    }
    file.rewind()?;
    read_limited(file, limit)
}

fn read_limited(reader: impl Read, limit: u64) -> Result<Vec<u8>, LarkError> {
    // A regular file can grow after the metadata check. Probe one more byte
    // to distinguish that case from a file exactly at the bound.
    let mut bytes = Vec::new();
    reader
        .take(limit.saturating_add(1))
        .read_to_end(&mut bytes)?;
    check_size(bytes.len() as u64, limit)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::error::ParameterKind;

    #[test]
    fn growing_input_stops_at_the_first_excess_byte() {
        let mut source = b"123456789".as_slice();
        let error = read_limited(&mut source, 4).unwrap_err();
        assert_eq!(source, b"6789");
        assert!(
            matches!(error, LarkError::IllegalParam(ref field) if field.field == "source" && field.kind == ParameterKind::OutOfRange)
        );
        assert_eq!(read_limited(b"abcd".as_slice(), 4).unwrap(), b"abcd");
    }

    #[tokio::test]
    async fn failed_reader_reports_the_worker_failure_without_its_payload() {
        let error = blocking_read(|| panic!("private reader detail"))
            .await
            .unwrap_err();
        assert!(matches!(
            error,
            LarkError::UploadReaderStopped { panicked: true }
        ));
        assert_eq!(
            error.submission_state(),
            crate::SubmissionState::NotSubmitted
        );
        assert_eq!(error.clone(), error);
        assert_ne!(error, LarkError::UploadReaderStopped { panicked: false });
        assert!(!format!("{error:?} {error}").contains("private"));
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_pending_file_read_leaves_the_runtime_free() {
        let (started, ready) = tokio::sync::oneshot::channel();
        let (release, gate) = std::sync::mpsc::channel();
        let task = tokio::spawn(blocking_read(move || {
            started.send(()).unwrap();
            gate.recv_timeout(Duration::from_secs(3)).unwrap();
            Ok(vec![1])
        }));
        ready.await.unwrap();
        tokio::task::yield_now().await;
        release.send(()).unwrap();
        assert_eq!(task.await.unwrap().unwrap(), [1]);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_fifo_without_a_writer_is_rejected_during_open() {
        let path = std::env::temp_dir().join(format!("sdk-upload-{}", uuid::Uuid::new_v4()));
        let status = std::process::Command::new("mkfifo")
            .arg(&path)
            .status()
            .unwrap();
        assert!(status.success());
        let attempt =
            tokio::time::timeout(Duration::from_secs(2), read_path(path.clone(), 8)).await;
        // Release a blocked open before reporting a timeout on a regression.
        let _release = attempt.is_err().then(|| {
            OpenOptions::new()
                .read(true)
                .write(true)
                .custom_flags(libc::O_NONBLOCK)
                .open(&path)
                .unwrap()
        });
        std::fs::remove_file(path).unwrap();
        let error = attempt.unwrap().unwrap_err();
        assert!(
            matches!(error, LarkError::IllegalParam(ref field) if field.field=="source" && field.kind==ParameterKind::Invalid)
        );
    }
}
