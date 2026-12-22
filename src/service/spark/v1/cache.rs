//! Spark application runtime cache.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize};

use super::SparkEnvironment;
use super::sensitive_response::{decode_response, invalid_response, required_segment};
use crate::config::Config;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{RestRequest, validate_user_json};
use crate::transport::SensitiveResource;

/// A single application cache key for [CacheResource::get] or [CacheResource::delete].
#[must_use]
#[derive(Clone, Copy)]
pub struct SparkCacheKey<'a> {
    app_id: &'a str,
    key: &'a str,
    env: Option<SparkEnvironment>,
}

impl<'a> SparkCacheKey<'a> {
    /// Use the exact key in the environment selected by Spark, which may be online.
    pub fn new(app_id: &'a str, key: &'a str) -> Self {
        Self {
            app_id,
            key,
            env: None,
        }
    }

    /// Restrict this operation to one runtime environment.
    pub fn env(mut self, env: SparkEnvironment) -> Self {
        self.env = Some(env);
        self
    }

    fn validate(&self) -> Result<&str, LarkError> {
        if self.key.trim().is_empty() {
            return Err(LarkError::IllegalParam(
                "a nonblank cache key is required".into(),
            ));
        }
        required_segment("app_id", self.app_id)
    }
}

/// One cache lookup. Debug output and serialization omit the cached value.
#[derive(Clone, Serialize)]
#[non_exhaustive]
pub struct SparkCacheEntry {
    /// Resolved environment, when reported by Spark.
    pub env: Option<String>,
    /// False if the key is missing or expired.
    pub exists: bool,
    /// Remaining lifetime in milliseconds, when reported for a hit.
    pub ttl_ms: Option<i64>,
    #[serde(skip)]
    value: Option<String>,
}

impl SparkCacheEntry {
    /// Read the original string without parsing embedded JSON.
    /// An empty string is distinct from a missing value.
    pub fn value(&self) -> Option<&str> {
        self.value.as_deref()
    }
}

impl fmt::Debug for SparkCacheEntry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SparkCacheEntry")
            .field("env", &self.env)
            .field("exists", &self.exists)
            .field("ttl_ms", &self.ttl_ms)
            .finish_non_exhaustive()
    }
}

/// The reported outcome of deleting a key or clearing an environment.
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[non_exhaustive]
pub struct SparkCacheRemoval {
    /// Resolved environment, when reported by Spark.
    pub env: Option<String>,
    /// Zero means no keys were removed. An omitted count is unknown.
    #[serde(default, deserialize_with = "optional_integer")]
    pub deleted_key_count: Option<u64>,
}

#[derive(Deserialize)]
struct Lookup {
    env: Option<String>,
    #[serde(deserialize_with = "exists")]
    exists: bool,
    #[serde(default, deserialize_with = "optional_integer")]
    ttl_ms: Option<i64>,
    value: Option<String>,
}

// Spark also returns booleans and integer fields as strings.
fn exists<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Flag {
        Bool(bool),
        Text(String),
    }
    match Flag::deserialize(d)? {
        Flag::Bool(value) => Ok(value),
        Flag::Text(text) if text.trim().eq_ignore_ascii_case("true") => Ok(true),
        Flag::Text(text) if text.trim().eq_ignore_ascii_case("false") => Ok(false),
        Flag::Text(_) => Err(serde::de::Error::custom("invalid cache presence flag")),
    }
}

fn optional_integer<'de, T, D>(d: D) -> Result<Option<T>, D::Error>
where
    T: Deserialize<'de> + FromStr,
    D: Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Integer<T> {
        Number(T),
        Text(String),
    }
    match Option::<Integer<T>>::deserialize(d)? {
        Some(Integer::Number(n)) => Ok(Some(n)),
        Some(Integer::Text(s)) => s
            .trim()
            .parse()
            .map(Some)
            .map_err(|_| serde::de::Error::custom("invalid cache integer")),
        None => Ok(None),
    }
}

/// Read and invalidate a Spark application's runtime cache.
pub struct CacheResource<'a> {
    pub(super) config: &'a Config,
}

impl CacheResource<'_> {
    /// Read one key with a user token and `spark:app:read`.
    /// Retries the same GET under the client's retry policy.
    pub async fn get(
        &self,
        target: &SparkCacheKey<'_>,
        option: &RequestOption,
    ) -> Result<SparkCacheEntry, LarkError> {
        validate_user_json(self.config, option)?;
        let response = RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/spark/v1/apps/:app_id/cache",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", target.validate()?)
        .query("key", target.key)
        .query("env", target.env.map(SparkEnvironment::as_str))
        .retry_same_request()
        .send_raw()
        .await?;
        let resource = SensitiveResource::SparkCache;
        let data: Lookup = decode_response(resource, &response)?
            .ok_or_else(|| invalid_response(resource, &response, "missing cache lookup"))?;
        Ok(SparkCacheEntry {
            env: data.env,
            exists: data.exists,
            ttl_ms: data.ttl_ms.filter(|_| data.exists),
            value: data.value.filter(|_| data.exists),
        })
    }

    /// Delete one key with a user token and `spark:app:write`.
    /// A missing key is a successful deletion of zero entries. This request is
    /// sent once so a retry cannot remove a newly populated value.
    pub async fn delete(
        &self,
        target: &SparkCacheKey<'_>,
        option: &RequestOption,
    ) -> Result<SparkCacheRemoval, LarkError> {
        validate_user_json(self.config, option)?;
        let response = RestRequest::new(
            self.config,
            http::Method::DELETE,
            "/open-apis/spark/v1/apps/:app_id/cache",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", target.validate()?)
        .query("key", target.key)
        .query("env", target.env.map(SparkEnvironment::as_str))
        .without_replay()
        .send_raw()
        .await?;
        Ok(decode_response(SensitiveResource::SparkCache, &response)?.unwrap_or_default())
    }

    /// Clear every key in one environment with a user token and `spark:app:write`.
    /// Passing `None` lets Spark select the environment, which may be online.
    /// Sends once without retries or redirects.
    pub async fn clear(
        &self,
        app_id: &str,
        env: Option<SparkEnvironment>,
        option: &RequestOption,
    ) -> Result<SparkCacheRemoval, LarkError> {
        #[derive(Serialize)]
        struct ClearBody {
            #[serde(skip_serializing_if = "Option::is_none")]
            env: Option<SparkEnvironment>,
        }

        validate_user_json(self.config, option)?;
        let response = RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/spark/v1/apps/:app_id/cache/clear",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", required_segment("app_id", app_id)?)
        .json_body(&ClearBody { env })?
        .without_replay()
        .send_raw()
        .await?;
        Ok(decode_response(SensitiveResource::SparkCacheClear, &response)?.unwrap_or_default())
    }
}
