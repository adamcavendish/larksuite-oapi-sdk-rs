use serde::{Deserialize, Serialize};

use super::UserResource;
use crate::JsonValue;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{RestRequest, validate_user_json};

/// Select personal profile fields independently. An omitted flag keeps the
/// service default, while an explicit `false` is sent unchanged.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct UserProfilesQuery<'a> {
    pub user_ids: &'a [&'a str],
    pub user_id_type: Option<&'a str>,
    query_option: Option<ProfileFields>,
}

#[derive(Debug, Clone, Copy, Default, Serialize)]
struct ProfileFields {
    #[serde(skip_serializing_if = "Option::is_none")]
    include_personal_status: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    include_description: Option<bool>,
}

#[derive(Serialize)]
struct ProfilesBody<'a> {
    user_ids: &'a [&'a str],
    #[serde(skip_serializing_if = "Option::is_none")]
    query_option: Option<ProfileFields>,
}

impl<'a> UserProfilesQuery<'a> {
    pub fn new(user_ids: &'a [&'a str]) -> Self {
        Self {
            user_ids,
            user_id_type: None,
            query_option: None,
        }
    }

    /// The default is `open_id`. Other choices are `user_id` and `union_id`.
    pub fn user_id_type(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.user_id_type = value.into();
        self
    }

    pub fn include_personal_status(mut self, value: bool) -> Self {
        self.query_option
            .get_or_insert_default()
            .include_personal_status = Some(value);
        self
    }

    pub fn include_description(mut self, value: bool) -> Self {
        self.query_option
            .get_or_insert_default()
            .include_description = Some(value);
        self
    }
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct PersonalStatus {
    pub personal_status_id: Option<String>,
    pub title: Option<String>,
    /// Localized titles in the service's original format.
    pub i18n_title: Option<JsonValue>,
    pub icon_key: Option<String>,
    /// The service's original interval object.
    pub effective_interval: Option<JsonValue>,
    pub is_not_disturb_mode: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct ProfileDescription {
    /// An empty string represents an explicitly empty signature.
    pub default_value: Option<String>,
    pub default_locale: Option<String>,
    pub i18n_value: Option<JsonValue>,
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct UserProfile {
    pub user_id: Option<String>,
    pub personal_status: Option<PersonalStatus>,
    pub description: Option<ProfileDescription>,
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct BatchQueryUserProfilesRespData {
    /// Match results using `user_id`. Some fields may be unavailable.
    pub user_profiles: Option<Vec<UserProfile>>,
}

impl_resp!(BatchQueryUserProfilesResp, BatchQueryUserProfilesRespData);

impl UserResource<'_> {
    /// Read personal statuses and signatures via Profile v2.
    /// Requires a user access token with `profile:user_profile:read`.
    ///
    /// ```no_run
    /// # use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
    /// use larksuite_oapi_sdk_rs::service::contact::UserProfilesQuery;
    /// # async fn example(client: &LarkClient, token: String) -> Result<(), LarkError> {
    /// let option = RequestOption { user_access_token: Some(token), ..Default::default() };
    /// let query = UserProfilesQuery::new(&["ou_one", "ou_two"])
    ///     .include_personal_status(true)
    ///     .include_description(true);
    /// let profiles = client.contact().user.batch_query_profiles(&query, &option).await?;
    /// # Ok(())
    /// # }
    /// ```
    pub async fn batch_query_profiles(
        &self,
        query: &UserProfilesQuery<'_>,
        option: &RequestOption,
    ) -> Result<BatchQueryUserProfilesResp, LarkError> {
        validate_user_json(self.config, option)?;
        if query.user_ids.is_empty() || query.user_ids.iter().any(|id| id.trim().is_empty()) {
            return Err(LarkError::invalid(
                "user_ids",
                "user_ids must contain nonblank IDs",
            ));
        }
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/profile/v2/user_profiles/batch_query",
            vec![AccessTokenType::User],
            option,
        )
        .query("user_id_type", query.user_id_type)
        .json_body(&ProfilesBody {
            user_ids: query.user_ids,
            query_option: query.query_option,
        })?
        .send_response::<BatchQueryUserProfilesRespData, BatchQueryUserProfilesResp>()
        .await
    }
}
