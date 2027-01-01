//! Whole Base documents and the blocks in their sidebar.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{BaseInfo, V3, required, schema_request, with_app_id};
use crate::config::Config;
use crate::{JsonValue, LarkError, RequestOption};

impl BaseInfo {
    /// Creation and copy responses can return the document token as `app_token`.
    pub fn token(&self) -> Option<&str> {
        self.base_token
            .as_deref()
            .into_iter()
            .chain(self.extra.get("app_token").and_then(|v| v.as_str()))
            .map(str::trim)
            .find(|s| !s.is_empty())
    }
}

/// Create a document with the service's default first table.
#[derive(Debug, Clone, Serialize)]
#[non_exhaustive]
pub struct CreateBaseReqBody {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub folder_token: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time_zone: Option<String>,
}

impl CreateBaseReqBody {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            folder_token: None,
            time_zone: None,
        }
    }

    pub fn folder_token(mut self, token: impl Into<String>) -> Self {
        self.folder_token = Some(token.into());
        self
    }

    pub fn time_zone(mut self, zone: impl Into<String>) -> Self {
        self.time_zone = Some(zone.into());
        self
    }
}

/// Copy an entire Base. The default request can include records.
/// Call [Self::without_content] for a structure-only copy.
#[derive(Debug, Clone, Default, Serialize)]
#[non_exhaustive]
pub struct CopyBaseReqBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub folder_token: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time_zone: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub without_content: Option<bool>,
}

impl CopyBaseReqBody {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    pub fn folder_token(mut self, token: impl Into<String>) -> Self {
        self.folder_token = Some(token.into());
        self
    }

    pub fn time_zone(mut self, zone: impl Into<String>) -> Self {
        self.time_zone = Some(zone.into());
        self
    }

    pub fn without_content(mut self) -> Self {
        self.without_content = Some(true);
        self
    }
}

fn check_optional(name: &'static str, value: Option<&str>) -> Result<(), LarkError> {
    if let Some(value) = value {
        required(name, value)?;
    }
    Ok(())
}

impl_resp!(CreateBaseResp, BaseInfo);
impl_resp!(CopyBaseResp, BaseInfo);

impl<'a> V3<'a> {
    /// Create a document with `base:app:create`. No permission or table changes follow.
    pub async fn create(
        &self,
        body: &CreateBaseReqBody,
        option: &RequestOption,
    ) -> Result<CreateBaseResp, LarkError> {
        required("name", &body.name)?;
        check_optional("folder_token", body.folder_token.as_deref())?;
        check_optional("time_zone", body.time_zone.as_deref())?;
        let option = with_app_id(self.view.config, option)?;
        schema_request(
            self.view.config,
            http::Method::POST,
            "/open-apis/base/v3/bases",
            &[],
            &option,
        )?
        .without_replay()
        .json_body(body)?
        .send_response::<BaseInfo, CreateBaseResp>()
        .await
    }

    /// Copy a document with `base:app:copy`. A default copy can include records.
    pub async fn copy(
        &self,
        base_token: &str,
        body: &CopyBaseReqBody,
        option: &RequestOption,
    ) -> Result<CopyBaseResp, LarkError> {
        check_optional("name", body.name.as_deref())?;
        check_optional("folder_token", body.folder_token.as_deref())?;
        check_optional("time_zone", body.time_zone.as_deref())?;
        let option = with_app_id(self.view.config, option)?;
        schema_request(
            self.view.config,
            http::Method::POST,
            "/open-apis/base/v3/bases/:base_token/copy",
            &[("base_token", base_token)],
            &option,
        )?
        .without_replay()
        .json_body(body)?
        .send_response::<BaseInfo, CopyBaseResp>()
        .await
    }

    /// Organize the sidebar of a Base document. The `block` field serves BaseApp pages.
    pub fn sidebar(&self) -> SidebarResource<'a> {
        SidebarResource {
            config: self.view.config,
        }
    }
}

/// A resource in the document sidebar, including folders and tables.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct SidebarBlock {
    pub block_id: Option<String>,
    pub parent_id: Option<String>,
    pub name: Option<String>,
    #[serde(rename = "type")]
    pub block_type: Option<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, JsonValue>,
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct ListSidebarBlocksRespData {
    pub blocks: Option<Vec<SidebarBlock>>,
    pub total: Option<u64>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, JsonValue>,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum SidebarBlockType {
    Folder,
    Table,
    Docx,
    Dashboard,
    Workflow,
}

#[derive(Debug, Clone, Serialize)]
#[non_exhaustive]
pub struct CreateSidebarBlockReqBody {
    #[serde(rename = "type")]
    pub block_type: SidebarBlockType,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
}

impl CreateSidebarBlockReqBody {
    pub fn new(block_type: SidebarBlockType, name: impl Into<String>) -> Self {
        Self {
            block_type,
            name: name.into(),
            parent_id: None,
        }
    }

    pub fn parent_id(mut self, parent: impl Into<String>) -> Self {
        self.parent_id = Some(parent.into());
        self
    }
}

/// Choose the target folder or root and at most one relative position.
#[derive(Debug, Clone, Serialize)]
pub struct MoveSidebarBlockReqBody {
    parent_id: Option<String>,
    #[serde(flatten)]
    position: Option<SiblingPosition>,
}

#[derive(Debug, Clone, Serialize)]
enum SiblingPosition {
    #[serde(rename = "before_id")]
    Before(String),
    #[serde(rename = "after_id")]
    After(String),
}

impl MoveSidebarBlockReqBody {
    /// Move to the root by sending `parent_id: null`.
    pub fn root() -> Self {
        Self {
            parent_id: None,
            position: None,
        }
    }

    pub fn under(parent: impl Into<String>) -> Self {
        Self {
            parent_id: Some(parent.into()),
            position: None,
        }
    }

    /// Replace any previous position with a position before this sibling.
    pub fn before(mut self, id: impl Into<String>) -> Self {
        self.position = Some(SiblingPosition::Before(id.into()));
        self
    }

    /// Replace any previous position with a position after this sibling.
    pub fn after(mut self, id: impl Into<String>) -> Self {
        self.position = Some(SiblingPosition::After(id.into()));
        self
    }
}

impl_resp!(ListSidebarBlocksResp, ListSidebarBlocksRespData);
impl_resp!(CreateSidebarBlockResp, SidebarBlock);
impl_resp!(MoveSidebarBlockResp, SidebarBlock);
impl_resp!(RenameSidebarBlockResp, SidebarBlock);
impl_resp!(DeleteSidebarBlockResp, SidebarBlock);

pub struct SidebarResource<'a> {
    config: &'a Config,
}

impl SidebarResource<'_> {
    /// List blocks, optionally within a folder. This POST is a retryable read.
    pub async fn list(
        &self,
        base_token: &str,
        parent_id: Option<&str>,
        option: &RequestOption,
    ) -> Result<ListSidebarBlocksResp, LarkError> {
        check_optional("parent_id", parent_id)?;
        let mut body = BTreeMap::new();
        if let Some(parent) = parent_id {
            body.insert("parent_id", parent);
        }
        let option = with_app_id(self.config, option)?;
        schema_request(
            self.config,
            http::Method::POST,
            "/open-apis/base/v3/bases/:base_token/blocks/list",
            &[("base_token", base_token)],
            &option,
        )?
        .json_body(&body)?
        .send_response::<ListSidebarBlocksRespData, ListSidebarBlocksResp>()
        .await
    }

    /// Create one sidebar resource.
    pub async fn create(
        &self,
        base_token: &str,
        body: &CreateSidebarBlockReqBody,
        option: &RequestOption,
    ) -> Result<CreateSidebarBlockResp, LarkError> {
        required("name", &body.name)?;
        check_optional("parent_id", body.parent_id.as_deref())?;
        let option = with_app_id(self.config, option)?;
        schema_request(
            self.config,
            http::Method::POST,
            "/open-apis/base/v3/bases/:base_token/blocks",
            &[("base_token", base_token)],
            &option,
        )?
        .without_replay()
        .json_body(body)?
        .send_response::<SidebarBlock, CreateSidebarBlockResp>()
        .await
    }

    /// Reorder a block or move it into a different folder.
    pub async fn move_to(
        &self,
        base_token: &str,
        block_id: &str,
        destination: &MoveSidebarBlockReqBody,
        option: &RequestOption,
    ) -> Result<MoveSidebarBlockResp, LarkError> {
        check_optional("parent_id", destination.parent_id.as_deref())?;
        if let Some(SiblingPosition::Before(id) | SiblingPosition::After(id)) =
            &destination.position
        {
            required("sibling ID", id)?;
        }
        let option = with_app_id(self.config, option)?;
        schema_request(
            self.config,
            http::Method::POST,
            "/open-apis/base/v3/bases/:base_token/blocks/:block_id/move",
            &[("base_token", base_token), ("block_id", block_id)],
            &option,
        )?
        .without_replay()
        .json_body(destination)?
        .send_response::<SidebarBlock, MoveSidebarBlockResp>()
        .await
    }

    pub async fn rename(
        &self,
        base_token: &str,
        block_id: &str,
        name: &str,
        option: &RequestOption,
    ) -> Result<RenameSidebarBlockResp, LarkError> {
        required("name", name)?;
        let option = with_app_id(self.config, option)?;
        schema_request(
            self.config,
            http::Method::POST,
            "/open-apis/base/v3/bases/:base_token/blocks/:block_id/rename",
            &[("base_token", base_token), ("block_id", block_id)],
            &option,
        )?
        .without_replay()
        .json_body(&serde_json::json!({"name":name}))?
        .send_response::<SidebarBlock, RenameSidebarBlockResp>()
        .await
    }

    /// Delete one block. Never traverses a folder's children.
    pub async fn delete(
        &self,
        base_token: &str,
        block_id: &str,
        option: &RequestOption,
    ) -> Result<DeleteSidebarBlockResp, LarkError> {
        let option = with_app_id(self.config, option)?;
        schema_request(
            self.config,
            http::Method::DELETE,
            "/open-apis/base/v3/bases/:base_token/blocks/:block_id",
            &[("base_token", base_token), ("block_id", block_id)],
            &option,
        )?
        .without_replay()
        .send_response::<SidebarBlock, DeleteSidebarBlockResp>()
        .await
    }
}
