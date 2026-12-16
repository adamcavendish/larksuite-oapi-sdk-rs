//! Environment variables for Spark apps.

use std::collections::BTreeMap;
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
