use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use super::BotResource;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{JsonResp, RestRequest, validate_tenant_json};

/// Choose whom the application bot should invite to a Calendar meeting.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub enum BotInvite<'a> {
    /// Invite 1–200 distinct user open IDs in first-seen order.
    Selected(&'a [&'a str]),
    /// Let the server select up to 200 eligible Calendar participants.
    AllSuggested,
}

/// An individual outcome from a selected invitation.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct BotInviteResult {
    /// Open ID reported by the server.
    pub id: Option<String>,
    /// The service uses 1 for invited and 2 for failed. Other values are preserved.
    pub status: Option<i32>,
}

/// Invitation outcomes. A successful request can still have individual failures.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct BotInviteData {
    /// Number of users invited, when reported.
    pub invited_count: Option<u32>,
    /// Number of failed invitations, when reported.
    pub failed_count: Option<u32>,
    /// Per-user results in server order. Suggested invitations can omit this list.
    pub invite_results: Option<Vec<BotInviteResult>>,
    /// True when the candidate list was truncated. There is no next page.
    pub has_more: Option<bool>,
}

impl_resp_v2!(BotInviteResp, BotInviteData);

#[derive(Serialize)]
struct EndBody<'a> {
    meeting_id: &'a str,
}

#[derive(Serialize)]
struct Invitee<'a> {
    id: &'a str,
    user_type: u8,
}

#[derive(Serialize)]
struct InviteBody<'a> {
    meeting_id: &'a str,
    invite_type: u8,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    invitees: Vec<Invitee<'a>>,
}

impl<'a> BotInvite<'a> {
    fn body(self, meeting_id: &'a str) -> Result<InviteBody<'a>, LarkError> {
        let mut invitees = Vec::new();
        let invite_type = match self {
            Self::AllSuggested => 1,
            Self::Selected(ids) => {
                let mut seen = HashSet::new();
                for id in ids {
                    let id = id.trim();
                    if id.is_empty() || !seen.insert(id) {
                        continue;
                    }
                    if !id.starts_with("ou_")
                        || id.len() == 3
                        || id.contains(',')
                        || id.chars().any(|c| c.is_whitespace() || c.is_control())
                    {
                        return Err(LarkError::invalid("open_id", "expected a user open ID"));
                    }
                    if invitees.len() == 200 {
                        return Err(LarkError::out_of_range(
                            "invitees",
                            "at most 200 distinct invitees are allowed",
                        ));
                    }
                    invitees.push(Invitee { id, user_type: 1 });
                }
                if invitees.is_empty() {
                    return Err(LarkError::missing(
                        "invitees",
                        "select at least one invitee",
                    ));
                }
                2
            }
        };
        Ok(InviteBody {
            meeting_id,
            invite_type,
            invitees,
        })
    }
}

fn checked_meeting_id(id: &str) -> Result<&str, LarkError> {
    let id = id.trim();
    if id.len() == 9
        || !id.bytes().all(|b| b.is_ascii_digit())
        || !id.parse::<i64>().is_ok_and(|n| n > 0)
    {
        return Err(LarkError::invalid(
            "meeting_id",
            "use the long meeting ID returned by bot join",
        ));
    }
    Ok(id)
}

impl BotResource<'_> {
    /// Invite users as a bot already in the meeting. Requires a tenant token
    /// with `vc:meeting.bot.join:write`. Sends one request without redirects
    /// or retries. Inspect [`BotInviteData`] for partial failures and truncation.
    pub async fn invite(
        &self,
        meeting_id: &str,
        selection: BotInvite<'_>,
        option: &RequestOption,
    ) -> Result<BotInviteResp, LarkError> {
        validate_tenant_json(self.config, option)?;
        let body = selection.body(checked_meeting_id(meeting_id)?)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/vc/v1/bots/invite",
            vec![AccessTokenType::Tenant],
            option,
        )
        .query("user_id_type", "open_id")
        .json_body(&body)?
        .without_replay()
        .send_v2_response::<BotInviteData, BotInviteResp>()
        .await
    }

    /// End the meeting for everyone as the current host bot. Requires a tenant
    /// token with `vc:meeting.bot.manage:write`. Sends one request without
    /// redirects or retries. Use [`Self::leave`] to disconnect only the bot.
    pub async fn end(
        &self,
        meeting_id: &str,
        option: &RequestOption,
    ) -> Result<JsonResp, LarkError> {
        validate_tenant_json(self.config, option)?;
        let meeting_id = checked_meeting_id(meeting_id)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/vc/v1/bots/end",
            vec![AccessTokenType::Tenant],
            option,
        )
        .json_body(&EndBody { meeting_id })?
        .without_replay()
        .send_json()
        .await
    }
}
