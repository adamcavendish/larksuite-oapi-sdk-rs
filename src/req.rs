use std::collections::HashMap;
use std::path::Path;

use http::HeaderMap;
use serde::Serialize;

use crate::{AccessTokenType, LarkError};

#[derive(Clone)]
pub struct ApiReq {
    pub http_method: http::Method,
    pub api_path: String,
    pub body: Option<ReqBody>,
    pub query_params: QueryParams,
    pub path_params: PathParams,
    pub supported_access_token_types: Vec<AccessTokenType>,
}

redacted_debug!(ApiReq);

impl ApiReq {
    pub fn new(method: http::Method, path: impl Into<String>) -> Self {
        Self {
            http_method: method,
            api_path: path.into(),
            body: None,
            query_params: QueryParams::new(),
            path_params: PathParams::new(),
            supported_access_token_types: Vec::new(),
        }
    }
}

#[derive(Clone)]
pub enum ReqBody {
    Json(crate::JsonValue),
    UrlEncoded(Vec<(String, String)>),
    FormData(Vec<FormDataField>),
}

redacted_debug!(ReqBody);

impl ReqBody {
    /// Creates a JSON request body.
    ///
    /// Returns [`LarkError::Json`] when serialization fails.
    pub fn json<T: Serialize>(value: &T) -> Result<Self, LarkError> {
        Ok(Self::Json(crate::JsonValue::from_serializable(value)?))
    }
}

#[derive(Clone)]
pub struct FormDataField {
    pub name: String,
    pub value: FormDataValue,
}

redacted_debug!(FormDataField);

#[derive(Clone)]
pub enum FormDataValue {
    Text(String),
    File {
        filename: String,
        /// Shared binary content. Use `data.into()` when constructing
        /// a file field directly. Cloning the field reuses the allocation.
        data: bytes::Bytes,
        content_type: Option<String>,
    },
}

redacted_debug!(FormDataValue);

#[derive(Clone, Default)]
pub struct QueryParams(pub HashMap<String, Vec<String>>);

redacted_debug!(QueryParams);

impl QueryParams {
    pub fn new() -> Self {
        Self(HashMap::new())
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.0.get(key).and_then(|v| v.first().map(|s| s.as_str()))
    }

    pub fn set(&mut self, key: impl Into<String>, value: impl Into<String>) {
        self.0.insert(key.into(), vec![value.into()]);
    }

    pub fn add(&mut self, key: impl Into<String>, value: impl Into<String>) {
        self.0.entry(key.into()).or_default().push(value.into());
    }

    pub fn encode(&self) -> String {
        let mut pairs: Vec<(&str, &str)> = Vec::new();
        for (key, values) in &self.0 {
            for value in values {
                pairs.push((key.as_str(), value.as_str()));
            }
        }
        pairs.sort_by(|a, b| a.0.cmp(b.0).then(a.1.cmp(b.1)));
        url::form_urlencoded::Serializer::new(String::new())
            .extend_pairs(pairs)
            .finish()
    }
}

#[derive(Clone, Default)]
pub struct PathParams(pub HashMap<String, String>);

redacted_debug!(PathParams);

impl PathParams {
    pub fn new() -> Self {
        Self(HashMap::new())
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.0.get(key).map(|s| s.as_str())
    }

    pub fn set(&mut self, key: impl Into<String>, value: impl Into<String>) {
        self.0.insert(key.into(), value.into());
    }
}

/// Builder for constructing multipart form-data request bodies.
///
/// Matches the Go SDK's `larkcore.NewFormdata()` fluent API.
///
/// ```rust
/// use larksuite_oapi_sdk_rs::FormDataBuilder;
///
/// let body = FormDataBuilder::new()
///     .field("name", "document.pdf")
///     .file("file", "doc.pdf", b"contents".to_vec(), Some("application/pdf"))
///     .build();
/// ```
#[derive(Clone, Default)]
pub struct FormDataBuilder {
    fields: Vec<FormDataField>,
}

redacted_debug!(FormDataBuilder);

impl FormDataBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn field(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.fields.push(FormDataField {
            name: name.into(),
            value: FormDataValue::Text(value.into()),
        });
        self
    }

    pub fn file(
        mut self,
        name: impl Into<String>,
        filename: impl Into<String>,
        data: Vec<u8>,
        content_type: Option<impl Into<String>>,
    ) -> Self {
        self.fields.push(FormDataField {
            name: name.into(),
            value: FormDataValue::File {
                filename: filename.into(),
                data: data.into(),
                content_type: content_type.map(|s| s.into()),
            },
        });
        self
    }

    pub fn file_by_path(
        self,
        name: impl Into<String>,
        path: impl AsRef<Path>,
        content_type: Option<impl Into<String>>,
    ) -> Result<Self, LarkError> {
        let path = path.as_ref();
        let data = std::fs::read(path)?;
        let filename = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("unknown-file")
            .to_string();
        Ok(self.file(name, filename, data, content_type))
    }

    pub fn build(self) -> Vec<FormDataField> {
        self.fields
    }

    pub fn into_body(self) -> ReqBody {
        ReqBody::FormData(self.fields)
    }
}

/// Per-request options that override client-level defaults.
///
/// Explicit tokens bypass automatic token acquisition even with caching enabled.
/// When several supported tokens are provided, user takes precedence over
/// tenant, then app. Unauthenticated endpoints ignore these options.
#[derive(Clone, Default)]
pub struct RequestOption {
    /// Tenant key for marketplace multi-tenant requests.
    pub tenant_key: Option<String>,
    /// Explicit user access token (skips automatic token resolution).
    pub user_access_token: Option<String>,
    /// DPoP binding for `user_access_token`, obtained from a token response
    /// whose `token_type` was DPoP. Both token values must match.
    pub dpop_binding: Option<crate::dpop::DPoPBinding>,
    /// Explicit app access token (skips automatic token resolution).
    pub app_access_token: Option<String>,
    /// Explicit tenant access token (skips automatic token resolution).
    pub tenant_access_token: Option<String>,
    /// Attach helpdesk authorization header.
    pub need_helpdesk_auth: bool,
    /// Custom request ID for tracing.
    pub request_id: Option<String>,
    /// App ticket for marketplace app token exchange.
    pub app_ticket: Option<String>,
    /// Send body as multipart/form-data.
    pub file_upload: bool,
    /// Request file mode for [`crate::LarkClient::raw_request_typed`] on
    /// routes with the standard retry and redirect policy.
    /// Service methods using the shared JSON envelope decoder reject this option.
    /// Dedicated download methods select their own response mode.
    pub file_download: bool,
    /// Extra headers merged into this request.
    pub headers: Option<HeaderMap>,
}

redacted_debug!(RequestOption);
