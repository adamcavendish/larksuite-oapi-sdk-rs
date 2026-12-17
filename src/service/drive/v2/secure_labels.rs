use serde::{Deserialize, Serialize};

use super::V2;
use crate::config::Config;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{
    EmptyResp, PageQuery, RestRequest, validate_path_id, validate_user_json,
};

/// A secure label available to the current user.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct SecureLabel {
    /// Decimal ID accepted by [SecureLabelsResource::update].
    pub id: Option<String>,
    /// Localized display name.
    pub name: Option<String>,
}

/// One page of the current user's secure labels.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct ListSecureLabelsRespData {
    /// Labels in server order, if supplied.
    pub items: Option<Vec<SecureLabel>>,
    /// Whether Drive reports additional pages.
    pub has_more: Option<bool>,
    /// Opaque cursor for the next request.
    pub page_token: Option<String>,
}

impl_resp!(ListSecureLabelsResp, ListSecureLabelsRespData);

/// Pagination and language for [SecureLabelsResource::list].
#[derive(Debug, Clone, Copy, Default)]
#[must_use]
pub struct ListSecureLabelsQuery<'a> {
    page: PageQuery<'a>,
    lang: Option<&'a str>,
}

impl<'a> ListSecureLabelsQuery<'a> {
    /// Request the first page of ten labels in the default language.
    pub fn new() -> Self {
        Self::default()
    }

    /// Set the page size (1–10) and optional cursor from a previous response.
    pub fn page(mut self, page: PageQuery<'a>) -> Self {
        self.page = page;
        self
    }

    /// Request display names in Chinese (`zh`), English (`en`) or Japanese (`ja`).
    pub fn lang(mut self, lang: &'a str) -> Self {
        self.lang = Some(lang);
        self
    }
}

/// User-authorized Drive secure label operations.
pub struct SecureLabelsResource<'a> {
    config: &'a Config,
}

impl<'a> V2<'a> {
    /// List available secure labels or set one on a Drive resource.
    pub fn secure_labels(&self) -> SecureLabelsResource<'a> {
        SecureLabelsResource {
            config: self.file.config,
        }
    }
}

#[derive(Serialize)]
struct UpdateLabel<'a> {
    id: &'a str,
}

impl SecureLabelsResource<'_> {
    /// Read one page with a user token and `docs:secure_label:readonly`.
    /// This read follows the configured retry policy.
    pub async fn list(
        &self,
        query: &ListSecureLabelsQuery<'_>,
        option: &RequestOption,
    ) -> Result<ListSecureLabelsResp, LarkError> {
        validate_user_json(self.config, option)?;
        let size = query.page.page_size.unwrap_or(10);
        if !(1..=10).contains(&size) {
            return Err(LarkError::IllegalParam(
                "page_size must be between 1 and 10".into(),
            ));
        }
        if !matches!(query.lang, None | Some("zh" | "en" | "ja")) {
            return Err(LarkError::IllegalParam("lang must be zh, en or ja".into()));
        }
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/drive/v2/my_secure_labels",
            vec![AccessTokenType::User],
            option,
        )
        .query("page_size", size)
        .query(
            "page_token",
            query.page.page_token.filter(|s| !s.is_empty()),
        )
        .query("lang", query.lang)
        .send_response::<ListSecureLabelsRespData, ListSecureLabelsResp>()
        .await
    }

    /// Set a secure label with a user token and `docs:secure_label:write_only`.
    /// Pass a bare token, its type (`doc`, `docx`, `sheet`, `file`, `wiki`,
    /// `bitable`, `mindnote` or `slides`) and a decimal [SecureLabel::id].
    ///
    /// Sends one PATCH without a preliminary lookup, retries or redirects.
    /// Error 1063013 means a downgrade requires approval in the document.
    pub async fn update(
        &self,
        file_token: &str,
        file_type: &str,
        label_id: &str,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        validate_user_json(self.config, option)?;
        validate_path_id("file_token", file_token)?;
        if file_token.chars().any(|c| {
            c.is_control()
                || c.is_whitespace()
                || matches!(c, '/' | '\\' | '?' | '#' | '%' | '\u{200b}'..='\u{200d}' |
                    '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}')
        }) {
            return Err(LarkError::IllegalParam("expected a bare file token".into()));
        }
        if !matches!(
            file_type,
            "doc" | "docx" | "sheet" | "file" | "wiki" | "bitable" | "mindnote" | "slides"
        ) {
            return Err(LarkError::IllegalParam(
                "unsupported secure label target type".into(),
            ));
        }
        let id = label_id.trim();
        if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
            return Err(LarkError::IllegalParam(
                "expected a decimal secure label ID".into(),
            ));
        }
        RestRequest::new(
            self.config,
            http::Method::PATCH,
            "/open-apis/drive/v2/files/:file_token/secure_label",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("file_token", file_token)
        .query("type", file_type)
        .json_body(&UpdateLabel { id })?
        .without_replay()
        .send_empty()
        .await
    }
}
