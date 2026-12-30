//! Personal mailbox labels.

use serde::Deserialize;

use super::messages::validate_mailbox;
use crate::config::Config;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{RestRequest, validate_path_id};

/// A mailbox label and its unread count.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct Label {
    /// Mailbox-specific label identifier.
    pub id: Option<String>,
    /// Label display name.
    pub name: Option<String>,
    /// Server color name, including unfamiliar values.
    pub background_color: Option<String>,
    /// Count of unread messages with this label.
    pub messages_unread: Option<i32>,
}
redacted_debug!(Label);

/// Details of one label.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct GetUserMailboxLabelRespData {
    /// Label returned for the requested ID.
    pub label: Option<Label>,
}
redacted_debug!(GetUserMailboxLabelRespData);
impl_resp_v2!(
    GetUserMailboxLabelResp,
    GetUserMailboxLabelRespData,
    redacted
);

/// Labels for one mailbox.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct ListUserMailboxLabelRespData {
    /// Labels in server order.
    #[serde(default)]
    pub items: Vec<Label>,
}
redacted_debug!(ListUserMailboxLabelRespData);
impl_resp_v2!(
    ListUserMailboxLabelResp,
    ListUserMailboxLabelRespData,
    redacted
);

/// Label reads with a user or tenant token and `mail:user_mailbox.message:readonly`
/// or `mail:user_mailbox.message:modify`. Only user tokens support `me`.
pub struct UserMailboxLabelResource<'a> {
    pub(super) config: &'a Config,
}

impl UserMailboxLabelResource<'_> {
    /// Retrieve a label by its original ID. Standard GET retries apply.
    pub async fn get(
        &self,
        mailbox: &str,
        label_id: &str,
        option: &RequestOption,
    ) -> Result<GetUserMailboxLabelResp, LarkError> {
        validate_mailbox(self.config, mailbox, option)?;
        validate_path_id("label_id", label_id)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/labels/:label_id",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .path_param("user_mailbox_id", mailbox)
        .path_param("label_id", label_id)
        .send_v2_response::<GetUserMailboxLabelRespData, GetUserMailboxLabelResp>()
        .await
    }

    /// Retrieve all labels in one request. Standard GET retries apply.
    pub async fn list(
        &self,
        mailbox: &str,
        option: &RequestOption,
    ) -> Result<ListUserMailboxLabelResp, LarkError> {
        validate_mailbox(self.config, mailbox, option)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/labels",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .path_param("user_mailbox_id", mailbox)
        .send_v2_response::<ListUserMailboxLabelRespData, ListUserMailboxLabelResp>()
        .await
    }
}
