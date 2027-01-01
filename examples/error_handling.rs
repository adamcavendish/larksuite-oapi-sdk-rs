//! Classify a single write using only the SDK's public error types.
use larksuite_oapi_sdk_rs::{CodeError, LarkError, SubmissionState, TimeoutPhase, TransportError};

#[derive(Debug, PartialEq, Eq)]
enum Advice {
    CheckPermissions(i64),
    InspectRejection(Option<i64>),
    Wait,
    CheckRequest,
    Reconcile,
}

fn advice(error: &LarkError, permission_codes: &[i64]) -> Advice {
    match error.submission_state() {
        SubmissionState::Unconfirmed | SubmissionState::InvalidReceipt => Advice::Reconcile,
        SubmissionState::NotSubmitted if error.is_timeout() && error.is_retryable() => Advice::Wait,
        SubmissionState::NotSubmitted => Advice::CheckRequest,
        SubmissionState::Rejected if error.is_rate_limited() => Advice::Wait,
        SubmissionState::Rejected => match error.api_code() {
            Some(code) if permission_codes.contains(&code) => Advice::CheckPermissions(code),
            other => Advice::InspectRejection(other),
        },
        _ => Advice::Reconcile,
    }
}

fn main() {
    // Supply only permission codes documented for the operation you called.
    let permission_codes = &[];
    let rejection = LarkError::from(CodeError::new(42, "example rejection").with_log_id("example"));
    let timeout = |phase| {
        LarkError::from(TransportError::Timeout {
            phase,
            io: None,
            status: None,
            log_id: None,
        })
    };
    for error in [
        rejection,
        timeout(TimeoutPhase::Connect),
        timeout(TimeoutPhase::Read),
    ] {
        println!(
            "HTTP {:?}, platform code {:?}, log ID {:?}, advice {:?}",
            error.status(),
            error.api_code(),
            error.log_id(),
            advice(&error, permission_codes)
        );
    }
}
