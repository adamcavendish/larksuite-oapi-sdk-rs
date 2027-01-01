use serde::{Deserialize, Serialize};

use crate::config::Config;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::id::{CardId, ElementId, InstanceId, ReceivedId, TemplateId};
use crate::req::RequestOption;
use crate::service::common::{EmptyResp, RestRequest};

// ── Domain types ──

#[derive(Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CardTemplate {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template_id: Option<TemplateId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template_variable: Option<crate::JsonValue>,
}

redacted_debug!(CardTemplate);

// ── Request body types ──

#[derive(Clone, Default, Serialize)]
pub struct CreateCardInstanceReqBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub template_id: Option<TemplateId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub template_variable: Option<crate::JsonValue>,
}

redacted_debug!(CreateCardInstanceReqBody);

#[derive(Clone, Default, Serialize)]
pub struct UpdateCardInstanceReqBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub template_variable: Option<crate::JsonValue>,
}

redacted_debug!(UpdateCardInstanceReqBody);

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct CardContent {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub r#type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<String>,
}

redacted_debug!(CardContent);

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct CreateCardReqBody {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub r#type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<String>,
}

redacted_debug!(CreateCardReqBody);

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct UpdateCardReqBody {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card: Option<CardContent>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uuid: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sequence: Option<i32>,
}

redacted_debug!(UpdateCardReqBody);

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct BatchUpdateCardReqBody {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uuid: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sequence: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actions: Option<String>,
}

redacted_debug!(BatchUpdateCardReqBody);

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct SettingsCardReqBody {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uuid: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sequence: Option<i32>,
}

redacted_debug!(SettingsCardReqBody);

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct CreateCardElementReqBody {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub r#type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_element_id: Option<ElementId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uuid: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sequence: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub elements: Option<String>,
}

redacted_debug!(CreateCardElementReqBody);

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct UpdateCardElementReqBody {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uuid: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub element: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sequence: Option<i32>,
}

redacted_debug!(UpdateCardElementReqBody);

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct DeleteCardElementReqBody {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uuid: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sequence: Option<i32>,
}

redacted_debug!(DeleteCardElementReqBody);

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct PatchCardElementReqBody {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub partial_element: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uuid: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sequence: Option<i32>,
}

redacted_debug!(PatchCardElementReqBody);

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct ContentCardElementReqBody {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uuid: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sequence: Option<i32>,
}

redacted_debug!(ContentCardElementReqBody);

// ── Response wrappers ──

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CardInstanceData {
    #[serde(default, skip_serializing_if = "ReceivedId::is_missing")]
    pub instance_id: ReceivedId<InstanceId>,
}

impl_resp!(CreateCardInstanceResp, CardInstanceData, redacted);

impl_resp_v2!(CreateCardResp, CreateCardRespData, redacted);

impl CreateCardResp {
    /// Borrow the created entity identifier, preserving receipt diagnostics
    /// if the platform omitted or returned an invalid ID.
    pub fn card_id(&self) -> Result<&CardId, LarkError> {
        self.data
            .as_ref()
            .ok_or_else(|| self.api_resp.missing_field("data"))?
            .card_id
            .response_field(&self.api_resp, "data.card_id")
    }
}

impl CreateCardInstanceResp {
    /// Borrow the newly created instance identifier, preserving receipt diagnostics.
    pub fn instance_id(&self) -> Result<&InstanceId, LarkError> {
        self.data
            .as_ref()
            .ok_or_else(|| self.api_resp.missing_field("data"))?
            .instance_id
            .response_field(&self.api_resp, "data.instance_id")
    }
}

/// The documented empty response object returned by CardKit mutations.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[non_exhaustive]
pub struct CardKitMutationRespData {}

impl_resp_v2!(UpdateCardResp, CardKitMutationRespData, redacted);
impl_resp_v2!(BatchUpdateCardResp, CardKitMutationRespData, redacted);
impl_resp_v2!(SettingsCardResp, CardKitMutationRespData, redacted);
impl_resp_v2!(CreateCardElementResp, CardKitMutationRespData, redacted);
impl_resp_v2!(UpdateCardElementResp, CardKitMutationRespData, redacted);
impl_resp_v2!(DeleteCardElementResp, CardKitMutationRespData, redacted);
impl_resp_v2!(PatchCardElementResp, CardKitMutationRespData, redacted);
impl_resp_v2!(ContentCardElementResp, CardKitMutationRespData, redacted);

#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct CreateCardInstanceQuery<'a> {
    pub body: &'a CreateCardInstanceReqBody,
}

impl<'a> CreateCardInstanceQuery<'a> {
    pub fn new(body: &'a CreateCardInstanceReqBody) -> Self {
        Self { body }
    }
}

#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct UpdateCardInstanceQuery<'a> {
    pub instance_id: &'a InstanceId,
    pub body: &'a UpdateCardInstanceReqBody,
}

impl<'a> UpdateCardInstanceQuery<'a> {
    pub fn new(instance_id: &'a InstanceId, body: &'a UpdateCardInstanceReqBody) -> Self {
        Self { instance_id, body }
    }
}

#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct CreateCardQuery<'a> {
    pub body: &'a CreateCardReqBody,
}

impl<'a> CreateCardQuery<'a> {
    pub fn new(body: &'a CreateCardReqBody) -> Self {
        Self { body }
    }
}

#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct UpdateCardQuery<'a> {
    pub card_id: &'a CardId,
    pub body: &'a UpdateCardReqBody,
}

impl<'a> UpdateCardQuery<'a> {
    pub fn new(card_id: &'a CardId, body: &'a UpdateCardReqBody) -> Self {
        Self { card_id, body }
    }
}

#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct BatchUpdateCardQuery<'a> {
    pub card_id: &'a CardId,
    pub body: &'a BatchUpdateCardReqBody,
}

impl<'a> BatchUpdateCardQuery<'a> {
    pub fn new(card_id: &'a CardId, body: &'a BatchUpdateCardReqBody) -> Self {
        Self { card_id, body }
    }
}

#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct SettingsCardQuery<'a> {
    pub card_id: &'a CardId,
    pub body: &'a SettingsCardReqBody,
}

impl<'a> SettingsCardQuery<'a> {
    pub fn new(card_id: &'a CardId, body: &'a SettingsCardReqBody) -> Self {
        Self { card_id, body }
    }
}

#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct CreateCardElementQuery<'a> {
    pub card_id: &'a CardId,
    pub body: &'a CreateCardElementReqBody,
}

impl<'a> CreateCardElementQuery<'a> {
    pub fn new(card_id: &'a CardId, body: &'a CreateCardElementReqBody) -> Self {
        Self { card_id, body }
    }
}

#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct UpdateCardElementQuery<'a> {
    pub card_id: &'a CardId,
    pub element_id: &'a ElementId,
    pub body: &'a UpdateCardElementReqBody,
}

impl<'a> UpdateCardElementQuery<'a> {
    pub fn new(
        card_id: &'a CardId,
        element_id: &'a ElementId,
        body: &'a UpdateCardElementReqBody,
    ) -> Self {
        Self {
            card_id,
            element_id,
            body,
        }
    }
}

#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct DeleteCardElementQuery<'a> {
    pub card_id: &'a CardId,
    pub element_id: &'a ElementId,
    pub body: Option<&'a DeleteCardElementReqBody>,
}

impl<'a> DeleteCardElementQuery<'a> {
    pub fn new(card_id: &'a CardId, element_id: &'a ElementId) -> Self {
        Self {
            card_id,
            element_id,
            body: None,
        }
    }

    /// Include the documented idempotency and ordering metadata in this delete.
    pub fn with_body(
        card_id: &'a CardId,
        element_id: &'a ElementId,
        body: &'a DeleteCardElementReqBody,
    ) -> Self {
        Self {
            card_id,
            element_id,
            body: Some(body),
        }
    }
}

#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct PatchCardElementQuery<'a> {
    pub card_id: &'a CardId,
    pub element_id: &'a ElementId,
    pub body: &'a PatchCardElementReqBody,
}

impl<'a> PatchCardElementQuery<'a> {
    pub fn new(
        card_id: &'a CardId,
        element_id: &'a ElementId,
        body: &'a PatchCardElementReqBody,
    ) -> Self {
        Self {
            card_id,
            element_id,
            body,
        }
    }
}

#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct ContentCardElementQuery<'a> {
    pub card_id: &'a CardId,
    pub element_id: &'a ElementId,
    pub body: &'a ContentCardElementReqBody,
}

impl<'a> ContentCardElementQuery<'a> {
    pub fn new(
        card_id: &'a CardId,
        element_id: &'a ElementId,
        body: &'a ContentCardElementReqBody,
    ) -> Self {
        Self {
            card_id,
            element_id,
            body,
        }
    }
}

// ── Generated response data ──

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CreateCardRespData {
    #[serde(default, skip_serializing_if = "ReceivedId::is_missing")]
    pub card_id: ReceivedId<CardId>,
}

// ── Resources ──

pub struct CardInstanceResource<'a> {
    config: &'a Config,
}

impl<'a> CardInstanceResource<'a> {
    pub async fn create(
        &self,
        body: &CreateCardInstanceReqBody,
        option: &RequestOption,
    ) -> Result<CreateCardInstanceResp, LarkError> {
        self.create_by_query(&CreateCardInstanceQuery::new(body), option)
            .await
    }

    pub async fn create_by_query(
        &self,
        query: &CreateCardInstanceQuery<'_>,
        option: &RequestOption,
    ) -> Result<CreateCardInstanceResp, LarkError> {
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/cardkit/v1/card_instances",
            vec![AccessTokenType::Tenant],
            option,
        )
        .json_body(query.body)?
        .send_response::<CardInstanceData, CreateCardInstanceResp>()
        .await
    }

    pub async fn update(
        &self,
        instance_id: &InstanceId,
        body: &UpdateCardInstanceReqBody,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        self.update_by_query(&UpdateCardInstanceQuery::new(instance_id, body), option)
            .await
    }

    pub async fn update_by_query(
        &self,
        query: &UpdateCardInstanceQuery<'_>,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        RestRequest::new(
            self.config,
            http::Method::PUT,
            "/open-apis/cardkit/v1/card_instances/:instance_id",
            vec![AccessTokenType::Tenant],
            option,
        )
        .path_param("instance_id", query.instance_id.as_str())
        .json_body(query.body)?
        .send_empty()
        .await
    }
}

pub struct CardResource<'a> {
    config: &'a Config,
}

impl CardResource<'_> {
    pub async fn create(
        &self,
        body: &CreateCardReqBody,
        option: &RequestOption,
    ) -> Result<CreateCardResp, LarkError> {
        self.create_by_query(&CreateCardQuery::new(body), option)
            .await
    }

    pub async fn create_by_query(
        &self,
        query: &CreateCardQuery<'_>,
        option: &RequestOption,
    ) -> Result<CreateCardResp, LarkError> {
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/cardkit/v1/cards",
            vec![AccessTokenType::Tenant],
            option,
        )
        .json_body(query.body)?
        .send_v2_response::<CreateCardRespData, CreateCardResp>()
        .await
    }

    pub async fn update(
        &self,
        card_id: &CardId,
        body: &UpdateCardReqBody,
        option: &RequestOption,
    ) -> Result<UpdateCardResp, LarkError> {
        self.update_by_query(&UpdateCardQuery::new(card_id, body), option)
            .await
    }

    pub async fn update_by_query(
        &self,
        query: &UpdateCardQuery<'_>,
        option: &RequestOption,
    ) -> Result<UpdateCardResp, LarkError> {
        RestRequest::new(
            self.config,
            http::Method::PUT,
            "/open-apis/cardkit/v1/cards/:card_id",
            vec![AccessTokenType::Tenant],
            option,
        )
        .path_param("card_id", query.card_id.as_str())
        .json_body(query.body)?
        .send_v2_response::<CardKitMutationRespData, UpdateCardResp>()
        .await
    }

    pub async fn batch_update(
        &self,
        card_id: &CardId,
        body: &BatchUpdateCardReqBody,
        option: &RequestOption,
    ) -> Result<BatchUpdateCardResp, LarkError> {
        self.batch_update_by_query(&BatchUpdateCardQuery::new(card_id, body), option)
            .await
    }

    pub async fn batch_update_by_query(
        &self,
        query: &BatchUpdateCardQuery<'_>,
        option: &RequestOption,
    ) -> Result<BatchUpdateCardResp, LarkError> {
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/cardkit/v1/cards/:card_id/batch_update",
            vec![AccessTokenType::Tenant],
            option,
        )
        .path_param("card_id", query.card_id.as_str())
        .json_body(query.body)?
        .send_v2_response::<CardKitMutationRespData, BatchUpdateCardResp>()
        .await
    }

    pub async fn settings(
        &self,
        card_id: &CardId,
        body: &SettingsCardReqBody,
        option: &RequestOption,
    ) -> Result<SettingsCardResp, LarkError> {
        self.settings_by_query(&SettingsCardQuery::new(card_id, body), option)
            .await
    }

    pub async fn settings_by_query(
        &self,
        query: &SettingsCardQuery<'_>,
        option: &RequestOption,
    ) -> Result<SettingsCardResp, LarkError> {
        RestRequest::new(
            self.config,
            http::Method::PATCH,
            "/open-apis/cardkit/v1/cards/:card_id/settings",
            vec![AccessTokenType::Tenant],
            option,
        )
        .path_param("card_id", query.card_id.as_str())
        .json_body(query.body)?
        .send_v2_response::<CardKitMutationRespData, SettingsCardResp>()
        .await
    }
}

pub struct CardElementResource<'a> {
    config: &'a Config,
}

impl CardElementResource<'_> {
    pub async fn create(
        &self,
        card_id: &CardId,
        body: &CreateCardElementReqBody,
        option: &RequestOption,
    ) -> Result<CreateCardElementResp, LarkError> {
        self.create_by_query(&CreateCardElementQuery::new(card_id, body), option)
            .await
    }

    pub async fn create_by_query(
        &self,
        query: &CreateCardElementQuery<'_>,
        option: &RequestOption,
    ) -> Result<CreateCardElementResp, LarkError> {
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/cardkit/v1/cards/:card_id/elements",
            vec![AccessTokenType::Tenant],
            option,
        )
        .path_param("card_id", query.card_id.as_str())
        .json_body(query.body)?
        .send_v2_response::<CardKitMutationRespData, CreateCardElementResp>()
        .await
    }

    pub async fn update(
        &self,
        card_id: &CardId,
        element_id: &ElementId,
        body: &UpdateCardElementReqBody,
        option: &RequestOption,
    ) -> Result<UpdateCardElementResp, LarkError> {
        self.update_by_query(
            &UpdateCardElementQuery::new(card_id, element_id, body),
            option,
        )
        .await
    }

    pub async fn update_by_query(
        &self,
        query: &UpdateCardElementQuery<'_>,
        option: &RequestOption,
    ) -> Result<UpdateCardElementResp, LarkError> {
        RestRequest::new(
            self.config,
            http::Method::PUT,
            "/open-apis/cardkit/v1/cards/:card_id/elements/:element_id",
            vec![AccessTokenType::Tenant],
            option,
        )
        .path_param("card_id", query.card_id.as_str())
        .path_param("element_id", query.element_id.as_str())
        .json_body(query.body)?
        .send_v2_response::<CardKitMutationRespData, UpdateCardElementResp>()
        .await
    }

    pub async fn delete(
        &self,
        card_id: &CardId,
        element_id: &ElementId,
        option: &RequestOption,
    ) -> Result<DeleteCardElementResp, LarkError> {
        self.delete_by_query(&DeleteCardElementQuery::new(card_id, element_id), option)
            .await
    }

    /// Delete an element with the documented idempotency and ordering metadata.
    pub async fn delete_with_body(
        &self,
        card_id: &CardId,
        element_id: &ElementId,
        body: &DeleteCardElementReqBody,
        option: &RequestOption,
    ) -> Result<DeleteCardElementResp, LarkError> {
        self.delete_by_query(
            &DeleteCardElementQuery::with_body(card_id, element_id, body),
            option,
        )
        .await
    }

    pub async fn delete_by_query(
        &self,
        query: &DeleteCardElementQuery<'_>,
        option: &RequestOption,
    ) -> Result<DeleteCardElementResp, LarkError> {
        let request = RestRequest::new(
            self.config,
            http::Method::DELETE,
            "/open-apis/cardkit/v1/cards/:card_id/elements/:element_id",
            vec![AccessTokenType::Tenant],
            option,
        )
        .path_param("card_id", query.card_id.as_str())
        .path_param("element_id", query.element_id.as_str());
        let request = if let Some(body) = query.body {
            request.json_body(body)?
        } else {
            request
        };
        request
            .send_v2_response::<CardKitMutationRespData, DeleteCardElementResp>()
            .await
    }

    pub async fn patch(
        &self,
        card_id: &CardId,
        element_id: &ElementId,
        body: &PatchCardElementReqBody,
        option: &RequestOption,
    ) -> Result<PatchCardElementResp, LarkError> {
        self.patch_by_query(
            &PatchCardElementQuery::new(card_id, element_id, body),
            option,
        )
        .await
    }

    pub async fn patch_by_query(
        &self,
        query: &PatchCardElementQuery<'_>,
        option: &RequestOption,
    ) -> Result<PatchCardElementResp, LarkError> {
        RestRequest::new(
            self.config,
            http::Method::PATCH,
            "/open-apis/cardkit/v1/cards/:card_id/elements/:element_id",
            vec![AccessTokenType::Tenant],
            option,
        )
        .path_param("card_id", query.card_id.as_str())
        .path_param("element_id", query.element_id.as_str())
        .json_body(query.body)?
        .send_v2_response::<CardKitMutationRespData, PatchCardElementResp>()
        .await
    }

    pub async fn content(
        &self,
        card_id: &CardId,
        element_id: &ElementId,
        body: &ContentCardElementReqBody,
        option: &RequestOption,
    ) -> Result<ContentCardElementResp, LarkError> {
        self.content_by_query(
            &ContentCardElementQuery::new(card_id, element_id, body),
            option,
        )
        .await
    }

    pub async fn content_by_query(
        &self,
        query: &ContentCardElementQuery<'_>,
        option: &RequestOption,
    ) -> Result<ContentCardElementResp, LarkError> {
        RestRequest::new(
            self.config,
            http::Method::PUT,
            "/open-apis/cardkit/v1/cards/:card_id/elements/:element_id/content",
            vec![AccessTokenType::Tenant],
            option,
        )
        .path_param("card_id", query.card_id.as_str())
        .path_param("element_id", query.element_id.as_str())
        .json_body(query.body)?
        .send_v2_response::<CardKitMutationRespData, ContentCardElementResp>()
        .await
    }
}

// ── Version struct ──

pub struct V1<'a> {
    pub card_instance: CardInstanceResource<'a>,
    pub card: CardResource<'a>,
    pub card_element: CardElementResource<'a>,
}

impl<'a> V1<'a> {
    pub fn new(config: &'a Config) -> Self {
        Self {
            card_instance: CardInstanceResource { config },
            card: CardResource { config },
            card_element: CardElementResource { config },
        }
    }
}
