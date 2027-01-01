use super::V1;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{RestRequest, validate_path_id, validate_user_or_tenant_json};

/// Request body for cancel user migration.
#[derive(Clone, Default, serde::Serialize)]
#[non_exhaustive]
pub struct CancelUserMigrationReqBody {
    /// User IDs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_ids: Option<Vec<String>>,
}
redacted_debug!(CancelUserMigrationReqBody);

/// Request body for create user migration.
#[derive(Clone, Default, serde::Serialize)]
#[non_exhaustive]
pub struct CreateUserMigrationReqBody {
    /// User IDs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_ids: Option<Vec<String>>,
    /// Dest geo.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dest_geo: Option<String>,
}
redacted_debug!(CreateUserMigrationReqBody);

/// Response data for create user migration.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct CreateUserMigrationRespData {
    /// User migrations.
    #[serde(default)]
    pub user_migrations: Option<Vec<UserMigration>>,
}
redacted_debug!(CreateUserMigrationRespData);

/// Response data for get multi geo entity tenant.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct GetMultiGeoEntityTenantRespData {
    /// Tenant.
    #[serde(default)]
    pub tenant: Option<Tenant>,
}
redacted_debug!(GetMultiGeoEntityTenantRespData);

/// Response data for get user migration.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct GetUserMigrationRespData {
    /// User migration.
    #[serde(default)]
    pub user_migration: Option<UserMigration>,
}
redacted_debug!(GetUserMigrationRespData);

/// Request body for search user migration.
#[derive(Clone, Default, serde::Serialize)]
#[non_exhaustive]
pub struct SearchUserMigrationReqBody {
    /// User IDs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_ids: Option<Vec<String>>,
}
redacted_debug!(SearchUserMigrationReqBody);

/// Response data for search user migration.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct SearchUserMigrationRespData {
    /// Items.
    #[serde(default)]
    pub items: Option<Vec<UserMigration>>,
}
redacted_debug!(SearchUserMigrationRespData);

/// Tenant.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct Tenant {
    /// Available geo locations.
    #[serde(default)]
    pub available_geo_locations: Option<Vec<String>>,
}
redacted_debug!(Tenant);

/// User migration.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct UserMigration {
    /// User ID.
    #[serde(default)]
    pub user_id: Option<String>,
    /// Dest geo.
    #[serde(default)]
    pub dest_geo: Option<String>,
    /// Task ID.
    #[serde(default)]
    pub task_id: Option<String>,
    /// Status.
    #[serde(default)]
    pub status: Option<String>,
    /// Progress.
    #[serde(default)]
    pub progress: Option<i64>,
}
redacted_debug!(UserMigration);
impl_resp!(
    GetMultiGeoEntityTenantResp,
    GetMultiGeoEntityTenantRespData,
    redacted
);
impl_resp!(
    CreateUserMigrationResp,
    CreateUserMigrationRespData,
    redacted
);
impl_resp!(GetUserMigrationResp, GetUserMigrationRespData, redacted);
impl_resp!(
    SearchUserMigrationResp,
    SearchUserMigrationRespData,
    redacted
);

/// Operations for multi geo entity.
pub struct MultiGeoEntityResource<'a> {
    config: &'a crate::config::Config,
}

/// Operations for user migration.
pub struct UserMigrationResource<'a> {
    config: &'a crate::config::Config,
}
impl<'a> V1<'a> {
    /// Access multi geo entity operations.
    pub fn multi_geo_entity(&self) -> MultiGeoEntityResource<'a> {
        MultiGeoEntityResource {
            config: self.openapi_log.config,
        }
    }

    /// Access user migration operations.
    pub fn user_migration(&self) -> UserMigrationResource<'a> {
        UserMigrationResource {
            config: self.openapi_log.config,
        }
    }
}

impl MultiGeoEntityResource<'_> {
    /// GET `/open-apis/security_and_compliance/v1/multi_geo_entity/tenant`. Requires a user or tenant token.
    /// Retries use the original URL. Redirects are disabled.
    pub async fn get(
        &self,
        option: &RequestOption,
    ) -> Result<GetMultiGeoEntityTenantResp, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/security_and_compliance/v1/multi_geo_entity/tenant",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .retry_same_request()
        .send_response::<GetMultiGeoEntityTenantRespData, GetMultiGeoEntityTenantResp>()
        .await
    }
}

impl UserMigrationResource<'_> {
    /// POST `/open-apis/security_and_compliance/v1/user_migrations/cancel`. Requires a user or tenant token.
    /// Sends once without retries or redirects.
    pub async fn cancel(
        &self,
        user_id_type: Option<&str>,
        body: &CancelUserMigrationReqBody,
        option: &RequestOption,
    ) -> Result<crate::service::common::EmptyResp, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/security_and_compliance/v1/user_migrations/cancel",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .query("user_id_type", user_id_type)
        .without_replay()
        .json_body(body)?
        .send_empty()
        .await
    }

    /// POST `/open-apis/security_and_compliance/v1/user_migrations`. Requires a user or tenant token.
    /// Sends once without retries or redirects.
    pub async fn create(
        &self,
        user_id_type: Option<&str>,
        body: &CreateUserMigrationReqBody,
        option: &RequestOption,
    ) -> Result<CreateUserMigrationResp, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        if body
            .dest_geo
            .as_deref()
            .is_none_or(|geo| !(2..=10).contains(&geo.chars().count()))
        {
            return Err(LarkError::out_of_range(
                "dest_geo",
                "dest_geo requires 2 to 10 characters",
            ));
        }
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/security_and_compliance/v1/user_migrations",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .query("user_id_type", user_id_type)
        .without_replay()
        .json_body(body)?
        .send_response::<CreateUserMigrationRespData, CreateUserMigrationResp>()
        .await
    }

    /// GET `/open-apis/security_and_compliance/v1/user_migrations/:user_id`. Requires a user or tenant token.
    /// Retries use the original URL. Redirects are disabled.
    pub async fn get(
        &self,
        user_id: &str,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<GetUserMigrationResp, LarkError> {
        validate_path_id("user_id", user_id)?;
        validate_user_or_tenant_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/security_and_compliance/v1/user_migrations/:user_id",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .path_param("user_id", user_id)
        .query("user_id_type", user_id_type)
        .retry_same_request()
        .send_response::<GetUserMigrationRespData, GetUserMigrationResp>()
        .await
    }

    /// POST `/open-apis/security_and_compliance/v1/user_migrations/search`. Requires a user or tenant token.
    /// Sends once without retries or redirects.
    pub async fn search(
        &self,
        user_id_type: Option<&str>,
        body: &SearchUserMigrationReqBody,
        option: &RequestOption,
    ) -> Result<SearchUserMigrationResp, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/security_and_compliance/v1/user_migrations/search",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .query("user_id_type", user_id_type)
        .without_replay()
        .json_body(body)?
        .send_response::<SearchUserMigrationRespData, SearchUserMigrationResp>()
        .await
    }
}
