use serde::Deserialize;

use super::{
    InviteMeetingReqBody, KickoutMeetingReqBody, MeetingResource, MeetingUser,
    SetHostMeetingReqBody,
};
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::resp::{ApiResp, CodeError};
use crate::service::common::{
    EmptyResp, FromRawResponse, RestRequest, validate_path_id, validate_user_json,
    validate_user_or_tenant_json,
};
use crate::transport::SensitiveResource;

/// One result from a meeting invitation, distinct from an application bot invitation.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct MeetingInviteStatus {
    /// User ID in the requested namespace.
    pub id: Option<String>,
    /// User type as reported by the meeting service.
    pub user_type: Option<i32>,
    /// Original invitation status, including unknown values.
    pub status: Option<i32>,
}

/// Per-user results of [MeetingResource::invite_with_results].
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct InviteMeetingRespData {
    /// Server order. An omitted list differs from an empty one.
    pub invite_results: Option<Vec<MeetingInviteStatus>>,
}

/// One result from a request to remove participants.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct MeetingParticipantResult {
    /// User ID in the requested namespace.
    pub id: Option<String>,
    /// User type as reported by the meeting service.
    pub user_type: Option<i32>,
    /// Original removal result, including unknown values.
    pub result: Option<i32>,
}

/// Per-user results of [MeetingResource::kickout_with_results].
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct KickoutMeetingRespData {
    /// Server order. An omitted list differs from an empty one.
    pub kickout_results: Option<Vec<MeetingParticipantResult>>,
}

/// Meeting state after a successful host change.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct SetHostMeetingRespData {
    /// Current host, when supplied by the service.
    pub host_user: Option<MeetingUser>,
}

redacted_debug!(MeetingInviteStatus);
redacted_debug!(InviteMeetingRespData);
redacted_debug!(MeetingParticipantResult);
redacted_debug!(KickoutMeetingRespData);
redacted_debug!(SetHostMeetingRespData);
impl_resp!(InviteMeetingResp, InviteMeetingRespData, redacted);
impl_resp!(KickoutMeetingResp, KickoutMeetingRespData, redacted);
impl_resp!(SetHostMeetingResp, SetHostMeetingRespData, redacted);

/// The result of attempting a host change with an expected previous host.
#[derive(Clone)]
#[must_use = "check whether the host change was accepted or rejected"]
#[non_exhaustive]
pub enum SetHostMeetingOutcome {
    /// The platform accepted the change.
    Updated(Box<SetHostMeetingResp>),
    /// The change failed and the platform supplied a current host. A rejection
    /// does not establish why it failed or whether it is safe to try again.
    Rejected {
        /// Sanitized platform error retaining the numeric code and available diagnostic ID.
        error: Box<CodeError>,
        /// Host reported by the platform, independent of the requested host.
        host_user: MeetingUser,
    },
}

redacted_debug!(SetHostMeetingOutcome);

fn validate_user(user: Option<&MeetingUser>) -> Result<(), LarkError> {
    if user
        .and_then(|user| user.id.as_deref())
        .is_none_or(|id| id.trim().is_empty())
    {
        return Err(LarkError::IllegalParam("expected a meeting user ID".into()));
    }
    Ok(())
}

fn validate_users(users: Option<&[MeetingUser]>) -> Result<(), LarkError> {
    let users = users
        .filter(|users| !users.is_empty())
        .ok_or_else(|| LarkError::IllegalParam("expected meeting users".into()))?;
    for user in users {
        validate_user(Some(user))?;
    }
    Ok(())
}

fn decode_host_change(response: ApiResp) -> Result<SetHostMeetingOutcome, LarkError> {
    let resource = SensitiveResource::VC_SET_HOST;
    let failure = match response.decode_json::<SetHostMeetingRespData>() {
        Ok(raw) => {
            return Ok(SetHostMeetingOutcome::Updated(Box::new(
                SetHostMeetingResp::from_raw_response(response, raw),
            )));
        }
        Err(error) => error,
    };

    // A rejection may include the current host. Decode the business code
    // independently so malformed optional fields cannot hide the rejection.
    #[derive(Deserialize)]
    struct Rejection {
        code: i64,
        error: Option<serde_json::Value>,
        data: Option<serde_json::Value>,
    }
    let Ok(body) = serde_json::from_slice::<Rejection>(&response.raw_body) else {
        return Err(resource.redact_error(&response, failure));
    };
    if body.code == 0 {
        return Err(resource.redact_error(&response, failure));
    }
    let log_id = body
        .error
        .as_ref()
        .and_then(|e| e.get("log_id"))
        .and_then(|id| id.as_str());
    let error = resource.rejection(&response, body.code, log_id);
    let host = body
        .data
        .as_ref()
        .and_then(|data| data.get("host_user"))
        .filter(|host| host.is_object())
        .and_then(|host| MeetingUser::deserialize(host).ok())
        .filter(|host| host.id.as_deref().is_some_and(|id| !id.trim().is_empty()));
    match host {
        Some(host_user) => Ok(SetHostMeetingOutcome::Rejected {
            error: Box::new(error),
            host_user,
        }),
        None => Err(error.into()),
    }
}

impl MeetingResource<'_> {
    fn invite_request<'a>(
        &'a self,
        meeting_id: &str,
        body: &InviteMeetingReqBody,
        user_id_type: Option<&str>,
        option: &'a RequestOption,
    ) -> Result<RestRequest<'a>, LarkError> {
        validate_path_id("meeting_id", meeting_id)?;
        RestRequest::new(
            self.config,
            http::Method::PATCH,
            "/open-apis/vc/v1/meetings/:meeting_id/invite",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("meeting_id", meeting_id)
        .query("user_id_type", user_id_type)
        .json_body(body)
    }

    /// Invite meeting users. Use [Self::invite_with_results] for individual statuses.
    pub async fn invite(
        &self,
        meeting_id: &str,
        body: InviteMeetingReqBody,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        self.invite_request(meeting_id, &body, user_id_type, option)?
            .send_empty()
            .await
    }

    /// Invite 1–10 users with a user token. Sends once without retries or redirects.
    /// Check the returned IDs and statuses even on overall success.
    pub async fn invite_with_results(
        &self,
        meeting_id: &str,
        body: InviteMeetingReqBody,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<InviteMeetingResp, LarkError> {
        validate_user_json(self.config, option)?;
        let users = body.invitees.as_deref();
        if users.is_some_and(|users| users.len() > 10) {
            return Err(LarkError::IllegalParam(
                "at most 10 meeting invitees".into(),
            ));
        }
        validate_users(users)?;
        self.invite_request(meeting_id, &body, user_id_type, option)?
            .without_replay()
            .send_response::<InviteMeetingRespData, InviteMeetingResp>()
            .await
    }

    fn kickout_request<'a>(
        &'a self,
        meeting_id: &str,
        body: &KickoutMeetingReqBody,
        user_id_type: Option<&str>,
        option: &'a RequestOption,
    ) -> Result<RestRequest<'a>, LarkError> {
        validate_path_id("meeting_id", meeting_id)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/vc/v1/meetings/:meeting_id/kickout",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .path_param("meeting_id", meeting_id)
        .query("user_id_type", user_id_type)
        .json_body(body)
    }

    /// Remove participants. Use [Self::kickout_with_results] for individual results.
    pub async fn kickout(
        &self,
        meeting_id: &str,
        body: KickoutMeetingReqBody,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        self.kickout_request(meeting_id, &body, user_id_type, option)?
            .send_empty()
            .await
    }

    /// Remove participants with a user or tenant token. Sends once without retries or
    /// redirects. Check each result by ID, independently of the request order.
    pub async fn kickout_with_results(
        &self,
        meeting_id: &str,
        body: KickoutMeetingReqBody,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<KickoutMeetingResp, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        validate_users(body.kickout_users.as_deref())?;
        self.kickout_request(meeting_id, &body, user_id_type, option)?
            .without_replay()
            .send_response::<KickoutMeetingRespData, KickoutMeetingResp>()
            .await
    }

    fn set_host_request<'a>(
        &'a self,
        meeting_id: &str,
        body: &SetHostMeetingReqBody,
        user_id_type: Option<&str>,
        option: &'a RequestOption,
    ) -> Result<RestRequest<'a>, LarkError> {
        validate_path_id("meeting_id", meeting_id)?;
        RestRequest::new(
            self.config,
            http::Method::PATCH,
            "/open-apis/vc/v1/meetings/:meeting_id/set_host",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .path_param("meeting_id", meeting_id)
        .query("user_id_type", user_id_type)
        .json_body(body)
    }

    /// Change the host. Use [Self::set_host_with_result] to inspect the current host.
    pub async fn set_host(
        &self,
        meeting_id: &str,
        body: SetHostMeetingReqBody,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        self.set_host_request(meeting_id, &body, user_id_type, option)?
            .send_empty()
            .await
    }

    /// Request a host change with a user or tenant token. Supply the expected
    /// current host in `old_host_user` and the proposed host in `host_user`.
    /// Only [SetHostMeetingOutcome::Updated] means success. A business failure
    /// with a usable current host returns [SetHostMeetingOutcome::Rejected].
    /// Other failures return [LarkError]. No retries, redirects or follow-up reads.
    pub async fn set_host_with_result(
        &self,
        meeting_id: &str,
        body: SetHostMeetingReqBody,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<SetHostMeetingOutcome, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        validate_user(body.old_host_user.as_ref())?;
        validate_user(body.host_user.as_ref())?;
        let response = self
            .set_host_request(meeting_id, &body, user_id_type, option)?
            .without_replay()
            .send_raw()
            .await?;
        decode_host_change(response)
    }
}
