//! Environment variables for Spark apps.

use std::collections::{BTreeMap, HashSet};
use std::fmt;

use serde::{Deserialize, Serialize};

use super::sensitive_response::{decode_response, required_segment};
use crate::config::Config;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{RestRequest, validate_user_json};
use crate::transport::SensitiveResource;

/// Target environment of a Spark app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum SparkEnvironment {
    /// Development environment.
    Dev,
    /// Published app.
    Online,
}

impl SparkEnvironment {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::Dev => "dev",
            Self::Online => "online",
        }
    }
}

/// Select an app and control which environment variable data to retain.
#[must_use]
#[derive(Debug, Clone, Copy)]
pub struct ListEnvVarsQuery<'a> {
    app_id: &'a str,
    env: SparkEnvironment,
    include_values: bool,
}

impl<'a> ListEnvVarsQuery<'a> {
    /// List development environment metadata only.
    pub fn new(app_id: &'a str) -> Self {
        Self {
            app_id,
            env: SparkEnvironment::Dev,
            include_values: false,
        }
    }

    /// Select the target environment.
    pub fn env(mut self, env: SparkEnvironment) -> Self {
        self.env = env;
        self
    }

    /// Retain returned values for [explicit access](SparkEnvVar::value).
    /// Spark can send values in either mode. This only affects local retention.
    pub fn include_values(mut self) -> Self {
        self.include_values = true;
        self
    }
}

/// One variable. Debug formatting and serialization omit its value.
#[derive(Clone, Serialize)]
#[non_exhaustive]
pub struct SparkEnvVar {
    /// Variable name as returned by Spark.
    pub key: String,
    /// Environment label if present in the response.
    pub env: Option<String>,
    #[serde(skip)]
    value: Option<String>,
}

impl SparkEnvVar {
    /// Access the sensitive value if requested and supplied by Spark.
    /// An empty value is distinct from a missing value.
    pub fn value(&self) -> Option<&str> {
        self.value.as_deref()
    }
}

impl fmt::Debug for SparkEnvVar {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SparkEnvVar")
            .field("key", &self.key)
            .field("env", &self.env)
            .finish_non_exhaustive()
    }
}

/// One response from Spark, without the original response bytes.
#[derive(Debug, Clone, Serialize)]
#[non_exhaustive]
pub struct SparkEnvVarPage {
    /// Variables in server array order or sorted by key for a map.
    pub items: Vec<SparkEnvVar>,
    /// Opaque cursor if supplied by Spark.
    pub page_token: Option<String>,
    /// Whether Spark reported further entries.
    pub has_more: Option<bool>,
}

/// Access a Spark app's environment variables.
pub struct EnvVarResource<'a> {
    pub(super) config: &'a Config,
}

impl EnvVarResource<'_> {
    /// List variables with a user access token and `spark:app:read`.
    /// Uses standard read retries and returns one page. Values are discarded
    /// unless [requested explicitly](ListEnvVarsQuery::include_values).
    pub async fn list(
        &self,
        query: &ListEnvVarsQuery<'_>,
        option: &RequestOption,
    ) -> Result<SparkEnvVarPage, LarkError> {
        validate_user_json(self.config, option)?;
        let response = RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/spark/v1/apps/:app_id/env_vars",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", required_segment("app_id", query.app_id)?)
        .json_body(&ListBody {
            env: query.env,
            scene: 2,
        })?
        .send_raw()
        .await?;
        let data: ListData =
            decode_response(SensitiveResource::SparkEnvVarList, &response)?.unwrap_or_default();
        let page = data.data.unwrap_or(data.page);
        let items = match page.items {
            Some(Entries::List(entries)) => entries
                .into_iter()
                .map(|entry| SparkEnvVar {
                    key: entry.key,
                    env: entry.env,
                    value: entry.value.filter(|_| query.include_values),
                })
                .collect(),
            Some(Entries::Map(entries)) => entries
                .into_iter()
                .map(|(key, value)| SparkEnvVar {
                    key,
                    env: None,
                    value: value.filter(|_| query.include_values),
                })
                .collect(),
            None => Vec::new(),
        };
        Ok(SparkEnvVarPage {
            items,
            page_token: page.page_token,
            has_more: page.has_more,
        })
    }
}

#[derive(Serialize)]
struct ListBody {
    env: SparkEnvironment,
    scene: u8,
}

#[derive(Default, Deserialize)]
struct ListData {
    data: Option<WirePage>,
    #[serde(flatten)]
    page: WirePage,
}

#[derive(Default, Deserialize)]
struct WirePage {
    #[serde(rename = "env_vars", alias = "envVars", alias = "items")]
    items: Option<Entries>,
    #[serde(alias = "next_page_token", alias = "nextPageToken")]
    page_token: Option<String>,
    #[serde(alias = "hasMore")]
    has_more: Option<bool>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Entries {
    List(Vec<Entry>),
    Map(BTreeMap<String, Option<String>>),
}

#[derive(Deserialize)]
struct Entry {
    key: String,
    env: Option<String>,
    value: Option<String>,
}

/// Metadata reported by Spark after creating or updating one variable.
#[derive(Debug, Deserialize, Default)]
#[non_exhaustive]
pub struct SetEnvVarResult {
    /// Server action, such as `updated`. Absent if Spark omitted it.
    pub action: Option<String>,
}

/// Metadata reported by Spark after deleting variables.
#[derive(Debug, Deserialize, Default)]
#[non_exhaustive]
pub struct DeleteEnvVarsResult {
    /// Keys confirmed by Spark, in response order. An omitted list stays absent.
    #[serde(alias = "deletedKeys")]
    pub deleted_keys: Option<Vec<String>>,
}

#[derive(Serialize)]
struct SetBody<'a> {
    env: SparkEnvironment,
    key: &'a str,
    value: &'a str,
}

#[derive(Serialize)]
struct DeleteBody<'a> {
    env: SparkEnvironment,
    keys: Vec<&'a str>,
}

fn write_key(key: &str) -> Result<&str, LarkError> {
    let key = key.trim();
    let mut bytes = key.bytes();
    if !bytes
        .next()
        .is_some_and(|b| b.is_ascii_alphabetic() || b == b'_')
        || !bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return Err(LarkError::invalid(
            "key",
            "environment variable key must match [A-Za-z_][A-Za-z0-9_]*",
        ));
    }
    Ok(key)
}

impl EnvVarResource<'_> {
    /// Create or overwrite one variable using a user token with `spark:app:write`.
    /// The key is trimmed. The value is sent verbatim and must occupy 1–4096
    /// UTF-8 bytes. Sends once, without redirects or automatic retries.
    pub async fn set(
        &self,
        app_id: &str,
        env: SparkEnvironment,
        key: &str,
        value: &str,
        option: &RequestOption,
    ) -> Result<SetEnvVarResult, LarkError> {
        validate_user_json(self.config, option)?;
        let app_id = required_segment("app_id", app_id)?;
        let key = write_key(key)?;
        if !(1..=4096).contains(&value.len()) {
            return Err(LarkError::out_of_range(
                "value",
                "environment variable value must contain 1–4096 UTF-8 bytes",
            ));
        }
        let response = RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/spark/v1/apps/:app_id/create_or_update_env_var",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", app_id)
        .json_body(&SetBody { env, key, value })?
        .without_replay()
        .send_raw()
        .await?;
        Ok(decode_response(SensitiveResource::SparkEnvVarSet, &response)?.unwrap_or_default())
    }

    /// Delete one or more variables using a user token with `spark:app:write`.
    /// Validate all keys before sending. Trim keys and keep the first occurrence
    /// of each. Sends once, without redirects or automatic retries.
    pub async fn delete(
        &self,
        app_id: &str,
        env: SparkEnvironment,
        keys: &[&str],
        option: &RequestOption,
    ) -> Result<DeleteEnvVarsResult, LarkError> {
        validate_user_json(self.config, option)?;
        let app_id = required_segment("app_id", app_id)?;
        if keys.is_empty() {
            return Err(LarkError::missing(
                "keys",
                "at least one environment variable key is required",
            ));
        }
        let mut seen = HashSet::new();
        let mut unique = Vec::with_capacity(keys.len());
        for key in keys {
            let key = write_key(key)?;
            if seen.insert(key) {
                unique.push(key);
            }
        }
        let response = RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/spark/v1/apps/:app_id/delete_env_vars",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", app_id)
        .json_body(&DeleteBody { env, keys: unique })?
        .without_replay()
        .send_raw()
        .await?;
        Ok(decode_response(SensitiveResource::SparkEnvVarDelete, &response)?.unwrap_or_default())
    }
}
