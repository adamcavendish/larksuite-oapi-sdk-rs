use serde::{Deserialize, Serialize};

use crate::config::Config;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{
    DownloadResp, EmptyResp, PageQuery, RestRequest, is_unsafe_token_char, validate_path_id,
    validate_user_json, validate_user_or_tenant, validate_user_or_tenant_json,
};
use crate::service::event_subscription::change_subscription;
use crate::transport::SensitiveResource;

mod artifacts;
mod clip;
mod search;
mod transcript_edits;
pub use artifacts::*;
pub use clip::{ClipMinuteResp, ClipMinuteRespData, ClipRange};
pub use search::*;
pub use transcript_edits::*;

// ── Domain types ──

#[derive(Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct MinutesInfo {
    #[serde(default, alias = "token", skip_serializing_if = "Option::is_none")]
    pub minutes_token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, alias = "title", skip_serializing_if = "Option::is_none")]
    pub topic: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub create_time: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner_type: Option<i32>,
    /// Cover image URL when available.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
    /// Duration in milliseconds, as returned by the platform.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration: Option<String>,
    /// Meeting note ID for [crate::service::vc::NoteResource::get].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note_id: Option<String>,
}

redacted_debug!(MinutesInfo);

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct MinutesParticipant {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub open_id: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct MinutesTranscript {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phrases: Option<Vec<TranscriptPhrase>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct TranscriptPhrase {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pid: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_time: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_time: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speaker: Option<MinutesParticipant>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub words: Option<Vec<crate::JsonValue>>,
}

/// Access requested from the Minutes owner.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum RequestedPermission {
    /// Ask to view the Minutes.
    View,
    /// Ask to edit the Minutes.
    Edit,
}

/// One change to the to-do list of a Minutes recording.
#[derive(Clone, Copy, Serialize)]
#[serde(tag = "operation", rename_all = "lowercase")]
#[non_exhaustive]
pub enum TodoOperation<'a> {
    /// Add a new to-do.
    Add {
        /// Nonblank plain text.
        content: &'a str,
        /// Whether the new to-do is already complete.
        is_done: bool,
    },
    /// Replace both the text and completion status of an existing to-do.
    Update {
        /// ID from the recording's `minute_todos` list.
        todo_id: &'a str,
        /// Nonblank replacement text.
        content: &'a str,
        /// Whether the to-do is now complete.
        is_done: bool,
    },
    /// Remove an existing to-do.
    Delete {
        /// ID from the recording's `minute_todos` list.
        todo_id: &'a str,
    },
}

impl TodoOperation<'_> {
    fn validate(&self, index: usize) -> Result<(), LarkError> {
        let field = match self {
            Self::Add { content, .. } | Self::Update { content, .. }
                if content.trim().is_empty() =>
            {
                "content"
            }
            Self::Update { todo_id, .. } | Self::Delete { todo_id }
                if todo_id.trim().is_empty() =>
            {
                "todo_id"
            }
            _ => return Ok(()),
        };
        Err(LarkError::missing(
            "todo_items",
            format!("todo_items[{index}].{field} must not be blank"),
        ))
    }
}

// ── Response wrappers ──

/// Result of submitting an existing Drive file for transcription.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct UploadMinutesRespData {
    /// The original link, including any query string and fragment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub minute_url: Option<String>,
}

impl UploadMinutesRespData {
    /// Extract a token suitable for [MinutesResource::get] from a Minutes link.
    /// An unrecognized link is still available in [Self::minute_url].
    pub fn minute_token(&self) -> Option<String> {
        minute_token_from_url(self.minute_url.as_deref()?)
    }
}

pub(in crate::service) fn minute_token_from_url(link: &str) -> Option<String> {
    let url = url::Url::parse(link).ok()?;
    if !matches!(url.scheme(), "https" | "http") {
        return None;
    }
    let mut segments = url.path_segments()?;
    segments.find(|part| *part == "minutes")?;
    let token = percent_encoding::percent_decode_str(segments.next()?)
        .decode_utf8()
        .ok()?;
    // The detail and download APIs use lowercase alphanumeric minute tokens.
    if token.is_empty()
        || !token
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
    {
        return None;
    }
    Some(token.into_owned())
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct MinutesInfoData {
    #[serde(default, alias = "minute", skip_serializing_if = "Option::is_none")]
    pub minutes: Option<MinutesInfo>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ParticipantListData {
    #[serde(default)]
    pub participants: Vec<MinutesParticipant>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_more: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct TranscriptData {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transcript: Option<MinutesTranscript>,
}

impl_resp!(UploadMinutesResp, UploadMinutesRespData);
impl_resp!(GetMinutesResp, MinutesInfoData, redacted);
impl_resp!(ListParticipantResp, ParticipantListData);
impl_resp!(GetTranscriptResp, TranscriptData);

#[derive(Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct MinuteMediaData {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media: Option<crate::JsonValue>,
    /// Original pre-signed URL. Keep the signature private and check for an
    /// empty value before use. The SDK does not follow this link.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub download_url: Option<String>,
}

redacted_debug!(MinuteMediaData);

#[derive(Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct MinuteStatisticsData {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub statistics: Option<crate::JsonValue>,
}

redacted_debug!(MinuteStatisticsData);

/// Viewing counts and visitors for one recording.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct MinuteStatistics {
    /// Unique viewers, including an explicit "0".
    pub user_view_count: Option<String>,
    /// Total page views, as a decimal string.
    pub page_view_count: Option<String>,
    /// Visitors in server order. An omitted list differs from an empty one.
    pub user_view_list: Option<Vec<MinuteUserView>>,
}

/// The latest visit reported for a user.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct MinuteUserView {
    /// Viewer in the requested user ID namespace.
    pub user_id: Option<String>,
    /// Time of the latest view in Unix milliseconds.
    pub view_time: Option<String>,
}

redacted_debug!(MinuteStatistics);
redacted_debug!(MinuteUserView);

impl MinuteStatisticsData {
    /// Decode the existing statistics without another request. Missing or null
    /// statistics yield `None`. Malformed values return [LarkError::InvalidMinuteStatistics]
    /// without exposing visitor information. The original JSON remains available.
    pub fn typed_statistics(&self) -> Result<Option<MinuteStatistics>, LarkError> {
        let Some(value) = self.statistics.as_ref() else {
            return Ok(None);
        };
        // Serde also accepts positional arrays for structs. These wire objects
        // have named fields, so an empty array must not become an empty record.
        let raw = value.as_value();
        if !raw.is_object()
            || raw
                .get("user_view_list")
                .and_then(|list| list.as_array())
                .is_some_and(|views| views.iter().any(|view| !view.is_object()))
        {
            return Err(LarkError::InvalidMinuteStatistics);
        }
        MinuteStatistics::deserialize(raw)
            .map(Some)
            .map_err(|_| LarkError::InvalidMinuteStatistics)
    }
}

impl_resp!(GetMinuteMediaResp, MinuteMediaData, redacted);
impl_resp!(GetMinuteStatisticsResp, MinuteStatisticsData, redacted);

// -- Query parameter types --

#[derive(Debug, Clone, Copy)]
pub struct GetMinutesQuery<'a> {
    pub minutes_token: &'a str,
    pub user_id_type: Option<&'a str>,
}

impl<'a> GetMinutesQuery<'a> {
    pub fn new(minutes_token: &'a str) -> Self {
        Self {
            minutes_token,
            user_id_type: None,
        }
    }

    pub fn user_id_type(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.user_id_type = value.into();
        self
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ListParticipantQuery<'a> {
    pub minutes_token: &'a str,
    pub user_id_type: Option<&'a str>,
    pub page: PageQuery<'a>,
}

impl<'a> ListParticipantQuery<'a> {
    pub fn new(minutes_token: &'a str) -> Self {
        Self {
            minutes_token,
            user_id_type: None,
            page: PageQuery::new(),
        }
    }

    pub fn user_id_type(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.user_id_type = value.into();
        self
    }

    pub fn page(mut self, page: PageQuery<'a>) -> Self {
        self.page = page;
        self
    }
}

#[derive(Debug, Clone, Copy)]
pub struct GetTranscriptQuery<'a> {
    pub minutes_token: &'a str,
    pub need_speaker: Option<bool>,
    pub need_timestamp: Option<bool>,
    pub file_format: Option<&'a str>,
}

impl<'a> GetTranscriptQuery<'a> {
    pub fn new(minutes_token: &'a str) -> Self {
        Self {
            minutes_token,
            need_speaker: None,
            need_timestamp: None,
            file_format: None,
        }
    }

    pub fn need_speaker(mut self, value: impl Into<Option<bool>>) -> Self {
        self.need_speaker = value.into();
        self
    }

    pub fn need_timestamp(mut self, value: impl Into<Option<bool>>) -> Self {
        self.need_timestamp = value.into();
        self
    }

    pub fn file_format(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.file_format = value.into();
        self
    }
}

#[derive(Debug, Clone, Copy)]
pub struct GetMinuteStatisticsQuery<'a> {
    pub minutes_token: &'a str,
    pub user_id_type: Option<&'a str>,
}

impl<'a> GetMinuteStatisticsQuery<'a> {
    pub fn new(minutes_token: &'a str) -> Self {
        Self {
            minutes_token,
            user_id_type: None,
        }
    }

    pub fn user_id_type(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.user_id_type = value.into();
        self
    }
}

// ── Resources ──

pub struct MinutesResource<'a> {
    config: &'a Config,
}

fn validate_minute_token(minute_token: &str) -> Result<(), LarkError> {
    validate_path_id("minute_token", minute_token)?;
    if minute_token.chars().any(is_unsafe_token_char) {
        return Err(LarkError::invalid(
            "minute_token",
            "expected a bare minute token",
        ));
    }
    Ok(())
}

impl<'a> MinutesResource<'a> {
    /// Subscribe the current user to Minutes generation events.
    ///
    /// Requires a user token and `minutes:minutes.basic:read`.
    /// Sends one request without retries or redirects.
    pub async fn subscribe_generated(
        &self,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        change_subscription(
            self.config,
            "/open-apis/minutes/v1/minutes/subscription",
            "minutes.minute.generated_v1",
            option,
        )
        .await
    }

    /// Unsubscribe the current user from Minutes generation events.
    ///
    /// Requires a user token and `minutes:minutes.basic:read`.
    /// Sends one request without retries or redirects.
    pub async fn unsubscribe_generated(
        &self,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        change_subscription(
            self.config,
            "/open-apis/minutes/v1/minutes/unsubscription",
            "minutes.minute.generated_v1",
            option,
        )
        .await
    }

    /// Ask the owner for access to a single Minutes recording.
    ///
    /// Supply a bare minute token and a user or tenant access token with
    /// `minutes:permission:apply`. Approval applies to the requesting user
    /// or, for a tenant token, to the app. Success only confirms submission.
    /// The SDK sends the request once without retries or redirects.
    pub async fn apply_permission(
        &self,
        minute_token: &str,
        perm: RequestedPermission,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        validate_minute_token(minute_token)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/minutes/v1/minutes/:minute_token/permissions/apply",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .path_param("minute_token", minute_token)
        .json_body(&serde_json::json!({"perm": perm}))?
        .without_replay()
        .send_empty()
        .await
    }

    /// Change the title of one Minutes recording.
    ///
    /// Requires a user token with `minutes:minutes:update` and edit access.
    /// Supply a bare minute token and a nonblank title. The SDK sends the
    /// original text once, without retries, redirects or permission requests.
    /// Platform error `2091005` indicates missing edit access.
    pub async fn update_topic(
        &self,
        minute_token: &str,
        topic: &str,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        validate_user_json(self.config, option)?;
        validate_minute_token(minute_token)?;
        if topic.trim().is_empty() {
            return Err(LarkError::missing("topic", "topic must not be blank"));
        }

        #[derive(Serialize)]
        struct UpdateTopic<'a> {
            topic: &'a str,
        }

        RestRequest::new(
            self.config,
            http::Method::PATCH,
            "/open-apis/minutes/v1/minutes/:minute_token",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("minute_token", minute_token)
        .json_body(&UpdateTopic { topic })?
        .without_replay()
        .send_empty()
        .await
    }

    /// Overwrite the entire AI summary of one Minutes recording.
    ///
    /// Requires a user token with `minutes:minutes:update` and edit access.
    /// Supply a bare minute token and nonblank text. The SDK preserves Markdown
    /// whitespace and sends one write without a prior read, permission request,
    /// retry or redirect. Platform error `2091008` indicates insufficient quota.
    pub async fn replace_summary(
        &self,
        minute_token: &str,
        summary: &str,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        validate_user_json(self.config, option)?;
        validate_minute_token(minute_token)?;
        if summary.trim().is_empty() {
            return Err(LarkError::missing("summary", "summary must not be blank"));
        }

        #[derive(Serialize)]
        struct ReplaceSummary<'a> {
            summary: &'a str,
        }

        RestRequest::new(
            self.config,
            http::Method::PUT,
            "/open-apis/minutes/v1/minutes/:minute_token/summary",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("minute_token", minute_token)
        .json_body(&ReplaceSummary { summary })?
        .without_replay()
        .send_empty()
        .await
    }

    /// Submit one or more to-do edits in the supplied order.
    ///
    /// Requires a user token with `minutes:minutes:update` and edit access.
    /// Validates the entire batch before sending one request without retries,
    /// redirects or preliminary reads. Success acknowledges the request and
    /// provides no per-item results. After a timeout, check the recording
    /// before resubmitting to avoid adding duplicate to-dos.
    pub async fn edit_todos(
        &self,
        minute_token: &str,
        operations: &[TodoOperation<'_>],
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        validate_user_json(self.config, option)?;
        validate_minute_token(minute_token)?;
        if operations.is_empty() {
            return Err(LarkError::missing(
                "todo_items",
                "todo_items must not be empty",
            ));
        }
        for (index, operation) in operations.iter().enumerate() {
            operation.validate(index)?;
        }

        #[derive(Serialize)]
        struct EditTodos<'a> {
            todo_items: &'a [TodoOperation<'a>],
        }

        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/minutes/v1/minutes/:minute_token/todo",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("minute_token", minute_token)
        .json_body(&EditTodos {
            todo_items: operations,
        })?
        .without_replay()
        .send_empty()
        .await
    }

    /// Generate Minutes from an audio or video file already stored in Drive.
    /// Requires a user access token with `minutes:minutes.upload:write`.
    ///
    /// This call submits only the Drive file token and makes one attempt. Check
    /// Minutes before resubmitting after a timeout to avoid duplicate transcription.
    /// Platform error `2091008` indicates insufficient transcription quota.
    ///
    /// ```no_run
    /// # use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
    /// # async fn example(client: &LarkClient, user_token: String, file_token: &str) -> Result<(), LarkError> {
    /// let option = RequestOption { user_access_token: Some(user_token), ..Default::default() };
    /// let minutes = client.minutes().minutes;
    /// let result = minutes.upload(file_token, &option).await?;
    /// if let Some(data) = result.data {
    ///     let link = data.minute_url.as_deref();
    ///     let token = data.minute_token();
    ///     // Keep the link even if the token cannot be extracted.
    /// #   let _ = (link, token);
    /// }
    /// # Ok(())
    /// # }
    /// ```
    pub async fn upload(
        &self,
        file_token: &str,
        option: &RequestOption,
    ) -> Result<UploadMinutesResp, LarkError> {
        validate_user_json(self.config, option)?;
        validate_path_id("file_token", file_token)?;
        if file_token.split('/').any(|part| part == "..")
            || file_token.contains(['?', '#', '%'])
            || file_token.chars().any(char::is_control)
        {
            return Err(LarkError::invalid_parameter("file_token"));
        }
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/minutes/v1/minutes/upload",
            vec![AccessTokenType::User],
            option,
        )
        .json_body(&serde_json::json!({"file_token": file_token}))?
        .without_replay()
        .send_response::<UploadMinutesRespData, UploadMinutesResp>()
        .await
    }

    /// Read recording details with a user or tenant token and `minutes:minutes.basic:read`.
    pub async fn get(
        &self,
        minutes_token: &str,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<GetMinutesResp, LarkError> {
        self.get_by_query(
            &GetMinutesQuery::new(minutes_token).user_id_type(user_id_type),
            option,
        )
        .await
    }

    pub async fn get_by_query(
        &self,
        query: &GetMinutesQuery<'_>,
        option: &RequestOption,
    ) -> Result<GetMinutesResp, LarkError> {
        validate_minute_token(query.minutes_token)?;
        validate_user_or_tenant_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/minutes/v1/minutes/:minute_token",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .path_param("minute_token", query.minutes_token)
        .query("user_id_type", query.user_id_type)
        .send_response::<MinutesInfoData, GetMinutesResp>()
        .await
    }
}

pub struct ParticipantResource<'a> {
    config: &'a Config,
}

impl<'a> ParticipantResource<'a> {
    pub async fn list(
        &self,
        minutes_token: &str,
        user_id_type: Option<&str>,
        page_size: Option<i32>,
        page_token: Option<&str>,
        option: &RequestOption,
    ) -> Result<ListParticipantResp, LarkError> {
        let query = ListParticipantQuery::new(minutes_token)
            .user_id_type(user_id_type)
            .page(PageQuery::from_parts(page_size, page_token));
        self.list_by_query(&query, option).await
    }

    pub async fn list_by_query(
        &self,
        query: &ListParticipantQuery<'_>,
        option: &RequestOption,
    ) -> Result<ListParticipantResp, LarkError> {
        let path = format!(
            "/open-apis/minutes/v1/minutes/{}/participants",
            query.minutes_token
        );
        RestRequest::new(
            self.config,
            http::Method::GET,
            path,
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .query("user_id_type", query.user_id_type)
        .page_query(query.page)
        .send_response::<ParticipantListData, ListParticipantResp>()
        .await
    }
}

pub struct TranscriptResource<'a> {
    config: &'a Config,
}

impl<'a> TranscriptResource<'a> {
    /// Read a JSON transcript. Use [Self::download_by_query] for TXT or SRT files.
    pub async fn get(
        &self,
        minutes_token: &str,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<GetTranscriptResp, LarkError> {
        let path = format!("/open-apis/minutes/v1/minutes/{minutes_token}/transcript");
        RestRequest::new(
            self.config,
            http::Method::GET,
            path,
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .query("user_id_type", user_id_type)
        .send_response::<TranscriptData, GetTranscriptResp>()
        .await
    }

    /// Read a JSON transcript. Use [Self::download_by_query] for TXT or SRT files.
    pub async fn get_by_query(
        &self,
        query: &GetTranscriptQuery<'_>,
        option: &RequestOption,
    ) -> Result<GetTranscriptResp, LarkError> {
        let path = format!(
            "/open-apis/minutes/v1/minutes/{}/transcript",
            query.minutes_token
        );
        RestRequest::new(
            self.config,
            http::Method::GET,
            path,
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .query("need_speaker", query.need_speaker)
        .query("need_timestamp", query.need_timestamp)
        .query("file_format", query.file_format)
        .send_response::<TranscriptData, GetTranscriptResp>()
        .await
    }

    /// Download a buffered TXT or SRT transcript with a user or tenant token.
    ///
    /// Pass a bare minute token and set [GetTranscriptQuery::file_format] to
    /// `"txt"` or `"srt"`, or omit it for the platform default. The optional
    /// filename is untrusted metadata. Choose a local path before saving.
    pub async fn download_by_query(
        &self,
        query: &GetTranscriptQuery<'_>,
        option: &RequestOption,
    ) -> Result<DownloadResp, LarkError> {
        validate_user_or_tenant(self.config, option)?;
        validate_minute_token(query.minutes_token)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/minutes/v1/minutes/:minute_token/transcript",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .path_param("minute_token", query.minutes_token)
        .query("need_speaker", query.need_speaker)
        .query("need_timestamp", query.need_timestamp)
        .query("file_format", query.file_format)
        .download_checked(SensitiveResource::MinutesTranscript)
        .await
    }
}

pub struct MinuteMediaResource<'a> {
    config: &'a Config,
}

impl<'a> MinuteMediaResource<'a> {
    /// Request a pre-signed media link with a user or tenant token and `minutes:minutes.media:export`.
    pub async fn get(
        &self,
        minutes_token: &str,
        option: &RequestOption,
    ) -> Result<GetMinuteMediaResp, LarkError> {
        validate_minute_token(minutes_token)?;
        validate_user_or_tenant_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/minutes/v1/minutes/:minute_token/media",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .path_param("minute_token", minutes_token)
        .send_response::<MinuteMediaData, GetMinuteMediaResp>()
        .await
    }
}

pub struct MinuteStatisticsResource<'a> {
    config: &'a Config,
}

impl<'a> MinuteStatisticsResource<'a> {
    /// Read viewing statistics with a user or tenant token. See [MinuteStatisticsData::typed_statistics].
    pub async fn get(
        &self,
        minutes_token: &str,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<GetMinuteStatisticsResp, LarkError> {
        self.get_by_query(
            &GetMinuteStatisticsQuery::new(minutes_token).user_id_type(user_id_type),
            option,
        )
        .await
    }

    pub async fn get_by_query(
        &self,
        query: &GetMinuteStatisticsQuery<'_>,
        option: &RequestOption,
    ) -> Result<GetMinuteStatisticsResp, LarkError> {
        validate_minute_token(query.minutes_token)?;
        validate_user_or_tenant_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/minutes/v1/minutes/:minute_token/statistics",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .path_param("minute_token", query.minutes_token)
        .query("user_id_type", query.user_id_type)
        .send_response::<MinuteStatisticsData, GetMinuteStatisticsResp>()
        .await
    }
}

// ── Version struct ──

pub struct V1<'a> {
    pub minutes: MinutesResource<'a>,
    pub participant: ParticipantResource<'a>,
    pub transcript: TranscriptResource<'a>,
    pub minute_media: MinuteMediaResource<'a>,
    pub minute_statistics: MinuteStatisticsResource<'a>,
}

impl<'a> V1<'a> {
    pub fn new(config: &'a Config) -> Self {
        Self {
            minutes: MinutesResource { config },
            participant: ParticipantResource { config },
            transcript: TranscriptResource { config },
            minute_media: MinuteMediaResource { config },
            minute_statistics: MinuteStatisticsResource { config },
        }
    }
}
