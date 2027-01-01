use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::LarkError;
use crate::card::RawCard;
use crate::card::template::{TemplateData, TemplateMessage};
use crate::id::{ChatId, MessageId, OpenId, ReceivedId, UnionId, UserId};

mod action;

pub use action::{CallbackAction, CallbackFieldIssue};

/// An update credential for a delivered card. This is distinct from the
/// webhook verification token and from the message identifier.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct CardActionToken(String);

redacted_debug!(CardActionToken);

impl CardActionToken {
    /// Borrow the credential for an explicit delayed update. The documented
    /// limit is two updates within thirty minutes, after a successful reply.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Operator info for card action trigger and URL preview callbacks.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CallbackOperator {
    /// Tenant of the person who performed the action.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tenant_key: Option<String>,
    /// Tenant-scoped identity, subject to app permissions.
    #[serde(default, skip_serializing_if = "ReceivedId::is_missing")]
    pub user_id: ReceivedId<UserId>,
    /// App-scoped identity, when present.
    #[serde(default, skip_serializing_if = "ReceivedId::is_missing")]
    pub open_id: ReceivedId<OpenId>,
    /// Developer-scoped identity, when present.
    #[serde(default, skip_serializing_if = "ReceivedId::is_missing")]
    pub union_id: ReceivedId<UnionId>,
}

redacted_debug!(CallbackOperator);

/// Context for card action trigger and URL preview callbacks.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CallbackContext {
    /// URL represented by a link preview.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// Link preview token, when present.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preview_token: Option<String>,
    /// Message that displayed the card.
    #[serde(default, skip_serializing_if = "ReceivedId::is_missing")]
    pub open_message_id: ReceivedId<MessageId>,
    /// Chat in which the message was displayed.
    #[serde(default, skip_serializing_if = "ReceivedId::is_missing")]
    pub open_chat_id: ReceivedId<ChatId>,
}

redacted_debug!(CallbackContext);

/// Request payload for `card.action.trigger` callbacks.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CardActionTriggerRequest {
    /// Identity of the actor, separate from the app's owning tenant.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub operator: Option<CallbackOperator>,
    /// Credential for a delayed update. Keep it out of logs and receipts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub token: Option<CardActionToken>,
    /// Original control data. Decode the action and form separately.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<CallbackAction>,
    /// Display host, such as `im_message`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    /// Present for link preview deliveries. Unknown values are retained.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delivery_type: Option<String>,
    /// Message and preview information supplied by the host.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context: Option<CallbackContext>,
    /// Envelope event ID supplied by the dispatcher, when available.
    #[serde(skip)]
    pub event_id: Option<String>,
    /// App tenant from the envelope header. May differ from the actor's tenant.
    #[serde(skip)]
    pub app_tenant_key: Option<String>,
    /// Top-level timezone delivered by the legacy HTTP protocol.
    /// Modern controls can carry a separate timezone in the action.
    #[serde(skip)]
    pub legacy_timezone: Option<String>,
}

redacted_debug!(CardActionTriggerRequest);

/// Toast levels supported by both card callback protocols.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ToastLevel {
    /// Informational feedback, also the SDK default.
    Info,
    /// The requested operation succeeded.
    Success,
    /// The application could not perform the operation.
    Error,
    /// The user may need to provide different input.
    Warning,
}

/// A checked single-language or localized toast.
#[derive(Clone, Serialize)]
#[must_use]
pub struct Toast {
    #[serde(rename = "type")]
    level: ToastLevel,
    #[serde(skip_serializing_if = "Option::is_none")]
    content: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    i18n: Option<HashMap<String, String>>,
}

redacted_debug!(Toast);

impl Toast {
    /// Show a nonblank informational message.
    pub fn new(content: impl Into<String>) -> Result<Self, LarkError> {
        let content = content.into();
        if content.trim().is_empty() {
            return Err(LarkError::invalid(
                "toast.content",
                "the message must not be blank",
            ));
        }
        Ok(Self {
            level: ToastLevel::Info,
            content: Some(content),
            i18n: None,
        })
    }

    /// Show one or more translations, omitting the fallback content field.
    pub fn localized(messages: ToastI18n) -> Result<Self, LarkError> {
        Self {
            level: ToastLevel::Info,
            content: None,
            i18n: None,
        }
        .i18n(messages)
    }

    /// Choose how the client displays the message.
    pub fn level(mut self, level: ToastLevel) -> Self {
        self.level = level;
        self
    }

    /// Set one or more nonblank translations. Existing fallback text is retained.
    pub fn i18n(mut self, messages: ToastI18n) -> Result<Self, LarkError> {
        let messages = messages.into_map();
        if messages.is_empty() || messages.values().any(|message| message.trim().is_empty()) {
            return Err(LarkError::invalid(
                "toast.i18n",
                "supply at least one translation and no blank messages",
            ));
        }
        self.i18n = Some(messages);
        Ok(self)
    }
}

card_locale_struct!(
    /// Typed locale fields for toast I18n, matching Go SDK's `I18n` struct.
    ToastI18n,
    String
);

impl ToastI18n {
    fn into_map(self) -> HashMap<String, String> {
        [
            ("zh_cn", self.zh_cn),
            ("en_us", self.en_us),
            ("ja_jp", self.ja_jp),
            ("zh_hk", self.zh_hk),
            ("zh_tw", self.zh_tw),
            ("id_id", self.id_id),
            ("vi_vn", self.vi_vn),
            ("th_th", self.th_th),
            ("pt_br", self.pt_br),
            ("es_es", self.es_es),
            ("ko_kr", self.ko_kr),
            ("de_de", self.de_de),
            ("fr_fr", self.fr_fr),
            ("it_it", self.it_it),
            ("ru_ru", self.ru_ru),
            ("ms_my", self.ms_my),
        ]
        .into_iter()
        .filter_map(|(locale, value)| value.map(|value| (locale.to_string(), value)))
        .collect()
    }
}

/// Checked replacement card for a card action or URL preview response.
///
/// For card actions, the replacement must preserve the original JSON version.
/// The callback does not identify that version. Select it from application state.
#[derive(Clone, Serialize)]
#[serde(transparent)]
pub struct CallbackCard(CallbackContent);

redacted_debug!(CallbackCard);

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", content = "data", rename_all = "snake_case")]
enum CallbackContent {
    Raw(RawCard),
    Template(TemplateData),
}

impl CallbackCard {
    /// Use a published template with its already-checked variable bindings.
    pub fn template<T>(template: TemplateMessage<T>) -> Self {
        Self(CallbackContent::Template(template.into_data()))
    }

    /// Embed a validated 1.0 or 2.0 document as a JSON object.
    pub fn raw(document: impl Into<RawCard>) -> Self {
        Self(CallbackContent::Raw(document.into()))
    }
}

/// Response for `card.action.trigger` callbacks.
#[derive(Debug, Clone, Default, Serialize)]
pub struct CardActionTriggerResponse {
    /// Optional prompt alongside an acknowledgement or replacement.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub toast: Option<Toast>,
    /// Optional replacement preserving the original card version.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub card: Option<CallbackCard>,
}

impl CardActionTriggerResponse {
    /// Acknowledge the action without prompting the user or changing the card.
    pub fn acknowledge() -> Self {
        Self::default()
    }

    /// Include a checked message to the user.
    #[must_use]
    pub fn toast(mut self, toast: Toast) -> Self {
        self.toast = Some(toast);
        self
    }

    /// Include the checked replacement as a nested modern card.
    #[must_use]
    pub fn replace(mut self, card: CallbackCard) -> Self {
        self.card = Some(card);
        self
    }
}

/// Request payload for `url.preview.get` callbacks.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct URLPreviewGetRequest {
    #[serde(default)]
    pub operator: Option<CallbackOperator>,
    #[serde(default)]
    pub host: Option<String>,
    #[serde(default)]
    pub context: Option<CallbackContext>,
}

/// Inline preview in a URL preview response.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct InlinePreview {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub i18n_title: Option<HashMap<String, String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image_key: Option<crate::id::ImageKey>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<PreviewUrl>,
}

/// Multi-platform URL for inline previews.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PreviewUrl {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub copy_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ios: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub android: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pc: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub web: Option<String>,
}

/// Response for `url.preview.get` callbacks.
#[derive(Debug, Clone, Default, Serialize)]
pub struct URLPreviewGetResponse {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inline: Option<InlinePreview>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub card: Option<CallbackCard>,
}
