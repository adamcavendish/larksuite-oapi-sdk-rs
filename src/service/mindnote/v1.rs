use serde::{Deserialize, Serialize};

use crate::JsonValue;
use crate::config::Config;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{RestRequest, validate_path_id, validate_user_or_tenant_json};

pub struct V1<'a> {
    pub node: NodeResource<'a>,
}

impl<'a> V1<'a> {
    pub fn new(config: &'a Config) -> Self {
        Self {
            node: NodeResource { config },
        }
    }
}

pub struct NodeResource<'a> {
    config: &'a Config,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[non_exhaustive]
pub struct MindnoteText {
    pub content: String,
}

/// A text or note element with one payload and an optional style.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[non_exhaustive]
pub struct MindnoteElement {
    #[serde(flatten)]
    pub content: MindnoteContent,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style: Option<JsonValue>,
}

/// The service describes links and mentions as objects without specifying
/// their nested fields. Unrecognized elements can be read but not submitted.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "element_type", rename_all = "snake_case")]
#[non_exhaustive]
pub enum MindnoteContent {
    Text {
        text: MindnoteText,
    },
    Link {
        link: JsonValue,
    },
    User {
        mention_user: JsonValue,
    },
    Doc {
        mention_doc: JsonValue,
    },
    #[serde(untagged)]
    Unknown {
        element_type: String,
        #[serde(flatten)]
        fields: std::collections::BTreeMap<String, JsonValue>,
    },
}

impl MindnoteElement {
    fn new(content: MindnoteContent) -> Self {
        Self {
            content,
            style: None,
        }
    }

    pub fn text(content: impl Into<String>) -> Self {
        Self::new(MindnoteContent::Text {
            text: MindnoteText {
                content: content.into(),
            },
        })
    }

    pub fn link(link: JsonValue) -> Self {
        Self::new(MindnoteContent::Link { link })
    }

    pub fn mention_user(user: JsonValue) -> Self {
        Self::new(MindnoteContent::User { mention_user: user })
    }

    pub fn mention_doc(doc: JsonValue) -> Self {
        Self::new(MindnoteContent::Doc { mention_doc: doc })
    }

    fn validate(&self) -> Result<(), LarkError> {
        let valid = match &self.content {
            MindnoteContent::Text { .. } => true,
            MindnoteContent::Link { link } => link.is_object(),
            MindnoteContent::User { mention_user } => mention_user.is_object(),
            MindnoteContent::Doc { mention_doc } => mention_doc.is_object(),
            MindnoteContent::Unknown { .. } => false,
        };
        if !valid || self.style.as_ref().is_some_and(|style| !style.is_object()) {
            return Err(LarkError::invalid(
                "element",
                "invalid Mindnote element or style",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[non_exhaustive]
pub struct MindnoteImage {
    pub token: String,
}

impl MindnoteImage {
    /// Use the image token returned by a Mindnote media upload.
    pub fn new(token: impl Into<String>) -> Self {
        Self {
            token: token.into(),
        }
    }
}

/// A node or a partial edit. Omitted fields stay absent on the wire.
/// Start a partial edit with [Self::update] to send only the intended fields.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct MindnoteNode {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub node_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub texts: Option<Vec<MindnoteElement>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<Vec<MindnoteElement>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub images: Option<Vec<MindnoteImage>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finish: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub highlight: Option<String>,
}

impl MindnoteNode {
    pub fn child(parent_id: impl Into<String>) -> Self {
        Self {
            parent_id: Some(parent_id.into()),
            ..Self::default()
        }
    }

    pub fn update(node_id: impl Into<String>) -> Self {
        Self {
            node_id: Some(node_id.into()),
            ..Self::default()
        }
    }

    fn validate(&self) -> Result<(), LarkError> {
        if (self.node_id.is_none() && self.parent_id.is_none())
            || self.node_id.as_ref().is_some_and(|id| id.trim().is_empty())
            || self
                .parent_id
                .as_ref()
                .is_some_and(|id| id.trim().is_empty())
        {
            return Err(LarkError::missing(
                "node_id",
                "a node_id or parent_id is required",
            ));
        }
        if self
            .images
            .iter()
            .flatten()
            .any(|image| image.token.trim().is_empty())
        {
            return Err(LarkError::missing("image_token", "image token is required"));
        }
        if !matches!(
            self.highlight.as_deref(),
            None | Some("red" | "yellow" | "pink" | "blue" | "cyan" | "olive" | "grey")
        ) {
            return Err(LarkError::invalid(
                "highlight",
                "invalid Mindnote highlight",
            ));
        }
        for element in self.texts.iter().chain(&self.notes).flatten() {
            element.validate()?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, Serialize)]
#[non_exhaustive]
pub struct CreateNodesReqBody<'a> {
    pub nodes: &'a [MindnoteNode],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub client_token: Option<&'a str>,
}

impl<'a> CreateNodesReqBody<'a> {
    pub fn new(nodes: &'a [MindnoteNode]) -> Self {
        Self {
            nodes,
            client_token: None,
        }
    }

    /// Reuse the same token for a caller-initiated retry of the same edit.
    pub fn client_token(mut self, token: &'a str) -> Self {
        self.client_token = Some(token);
        self
    }
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct ListNodesData {
    pub nodes: Option<Vec<MindnoteNode>>,
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct CreateNodesData {
    pub client_token: Option<String>,
    /// The API declares an array without specifying its item format.
    pub ids: Option<Vec<JsonValue>>,
}

impl_resp!(ListNodesResp, ListNodesData);
impl_resp!(CreateNodesResp, CreateNodesData);

impl NodeResource<'_> {
    fn validate(
        &self,
        mindnote_id: &str,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<(), LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        validate_path_id("mindnote_id", mindnote_id)?;
        if !matches!(
            user_id_type,
            None | Some("user_id" | "open_id" | "union_id")
        ) {
            return Err(LarkError::invalid_parameter("user_id_type"));
        }
        Ok(())
    }

    /// List nodes with a user or tenant token and `mindnote:node:read`.
    /// Supply the underlying Mindnote document token, including for Wiki documents.
    pub async fn list(
        &self,
        mindnote_id: &str,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<ListNodesResp, LarkError> {
        self.validate(mindnote_id, user_id_type, option)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/mindnote/v1/mindnotes/:mindnote_id/nodes",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .path_param("mindnote_id", mindnote_id)
        .query("user_id_type", user_id_type)
        .send_response::<ListNodesData, ListNodesResp>()
        .await
    }

    /// Create children or update existing nodes with `mindnote:node:create`.
    /// The SDK sends the edit once, even with a client token.
    ///
    /// ```no_run
    /// # use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
    /// use larksuite_oapi_sdk_rs::service::mindnote::{CreateNodesReqBody, MindnoteElement, MindnoteNode};
    /// # async fn example(client: &LarkClient, doc: &str, parent: &str, option: &RequestOption) -> Result<(), LarkError> {
    /// let nodes = client.mindnote().node;
    /// let mut child = MindnoteNode::child(parent);
    /// child.texts = Some(vec![MindnoteElement::text("Review budget")]);
    /// child.finish = Some(false);
    /// let edits = [child];
    /// let body = CreateNodesReqBody::new(&edits).client_token("edit-123");
    /// let result = nodes.create(doc, &body, None, option).await?;
    /// # Ok(())
    /// # }
    /// ```
    pub async fn create(
        &self,
        mindnote_id: &str,
        body: &CreateNodesReqBody<'_>,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<CreateNodesResp, LarkError> {
        self.validate(mindnote_id, user_id_type, option)?;
        if body.nodes.is_empty()
            || body
                .client_token
                .is_some_and(|token| token.trim().is_empty())
        {
            return Err(LarkError::missing(
                "nodes",
                "nodes are required and client_token cannot be blank",
            ));
        }
        for node in body.nodes {
            node.validate()?;
        }
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/mindnote/v1/mindnotes/:mindnote_id/nodes",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .path_param("mindnote_id", mindnote_id)
        .query("user_id_type", user_id_type)
        .json_body(body)?
        .without_replay()
        .send_response::<CreateNodesData, CreateNodesResp>()
        .await
    }
}
