use std::collections::{BTreeMap, HashMap};

use serde::ser::SerializeStruct;
use serde::{Deserialize, Serialize};

use crate::card::RawCard;
use crate::card::template::{TemplateData, TemplateMessage};
use crate::id::{ChatId, MessageId, OpenId, ReceivedId, UnionId, UserId};

// ── Typed callback types ──

/// Operator info for card action trigger and URL preview callbacks.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CallbackOperator {
    #[serde(default)]
    pub tenant_key: Option<String>,
    #[serde(default, skip_serializing_if = "ReceivedId::is_missing")]
    pub user_id: ReceivedId<UserId>,
    #[serde(default, skip_serializing_if = "ReceivedId::is_missing")]
    pub open_id: ReceivedId<OpenId>,
    /// Developer-scoped identifier, when the callback provides it.
    #[serde(default, skip_serializing_if = "ReceivedId::is_missing")]
    pub union_id: ReceivedId<UnionId>,
}

/// Context for card action trigger and URL preview callbacks.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CallbackContext {
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub preview_token: String,
    #[serde(default, skip_serializing_if = "ReceivedId::is_missing")]
    pub open_message_id: ReceivedId<MessageId>,
    #[serde(default, skip_serializing_if = "ReceivedId::is_missing")]
    pub open_chat_id: ReceivedId<ChatId>,
}

/// Action detail for card action trigger callbacks.
#[derive(Clone, Default)]
#[non_exhaustive]
pub struct CallbackAction {
    /// Historical object-shaped callback payload retained for source
    /// compatibility with the channel-normalized action API.
    pub value: BTreeMap<String, crate::JsonValue>,
    /// Exact callback payload, including the string form permitted by the
    /// current `card.action.trigger` schema.
    pub raw_value: Option<crate::JsonValue>,
    pub tag: String,
    pub option: String,
    pub timezone: String,
    pub name: String,
    pub form_value: BTreeMap<String, crate::JsonValue>,
    pub input_value: String,
    pub options: Vec<String>,
    pub checked: bool,
}

redacted_debug!(CallbackAction);

impl<'de> Deserialize<'de> for CallbackAction {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        struct WireAction {
            #[serde(default)]
            value: Option<crate::JsonValue>,
            #[serde(default)]
            tag: String,
            #[serde(default)]
            option: String,
            #[serde(default)]
            timezone: String,
            #[serde(default)]
            name: String,
            #[serde(default)]
            form_value: BTreeMap<String, crate::JsonValue>,
            #[serde(default)]
            input_value: String,
            #[serde(default)]
            options: Vec<String>,
            #[serde(default)]
            checked: bool,
        }

        let wire = WireAction::deserialize(deserializer)?;
        let value = wire
            .value
            .as_ref()
            .and_then(|value| match value.as_value() {
                serde_json::Value::Object(values) => Some(
                    values
                        .iter()
                        .map(|(key, value)| (key.clone(), value.clone().into()))
                        .collect(),
                ),
                _ => None,
            })
            .unwrap_or_default();
        Ok(Self {
            value,
            raw_value: wire.value,
            tag: wire.tag,
            option: wire.option,
            timezone: wire.timezone,
            name: wire.name,
            form_value: wire.form_value,
            input_value: wire.input_value,
            options: wire.options,
            checked: wire.checked,
        })
    }
}

impl Serialize for CallbackAction {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        let value = self.raw_value.as_ref().cloned().unwrap_or_else(|| {
            crate::JsonValue::from_serializable(&self.value)
                .expect("callback value map is always serializable")
        });
        let mut state = serializer.serialize_struct("CallbackAction", 9)?;
        state.serialize_field("value", &value)?;
        state.serialize_field("tag", &self.tag)?;
        state.serialize_field("option", &self.option)?;
        state.serialize_field("timezone", &self.timezone)?;
        state.serialize_field("name", &self.name)?;
        state.serialize_field("form_value", &self.form_value)?;
        state.serialize_field("input_value", &self.input_value)?;
        state.serialize_field("options", &self.options)?;
        state.serialize_field("checked", &self.checked)?;
        state.end()
    }
}

/// Request payload for `card.action.trigger` callbacks.
#[derive(Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CardActionTriggerRequest {
    #[serde(default)]
    pub operator: Option<CallbackOperator>,
    #[serde(default)]
    pub token: String,
    #[serde(default)]
    pub action: Option<CallbackAction>,
    #[serde(default)]
    pub host: String,
    #[serde(default)]
    pub delivery_type: String,
    #[serde(default)]
    pub context: Option<CallbackContext>,
}

redacted_debug!(CardActionTriggerRequest);

/// Toast notification in a card action trigger response.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Toast {
    #[serde(skip_serializing_if = "Option::is_none", rename = "type")]
    pub toast_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub i18n: Option<HashMap<String, String>>,
}

impl Toast {
    pub fn new(content: impl Into<String>) -> Self {
        Self {
            toast_type: Some("info".to_string()),
            content: Some(content.into()),
            i18n: None,
        }
    }

    pub fn toast_type(mut self, t: impl Into<String>) -> Self {
        self.toast_type = Some(t.into());
        self
    }

    pub fn i18n(mut self, i18n: ToastI18n) -> Self {
        self.i18n = Some(i18n.into_map());
        self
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
#[derive(Debug, Clone, Serialize)]
#[serde(transparent)]
pub struct CallbackCard(CallbackContent);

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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub toast: Option<Toast>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub card: Option<CallbackCard>,
}

/// Request payload for `url.preview.get` callbacks.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct URLPreviewGetRequest {
    #[serde(default)]
    pub operator: Option<CallbackOperator>,
    #[serde(default)]
    pub host: String,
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
