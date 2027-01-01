use std::collections::HashSet;

use serde::{Deserialize, Deserializer, Serialize};

use super::{TranscriptResource, validate_minute_token};
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{EmptyResp, RestRequest, is_unsafe_token_char, validate_user_json};

/// A speaker in one recording. Display names can repeat.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct TranscriptSpeaker {
    /// Opaque identifier for [TranscriptResource::replace_speaker].
    pub speaker_id: String,
    /// Display name in the transcript.
    pub name: Option<String>,
}

/// Speakers returned by [TranscriptResource::list_speakers].
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct ListSpeakersRespData {
    /// Entries in server order, including speakers with identical names.
    pub speakers: Option<Vec<TranscriptSpeaker>>,
}

impl_resp!(ListSpeakersResp, ListSpeakersRespData);

/// One text substitution for [TranscriptResource::replace_words].
#[derive(Clone, Copy, Serialize)]
pub struct WordReplacement<'a> {
    source_word: &'a str,
    target_word: &'a str,
}

impl<'a> WordReplacement<'a> {
    /// Trim the source and preserve the target exactly, including an empty string.
    pub fn new(source_word: &'a str, target_word: &'a str) -> Self {
        Self {
            source_word: source_word.trim(),
            target_word,
        }
    }
}

/// The platform's reported outcome for one source word.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct WordReplacementCount {
    /// Match by source word, independent of request order.
    pub source_word: String,
    /// Occurrences replaced. Zero means no matches. A missing count is unknown.
    #[serde(default, deserialize_with = "deserialize_count")]
    pub replace_count: Option<u64>,
}

fn deserialize_count<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<u64>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Count {
        Number(u64),
        Text(String),
    }
    match Option::<Count>::deserialize(deserializer)? {
        Some(Count::Number(n)) => Ok(Some(n)),
        Some(Count::Text(s)) => s.trim().parse().map(Some).map_err(serde::de::Error::custom),
        None => Ok(None),
    }
}

/// Results of [TranscriptResource::replace_words].
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct ReplaceWordsRespData {
    /// Missing or null counts leave the outcome unknown. Check the transcript
    /// before retrying any source whose result is absent.
    pub replace_word_counts: Option<Vec<WordReplacementCount>>,
}

impl_resp!(ReplaceWordsResp, ReplaceWordsRespData);

impl TranscriptResource<'_> {
    /// List speaker IDs and names with a user token and `minutes:minutes:readonly`.
    ///
    /// The official CLI guide identifies this as an internal endpoint.
    /// Availability may vary. The SDK applies the configured read retry policy.
    pub async fn list_speakers(
        &self,
        minute_token: &str,
        option: &RequestOption,
    ) -> Result<ListSpeakersResp, LarkError> {
        validate_user_json(self.config, option)?;
        validate_minute_token(minute_token)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/minutes/v1/minutes/:minute_token/transcript/speakerlist",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("minute_token", minute_token)
        .send_response::<ListSpeakersRespData, ListSpeakersResp>()
        .await
    }

    /// Reassign all utterances of one speaker to a user's `ou_` open ID.
    ///
    /// Pass the opaque ID from [Self::list_speakers]. Requires a user token
    /// with `minutes:minutes:update` and edit access. This sends one write
    /// without a lookup, redirect or retry.
    pub async fn replace_speaker(
        &self,
        minute_token: &str,
        from_speaker_id: &str,
        to_user_id: &str,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        validate_user_json(self.config, option)?;
        validate_minute_token(minute_token)?;
        let from_speaker_id = from_speaker_id.trim();
        let to_user_id = to_user_id.trim();
        if from_speaker_id.is_empty() {
            return Err(LarkError::missing(
                "from_speaker_id",
                "from_speaker_id must not be blank",
            ));
        }
        if !to_user_id.starts_with("ou_")
            || to_user_id.len() == 3
            || to_user_id.chars().any(is_unsafe_token_char)
        {
            return Err(LarkError::invalid(
                "to_user_id",
                "to_user_id must be an open ID",
            ));
        }

        #[derive(Serialize)]
        struct ReplaceSpeaker<'a> {
            from_speaker_id: &'a str,
            to_user_id: &'a str,
        }

        RestRequest::new(
            self.config,
            http::Method::PUT,
            "/open-apis/minutes/v1/minutes/:minute_token/transcript/speaker",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("minute_token", minute_token)
        .query("user_id_type", "open_id")
        .json_body(&ReplaceSpeaker {
            from_speaker_id,
            to_user_id,
        })?
        .without_replay()
        .send_empty()
        .await
    }

    /// Replace words in one transcript with a user token, `minutes:minutes:update`
    /// and edit access. Sources must be nonblank and unique after trimming.
    ///
    /// Sends one batch without redirects or retries. Check the per-word counts
    /// even on success. A batch may match only some sources.
    pub async fn replace_words(
        &self,
        minute_token: &str,
        replacements: &[WordReplacement<'_>],
        option: &RequestOption,
    ) -> Result<ReplaceWordsResp, LarkError> {
        validate_user_json(self.config, option)?;
        validate_minute_token(minute_token)?;
        if replacements.is_empty() {
            return Err(LarkError::missing(
                "replace_words",
                "replace_words must not be empty",
            ));
        }
        let mut sources = HashSet::with_capacity(replacements.len());
        for (index, word) in replacements.iter().enumerate() {
            if word.source_word.is_empty() || !sources.insert(word.source_word) {
                return Err(LarkError::invalid(
                    "replace_words",
                    format!("replace_words[{index}].source_word must be nonblank and unique"),
                ));
            }
        }

        #[derive(Serialize)]
        struct ReplaceWords<'a> {
            minute_token: &'a str,
            replace_words: &'a [WordReplacement<'a>],
        }

        RestRequest::new(
            self.config,
            http::Method::PUT,
            "/open-apis/minutes/v1/minutes/:minute_token/transcript/word",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("minute_token", minute_token)
        .json_body(&ReplaceWords {
            minute_token,
            replace_words: replacements,
        })?
        .without_replay()
        .send_response::<ReplaceWordsRespData, ReplaceWordsResp>()
        .await
    }
}
