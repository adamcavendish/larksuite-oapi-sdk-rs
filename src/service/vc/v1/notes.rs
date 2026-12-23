use serde::{Deserialize, Serialize};

use super::{GetMeetingResp, MeetingData, MeetingResource, V1};
use crate::config::Config;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{RestRequest, validate_path_id, validate_user_or_tenant_json};

/// Document tokens requested separately from ordinary meeting details.
/// A missing field can indicate insufficient permission. An empty token means
/// the field was visible but the document was unavailable.
#[derive(Clone, Default, Deserialize, Serialize)]
#[non_exhaustive]
pub struct MeetingRelatedArtifacts {
    /// Smart meeting notes document.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note_doc_token: Option<String>,
    /// Verbatim transcript document.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verbatim_doc_token: Option<String>,
}

impl std::fmt::Debug for MeetingRelatedArtifacts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MeetingRelatedArtifacts")
            .finish_non_exhaustive()
    }
}

impl MeetingResource<'_> {
    /// Read meeting information with a user or tenant token. Use the returned
    /// `meeting.note_id`, when present, with [NoteResource::get].
    pub async fn get(
        &self,
        meeting_id: &str,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<GetMeetingResp, LarkError> {
        self.read_meeting(meeting_id, user_id_type, None, option)
            .await
    }

    /// Request just the document tokens with a user or tenant token.
    /// The service returns `data.related_artifacts` instead of `data.meeting`
    /// in this mode. No documents are fetched.
    pub async fn related_artifacts(
        &self,
        meeting_id: &str,
        option: &RequestOption,
    ) -> Result<GetMeetingResp, LarkError> {
        self.read_meeting(meeting_id, None, Some(1), option).await
    }

    async fn read_meeting(
        &self,
        meeting_id: &str,
        user_id_type: Option<&str>,
        query_mode: Option<i32>,
        option: &RequestOption,
    ) -> Result<GetMeetingResp, LarkError> {
        validate_path_id("meeting_id", meeting_id)?;
        validate_user_or_tenant_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/vc/v1/meetings/:meeting_id",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .path_param("meeting_id", meeting_id)
        .query("user_id_type", user_id_type)
        .query("query_mode", query_mode)
        .send_response::<MeetingData, GetMeetingResp>()
        .await
    }
}

/// A document generated from a meeting note.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct NoteArtifact {
    /// 1 identifies the main note and 2 identifies a verbatim transcript.
    pub artifact_type: Option<i32>,
    /// Unix seconds as returned by the service.
    pub create_time: Option<String>,
    /// Document token when visible to the caller.
    pub doc_token: Option<String>,
}

/// A document referenced by the note.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct NoteReference {
    /// Platform reference type, including unknown values.
    pub reference_type: Option<i32>,
    /// Referenced document token.
    pub doc_token: Option<String>,
}

/// Origin of a generated note.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct NoteSource {
    /// Source kind, for example `meeting`.
    pub source_type: Option<String>,
    /// Meeting ID for a meeting source.
    pub source_entity_id: Option<String>,
}

/// Visible note metadata. Artifact and reference lists retain server order.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct Note {
    /// Creator in the requested user ID namespace.
    pub creator_id: Option<String>,
    /// Unix seconds as returned by the service.
    pub create_time: Option<String>,
    /// Generated documents, possibly absent.
    pub artifacts: Option<Vec<NoteArtifact>>,
    /// Documents referenced in the meeting.
    pub references: Option<Vec<NoteReference>>,
    /// Origin when supplied.
    pub note_source: Option<NoteSource>,
    /// 1 means normal and 2 means unified. Unknown codes are preserved.
    pub note_display_type: Option<i32>,
    #[serde(rename = "display_type")]
    legacy_display_type: Option<i32>,
}

impl Note {
    /// Resolve the display type, falling back to the older `display_type` field.
    pub fn display_type(&self) -> Option<i32> {
        self.note_display_type.or(self.legacy_display_type)
    }

    /// Whether this note has the unified layout used by [NoteResource::transcript].
    pub fn is_unified(&self) -> bool {
        self.display_type() == Some(2)
    }

    /// Token of the main note document, when available.
    pub fn note_doc_token(&self) -> Option<&str> {
        self.document_token(1)
    }

    /// Token of a standalone verbatim document, when available.
    pub fn verbatim_doc_token(&self) -> Option<&str> {
        self.document_token(2)
    }

    fn document_token(&self, kind: i32) -> Option<&str> {
        self.artifacts
            .as_ref()?
            .iter()
            .rev()
            .filter(|item| item.artifact_type == Some(kind))
            .find_map(|item| item.doc_token.as_deref())
    }
}

/// Data returned by [NoteResource::get].
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct GetNoteRespData {
    /// The visible note, when present.
    pub note: Option<Note>,
}

impl std::fmt::Debug for GetNoteRespData {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GetNoteRespData").finish_non_exhaustive()
    }
}

impl_resp!(GetNoteResp, GetNoteRespData);

/// Meeting note details, unified transcripts and user subscriptions.
pub struct NoteResource<'a> {
    pub(super) config: &'a Config,
}

impl<'a> V1<'a> {
    /// Read meeting notes or manage note subscriptions.
    pub fn note(&self) -> NoteResource<'a> {
        NoteResource {
            config: self.meeting.config,
        }
    }
}

impl NoteResource<'_> {
    /// Read one note with a user or tenant token and `vc:note:read`.
    /// Pass the note ID from a meeting or a generated note event. No transcript
    /// or referenced document is fetched automatically.
    pub async fn get(
        &self,
        note_id: &str,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<GetNoteResp, LarkError> {
        validate_path_id("note_id", note_id)?;
        validate_user_or_tenant_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/vc/v1/notes/:note_id",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .path_param("note_id", note_id)
        .query("user_id_type", user_id_type)
        .send_response::<GetNoteRespData, GetNoteResp>()
        .await
    }
}
