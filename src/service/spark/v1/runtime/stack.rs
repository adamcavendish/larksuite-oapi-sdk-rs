use serde::{Deserialize, Serialize};

use super::{AppResource, required_segment};
use crate::LarkError;
use crate::constants::AccessTokenType;
use crate::req::RequestOption;
use crate::service::common::{RestRequest, validate_user_json};

/// A generated JavaScript frame with one-based line and column numbers.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct SparkStackFrame<'a> {
    file_name: &'a str,
    line: u32,
    column: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    function: Option<&'a str>,
}

impl<'a> SparkStackFrame<'a> {
    /// Only the bundle's file name is sent, without directories, query or fragment.
    pub fn new(file_name: &'a str, line: u32, column: u32) -> Self {
        let path = file_name.split(['?', '#']).next().unwrap_or_default();
        Self {
            file_name: path.rsplit('/').next().unwrap_or_default().trim(),
            line,
            column,
            function: None,
        }
    }

    pub fn function(mut self, name: &'a str) -> Self {
        self.function = Some(name.trim()).filter(|s| !s.is_empty());
        self
    }
}

/// Resolve generated frames against the source maps for one Spark app build.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct SparkResolveStackTraceRequest<'a> {
    #[serde(skip)]
    app_id: &'a str,
    commit_id: &'a str,
    source_map_file_prefix: &'a str,
    frames: &'a [SparkStackFrame<'a>],
    #[serde(skip_serializing_if = "Option::is_none")]
    tenant_id: Option<&'a str>,
}

impl<'a> SparkResolveStackTraceRequest<'a> {
    pub fn new(
        app_id: &'a str,
        commit_id: &'a str,
        source_map_file_prefix: &'a str,
        frames: &'a [SparkStackFrame<'a>],
    ) -> Self {
        Self {
            app_id,
            commit_id: commit_id.trim(),
            source_map_file_prefix: source_map_file_prefix.trim(),
            frames,
            tenant_id: None,
        }
    }

    /// Supply the tenant ID recorded with the log, if available.
    pub fn tenant_id(mut self, id: &'a str) -> Self {
        self.tenant_id = Some(id.trim()).filter(|s| !s.is_empty());
        self
    }

    fn validate(&self) -> Result<(), LarkError> {
        if self.commit_id.is_empty() || self.source_map_file_prefix.is_empty() {
            return Err(LarkError::missing(
                "commit_id",
                "commit_id and source_map_file_prefix are required",
            ));
        }
        if self.frames.is_empty() {
            return Err(LarkError::missing(
                "frames",
                "at least one frame is required",
            ));
        }
        for frame in self.frames {
            if frame.file_name.is_empty() || frame.line == 0 || frame.column == 0 {
                return Err(LarkError::invalid(
                    "frames",
                    "each frame requires a file name and positive line and column numbers",
                ));
            }
        }
        Ok(())
    }
}

/// Source location returned by Spark. Original paths retain their directories.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct SparkSourceFrame {
    #[serde(alias = "file", alias = "fileName")]
    pub file_name: Option<String>,
    pub line: Option<u32>,
    pub column: Option<u32>,
    #[serde(alias = "function_name", alias = "functionName")]
    pub function: Option<String>,
}

/// Resolved frames in server order.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct SparkSourceStack {
    #[serde(alias = "source_stack", alias = "sourceStack")]
    pub frames: Vec<SparkSourceFrame>,
}

impl_resp!(SparkResolveStackTraceResp, SparkSourceStack);

impl AppResource<'_> {
    /// Resolve JavaScript frames using a user access token with `spark:app:read`.
    /// This is an explicit request independent of log and trace searches.
    pub async fn resolve_stack_trace(
        &self,
        request: &SparkResolveStackTraceRequest<'_>,
        option: &RequestOption,
    ) -> Result<SparkResolveStackTraceResp, LarkError> {
        validate_user_json(self.config, option)?;
        let app_id = required_segment("app_id", request.app_id)?;
        request.validate()?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/spark/v1/apps/:app_id/resolve_stack_trace",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", app_id)
        .json_body(request)?
        .send_response::<SparkSourceStack, SparkResolveStackTraceResp>()
        .await
    }
}
