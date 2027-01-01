use serde::{Deserialize, Serialize};

use super::{Node, NodeResource, SpaceResource};
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{
    EmptyResp, RestRequest, validate_path_id, validate_user_or_tenant_json,
};

/// What happens to a deleted Wiki node's children.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum DeleteChildren {
    /// Move direct children up to the parent of the deleted node.
    Promote,
    /// Delete the entire subtree.
    Cascade,
}

/// A single deletion target with an explicit subtree policy.
#[derive(Clone, Copy)]
#[must_use]
pub struct DeleteNodeQuery<'a> {
    space_id: &'a str,
    token: &'a str,
    obj_type: &'a str,
    children: DeleteChildren,
}

impl<'a> DeleteNodeQuery<'a> {
    /// Delete a Wiki node by its node token. A shortcut targets the shortcut itself.
    pub fn new(space_id: &'a str, node_token: &'a str, children: DeleteChildren) -> Self {
        Self {
            space_id,
            token: node_token,
            obj_type: "wiki",
            children,
        }
    }

    /// Check a [SpaceResource::node_by_token] result against the intended space and type.
    /// Use `wiki` to delete the node or a matching document type to target the
    /// backing object. A shortcut can only be deleted as a Wiki node.
    pub fn from_node(
        space_id: &'a str,
        node: &'a Node,
        obj_type: &'a str,
        children: DeleteChildren,
    ) -> Result<Self, LarkError> {
        validate_path_id("space_id", space_id)?;
        if node.space_id.as_deref() != Some(space_id) {
            return Err(LarkError::conflict(
                "space_id",
                "Wiki space does not match the resolved node",
            ));
        }
        let token = match obj_type {
            "wiki" => node.node_token.as_deref(),
            "doc" | "docx" | "sheet" | "bitable" | "mindnote" | "slides" | "file"
                if node.node_type.as_deref() == Some("origin")
                    && node.obj_type.as_deref() == Some(obj_type) =>
            {
                node.obj_token.as_deref()
            }
            _ => {
                return Err(LarkError::missing(
                    "node_token",
                    "Wiki deletion requires a node or a matching original document",
                ));
            }
        }
        .unwrap_or_default();
        validate_path_id("deletion token", token)?;
        Ok(Self {
            space_id,
            token,
            obj_type,
            children,
        })
    }
}

/// Acknowledgement for a single Wiki space or node deletion.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct WikiDeleteData {
    /// A nonempty ID indicates that deletion is still asynchronous.
    pub task_id: Option<String>,
}
redacted_debug!(WikiDeleteData);
impl_resp!(WikiDeleteResp, WikiDeleteData, redacted);

impl WikiDeleteResp {
    /// A queued deletion needs a separate task read. An absent or empty
    /// ID in a successful response means deletion completed synchronously.
    pub fn task_id(&self) -> Option<&str> {
        self.data
            .as_ref()?
            .task_id
            .as_deref()
            .filter(|id| !id.is_empty())
    }
}

async fn submit_delete(request: RestRequest<'_>) -> Result<WikiDeleteResp, LarkError> {
    let response = request
        .without_replay()
        .send_response::<WikiDeleteData, WikiDeleteResp>()
        .await?;
    if let Some(id) = response.task_id()
        && validate_path_id("task_id", id).is_err()
    {
        return Err(response
            .api_resp
            .invalid_field("data.task_id", crate::ResponseFieldFailure::Invalid));
    }
    Ok(response)
}

impl SpaceResource<'_> {
    /// Irreversibly delete a space using a user or tenant token with
    /// `wiki:space:write_only`. Sends once, without a body or automatic polling.
    /// Use [super::TaskResource::get_delete_space] for a queued deletion.
    pub async fn delete(
        &self,
        space_id: &str,
        option: &RequestOption,
    ) -> Result<WikiDeleteResp, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        validate_path_id("space_id", space_id)?;
        let request = RestRequest::new(
            self.config,
            http::Method::DELETE,
            "/open-apis/wiki/v2/spaces/:space_id",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .path_param("space_id", space_id);
        submit_delete(request).await
    }
}

impl NodeResource<'_> {
    fn delete_request<'a>(
        &'a self,
        space_id: &str,
        token: &str,
        option: &'a RequestOption,
    ) -> Result<RestRequest<'a>, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        validate_path_id("space_id", space_id)?;
        validate_path_id("deletion token", token)?;
        Ok(RestRequest::new(
            self.config,
            http::Method::DELETE,
            "/open-apis/wiki/v2/spaces/:space_id/nodes/:node_token",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .path_param("space_id", space_id)
        .path_param("node_token", token))
    }

    /// Send the legacy bodyless deletion once. Use [Self::delete_with_options]
    /// to choose what happens to children and read a queued task ID.
    pub async fn delete(
        &self,
        space_id: &str,
        node_token: &str,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        self.delete_request(space_id, node_token, option)?
            .without_replay()
            .send_empty()
            .await
    }

    /// Irreversibly delete a node with a user or tenant token and `wiki:node:create`.
    /// Sends once without a lookup or polling. Check a queued deletion with
    /// [super::TaskResource::get_delete_node] using the same identity.
    pub async fn delete_with_options(
        &self,
        query: &DeleteNodeQuery<'_>,
        option: &RequestOption,
    ) -> Result<WikiDeleteResp, LarkError> {
        #[derive(Serialize)]
        struct Body<'a> {
            obj_type: &'a str,
            include_children: bool,
        }
        let request = self
            .delete_request(query.space_id, query.token, option)?
            .json_body(&Body {
                obj_type: query.obj_type,
                include_children: query.children == DeleteChildren::Cascade,
            })?;
        submit_delete(request).await
    }
}
