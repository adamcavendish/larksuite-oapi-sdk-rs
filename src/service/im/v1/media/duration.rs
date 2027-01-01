use crate::LarkError;

fn invalid_duration() -> LarkError {
    LarkError::invalid(
        "duration",
        "expected a positive duration in Ogg Opus or MP4 timing metadata",
    )
}

pub(super) fn infer_audio_duration_ms(data: &[u8]) -> Result<i64, LarkError> {
    opus_milliseconds(data)
        .filter(|ms| *ms > 0)
        .ok_or_else(invalid_duration)
}

// A single Ogg Opus stream uses a 48 kHz granule clock. Skip over lacing
// tables and packets so an OggS byte sequence inside the audio cannot be
// mistaken for the final page. Subtract the pre-skip from the Opus header.
fn opus_milliseconds(mut data: &[u8]) -> Option<i64> {
    let mut stream = None;
    let mut pre_skip = 0;
    loop {
        let page = data.get(..27)?;
        if &page[..4] != b"OggS" || page[4] != 0 {
            return None;
        }
        let segments = usize::from(page[26]);
        let (lacing, packets) = data[27..].split_at_checked(segments)?;
        let size = lacing.iter().map(|n| usize::from(*n)).sum();
        let (payload, rest) = packets.split_at_checked(size)?;
        let serial = u32::from_le_bytes(page[14..18].try_into().ok()?);
        match stream {
            None => {
                if !payload.starts_with(b"OpusHead") {
                    return None;
                }
                pre_skip = i64::from(u16::from_le_bytes(payload.get(10..12)?.try_into().ok()?));
                stream = Some(serial);
            }
            Some(id) if id != serial => return None,
            Some(_) => {}
        }
        if page[5] & 4 != 0 {
            if !rest.is_empty() {
                return None;
            }
            let granule = i64::from_le_bytes(page[6..14].try_into().ok()?);
            let samples = granule.checked_sub(pre_skip)?;
            if samples <= 0 {
                return None;
            }
            // Round to the nearest millisecond with no floating point loss.
            return Some(samples / 48 + i64::from(samples % 48 >= 24));
        }
        data = rest;
    }
}

pub(super) fn infer_video_duration_ms(data: &[u8]) -> Result<i64, LarkError> {
    let (timescale, duration) = movie_header(data).ok_or_else(invalid_duration)?;
    if timescale == 0 {
        return Err(invalid_duration());
    }
    let millis = u128::from(duration) * 1000 / u128::from(timescale);
    if millis == 0 {
        return Err(invalid_duration());
    }
    i64::try_from(millis).map_err(|_| {
        LarkError::out_of_range(
            "duration",
            "video duration exceeds the supported millisecond range",
        )
    })
}

fn movie_header(data: &[u8]) -> Option<(u32, u64)> {
    let movie = find_box_payload(data, b"moov")?;
    let header = find_box_payload(movie, b"mvhd")?;
    match header.first()? {
        0 => {
            let duration = read_u32(header, 16)?;
            (duration != u32::MAX).then_some((read_u32(header, 12)?, u64::from(duration)))
        }
        1 => {
            let duration = read_u64(header, 24)?;
            (duration != u64::MAX).then_some((read_u32(header, 20)?, duration))
        }
        _ => None,
    }
}

// Keep each read inside its containing MP4 box. A truncated movie header
// must not consume timing fields from the next box.
fn find_box_payload<'a>(mut data: &'a [u8], target: &[u8; 4]) -> Option<&'a [u8]> {
    loop {
        let name = data.get(4..8)?;
        let (header, size) = match read_u32(data, 0)? {
            0 => (8, data.len()),
            1 => (16, usize::try_from(read_u64(data, 8)?).ok()?),
            size => (8, usize::try_from(size).ok()?),
        };
        let payload = data.get(header..size)?;
        if name == target {
            return Some(payload);
        }
        data = &data[size..];
    }
}

fn read_u32(data: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_be_bytes(
        data.get(offset..offset + 4)?.try_into().ok()?,
    ))
}

fn read_u64(data: &[u8], offset: usize) -> Option<u64> {
    Some(u64::from_be_bytes(
        data.get(offset..offset + 8)?.try_into().ok()?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(granule: i64, flags: u8, payload: &[u8]) -> Vec<u8> {
        let mut data = vec![0; 28];
        data[..4].copy_from_slice(b"OggS");
        data[5] = flags;
        data[6..14].copy_from_slice(&granule.to_le_bytes());
        data[26] = 1;
        data[27] = payload.len().try_into().unwrap();
        data.extend_from_slice(payload);
        data
    }

    #[test]
    fn opus_uses_the_final_page_and_excludes_pre_skip() {
        let mut data = page(
            0,
            2,
            b"OpusHead\x01\x01\x38\x01\x80\xbb\x00\x00\x00\x00\x00",
        );
        let mut payload = vec![0; 64];
        payload[..4].copy_from_slice(b"OggS");
        data.extend(page(48_312, 4, &payload));
        assert_eq!(infer_audio_duration_ms(&data).unwrap(), 1000);
        data.pop();
        assert!(infer_audio_duration_ms(&data).is_err());
    }

    #[test]
    fn opus_rejects_empty_negative_or_unfinished_timings() {
        for (granule, flags) in [(0, 4), (-1, 4), (312, 4), (48_312, 0)] {
            let mut data = page(
                0,
                2,
                b"OpusHead\x01\x01\x38\x01\x80\xbb\x00\x00\x00\x00\x00",
            );
            data.extend(page(granule, flags, b"audio"));
            assert!(infer_audio_duration_ms(&data).is_err());
        }
    }

    fn movie(version: u8, timescale: u32, duration: u64) -> Vec<u8> {
        let mut header = vec![0; if version == 1 { 20 } else { 12 }];
        header[0] = version;
        header.extend(timescale.to_be_bytes());
        if version == 1 {
            header.extend(duration.to_be_bytes());
        } else {
            header.extend(u32::try_from(duration).unwrap().to_be_bytes());
        }
        let size = u32::try_from(header.len()).unwrap() + 8;
        let mut data = Vec::from((size + 8).to_be_bytes());
        data.extend(b"moov");
        data.extend(size.to_be_bytes());
        data.extend(b"mvhd");
        data.extend(header);
        data
    }

    #[test]
    fn movie_duration_uses_both_versions_and_checked_integer_conversion() {
        assert_eq!(
            infer_video_duration_ms(&movie(0, 1000, 5000)).unwrap(),
            5000
        );
        assert_eq!(
            infer_video_duration_ms(&movie(1, 1000, 9_007_199_254_740_993)).unwrap(),
            9_007_199_254_740_993
        );
        let error = infer_video_duration_ms(&movie(1, 1, u64::MAX - 1)).unwrap_err();
        assert!(
            matches!(error,LarkError::IllegalParam(field) if field.field=="duration" && field.kind==crate::ParameterKind::OutOfRange)
        );
    }

    #[test]
    fn rejects_invalid_movie_timescales_versions_and_truncated_headers() {
        let mut truncated = movie(0, 1, 7);
        truncated[8..12].copy_from_slice(&24u32.to_be_bytes());
        for data in [
            movie(0, 0, 1),
            movie(2, 1, 1),
            movie(1, 1, u64::MAX),
            movie(0, 1, 0),
            truncated,
        ] {
            assert!(
                matches!(infer_video_duration_ms(&data),Err(LarkError::IllegalParam(field)) if field.field=="duration" && field.kind==crate::ParameterKind::Invalid)
            );
        }
    }
}
