//! Per-operation rules for message delivery and its supporting resources.
//! Match the logical route before a gateway can replace its path.

use http::Method;

use self::Identity::{Either, Tenant, User};
use self::Operation::{Download, Forward, Read, Send, Upload, Write};
use super::{ReplayPolicy, build_url};
use crate::constants::AccessTokenType;
use crate::req::{ApiReq, ReqBody, RequestOption};
use crate::service::common::{
    validate_path_id, validate_tenant_json, validate_user_json, validate_user_or_tenant,
    validate_user_or_tenant_json,
};
use crate::{Config, LarkError};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Operation {
    Read,
    Download,
    Upload,
    Write,
    Send,
    Forward,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Identity {
    Tenant,
    User,
    Either,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Route {
    pub(super) template: &'static str,
    operation: Operation,
    identity: Identity,
}

impl Route {
    pub(super) fn find(path: &str, method: &Method) -> Option<Self> {
        let path = path.trim_end_matches('/');
        path.match_indices("/open-apis/").find_map(|(start, _)| {
            let path = &path[start..];
            let routes = match path.strip_prefix("/open-apis/")?.split_once('/')?.0 {
                "im" => IM,
                "cardkit" => CARDKIT,
                "docx" | "application" => SUPPORT,
                _ => return None,
            };
            routes
                .iter()
                .find_map(|(verb, template, identity, operation)| {
                    (verb == method && super::diagnostics::matches_template(path, template))
                        .then_some(Self {
                            template,
                            operation: *operation,
                            identity: *identity,
                        })
                })
        })
    }

    pub(super) fn is_read(self) -> bool {
        matches!(self.operation, Read | Download)
    }

    // The five IM delivery routes define 230049 as "The message is being sent".
    // A nonzero code in this case does not establish a rejection.
    pub(super) fn pending_delivery(self, code: i64) -> bool {
        matches!(self.operation, Send | Forward) && code == 230049
    }

    pub(super) fn is_download(self) -> bool {
        self.operation == Operation::Download
    }

    pub(super) fn replay(self, req: &ApiReq) -> ReplayPolicy {
        match self.operation {
            Operation::Read | Operation::Download => ReplayPolicy::Standard,
            Operation::Send | Operation::Forward if self.key(req).is_some() => {
                ReplayPolicy::SameRequest
            }
            _ => ReplayPolicy::Never,
        }
    }

    fn key(self, req: &ApiReq) -> Option<&str> {
        // A second query string, fragment, form or arbitrary byte payload
        // provides no reliable evidence of the key on the wire.
        if req.api_path.contains(['?', '#']) {
            return None;
        }
        let Some(ReqBody::Json(body)) = &req.body else {
            return None;
        };
        let key = match self.operation {
            Operation::Send => body.get("uuid")?.as_str()?,
            Operation::Forward => {
                let [key] = req.query_params.0.get("uuid")?.as_slice() else {
                    return None;
                };
                key.as_str()
            }
            _ => return None,
        };
        valid_key(key).then_some(key)
    }

    fn validate_path(self, req: &ApiReq) -> Result<(), LarkError> {
        let path = req
            .api_path
            .split(['?', '#'])
            .next()
            .unwrap_or_default()
            .trim_end_matches('/');
        // URL normalization can turn GET /messages/. into the list route.
        // Validate the caller's original operation before using the resolved one.
        let declared = Self::find(path, &req.http_method).unwrap_or(self);
        // A raw caller may name a placeholder differently from our template.
        // Never use an untrusted placeholder name in diagnostics.
        for (part, actual) in declared.template.rsplit('/').zip(path.rsplit('/')) {
            let Some(field) = part.strip_prefix(':') else {
                continue;
            };
            if let Some(name) = actual.strip_prefix(':') {
                let value = req
                    .path_params
                    .get(name)
                    .ok_or_else(|| LarkError::missing(field, "missing path parameter"))?;
                validate_path_id(field, value)?;
            } else {
                let value = percent_encoding::percent_decode_str(actual).decode_utf8_lossy();
                validate_path_id(field, &value)?;
            }
        }
        Ok(())
    }

    pub(super) fn validate(
        self,
        config: &Config,
        req: &ApiReq,
        option: &RequestOption,
    ) -> Result<(), LarkError> {
        if config.base_url.contains(['?', '#']) {
            return Err(LarkError::invalid(
                "base_url",
                "use a base URL without a query or fragment",
            ));
        }
        self.validate_path(req)?;
        let tokens = &req.supported_access_token_types;
        let user_mode = matches!(self.operation, Operation::Send | Operation::Forward)
            && match &req.body {
                Some(ReqBody::Json(body)) => {
                    body.get("send_mode").is_some_and(|value| !value.is_null())
                }
                Some(ReqBody::FormData(fields)) => {
                    fields.iter().any(|field| field.name == "send_mode")
                }
                Some(ReqBody::UrlEncoded(fields)) => {
                    fields.iter().any(|(name, _)| name == "send_mode")
                }
                None => false,
            };
        let identity = if user_mode {
            Identity::User
        } else {
            self.identity
        };
        let supported = match identity {
            Identity::User => AccessTokenType::User,
            Identity::Tenant => AccessTokenType::Tenant,
            Identity::Either if option.user_access_token.is_some() => AccessTokenType::User,
            Identity::Either => AccessTokenType::Tenant,
        };
        if !tokens.contains(&supported)
            || tokens.contains(&AccessTokenType::None)
            || option.app_access_token.is_some()
            || (identity == Identity::Tenant && option.user_access_token.is_some())
        {
            return Err(LarkError::unsupported(
                "access_token",
                "select a supported message identity",
            ));
        }
        if option.file_upload && self.operation != Operation::Upload {
            return Err(LarkError::unsupported(
                "file_upload",
                "only uploads accept multipart mode",
            ));
        }
        match identity {
            Identity::User => validate_user_json(config, option),
            Identity::Tenant => validate_tenant_json(config, option),
            Identity::Either if self.operation == Operation::Download => {
                validate_user_or_tenant(config, option)
            }
            Identity::Either => validate_user_or_tenant_json(config, option),
        }
    }

    pub(super) fn resolve_delivery(
        self,
        config: &Config,
        req: &ApiReq,
    ) -> Result<Option<String>, LarkError> {
        if !matches!(self.operation, Operation::Send | Operation::Forward) {
            return Ok(None);
        }
        let logical = build_url(config, req);
        let Some(resolver) = &config.platform_url_resolver else {
            return Ok(Some(logical));
        };
        let destination = crate::url_resolver::resolve(Some(resolver), &logical)?;
        if self.operation == Operation::Forward
            && let Some(key) = self.key(req)
            && !url::Url::parse(&destination).is_ok_and(|url| {
                url.query_pairs()
                    .filter(|(name, _)| name == "uuid")
                    .map(|(_, value)| value)
                    .eq([key])
            })
        {
            return Err(LarkError::conflict(
                "uuid",
                "the gateway must preserve the forwarding key",
            ));
        }
        Ok(Some(destination))
    }
}

fn valid_key(key: &str) -> bool {
    !key.trim().is_empty() && key.chars().count() <= 50 && !key.chars().any(char::is_control)
}

pub(crate) fn validate_message_key(key: Option<&str>) -> Result<(), LarkError> {
    if key.is_some_and(|key| !valid_key(key)) {
        return Err(LarkError::invalid(
            "uuid",
            "expected a nonblank key of at most 50 characters without control characters",
        ));
    }
    Ok(())
}

// Keep literal actions ahead of a variable occupying the same segment.
const IM: &[(Method, &str, Identity, Operation)] = &[
    (Method::POST, "/open-apis/im/v1/messages", Either, Send),
    (
        Method::POST,
        "/open-apis/im/v1/messages/:message_id/reply",
        Either,
        Send,
    ),
    (
        Method::POST,
        "/open-apis/im/v1/messages/:message_id/forward",
        Either,
        Forward,
    ),
    (
        Method::POST,
        "/open-apis/im/v1/messages/merge_forward",
        Either,
        Forward,
    ),
    (
        Method::POST,
        "/open-apis/im/v1/threads/:thread_id/forward",
        Either,
        Forward,
    ),
    (Method::POST, "/open-apis/im/v1/files", Either, Upload),
    (Method::POST, "/open-apis/im/v1/images", Either, Upload),
    (
        Method::GET,
        "/open-apis/im/v1/files/:file_key",
        Either,
        Download,
    ),
    (
        Method::GET,
        "/open-apis/im/v1/images/:image_key",
        Either,
        Download,
    ),
    (
        Method::GET,
        "/open-apis/im/v1/messages/:message_id/resources/:file_key",
        Either,
        Download,
    ),
    (Method::GET, "/open-apis/im/v1/messages", Either, Read),
    (Method::GET, "/open-apis/im/v1/messages/mget", Either, Read),
    (
        Method::GET,
        "/open-apis/im/v1/messages/:message_id",
        Either,
        Read,
    ),
    (
        Method::POST,
        "/open-apis/im/v1/messages/search",
        Either,
        Read,
    ),
    (
        Method::POST,
        "/open-apis/im/v1/messages/reactions/batch_query",
        Either,
        Read,
    ),
    (
        Method::GET,
        "/open-apis/im/v1/messages/:message_id/reactions",
        Either,
        Read,
    ),
    (
        Method::GET,
        "/open-apis/im/v1/messages/:message_id/read_users",
        Either,
        Read,
    ),
    (
        Method::PATCH,
        "/open-apis/im/v1/messages/:message_id",
        Either,
        Write,
    ),
    (
        Method::PUT,
        "/open-apis/im/v1/messages/:message_id",
        Either,
        Write,
    ),
    (
        Method::DELETE,
        "/open-apis/im/v1/messages/:message_id",
        Either,
        Write,
    ),
    (
        Method::POST,
        "/open-apis/im/v1/messages/:message_id/reactions",
        Either,
        Write,
    ),
    (
        Method::DELETE,
        "/open-apis/im/v1/messages/:message_id/reactions/:reaction_id",
        Either,
        Write,
    ),
    (
        Method::POST,
        "/open-apis/im/v1/messages/read_status",
        User,
        Read,
    ),
    (
        Method::POST,
        "/open-apis/im/v1/messages/:message_id/push_follow_up",
        Tenant,
        Write,
    ),
    (
        Method::PATCH,
        "/open-apis/im/v1/messages/:message_id/urgent_app",
        Tenant,
        Write,
    ),
    (
        Method::PATCH,
        "/open-apis/im/v1/messages/:message_id/urgent_phone",
        Tenant,
        Write,
    ),
    (
        Method::PATCH,
        "/open-apis/im/v1/messages/:message_id/urgent_sms",
        Tenant,
        Write,
    ),
];

const CARDKIT: &[(Method, &str, Identity, Operation)] = &[
    (
        Method::POST,
        "/open-apis/cardkit/v1/card_instances",
        Tenant,
        Write,
    ),
    (
        Method::PUT,
        "/open-apis/cardkit/v1/card_instances/:instance_id",
        Tenant,
        Write,
    ),
    (Method::POST, "/open-apis/cardkit/v1/cards", Tenant, Write),
    (
        Method::PUT,
        "/open-apis/cardkit/v1/cards/:card_id",
        Tenant,
        Write,
    ),
    (
        Method::POST,
        "/open-apis/cardkit/v1/cards/:card_id/batch_update",
        Tenant,
        Write,
    ),
    (
        Method::PATCH,
        "/open-apis/cardkit/v1/cards/:card_id/settings",
        Tenant,
        Write,
    ),
    (
        Method::POST,
        "/open-apis/cardkit/v1/cards/:card_id/elements",
        Tenant,
        Write,
    ),
    (
        Method::PUT,
        "/open-apis/cardkit/v1/cards/:card_id/elements/:element_id",
        Tenant,
        Write,
    ),
    (
        Method::PATCH,
        "/open-apis/cardkit/v1/cards/:card_id/elements/:element_id",
        Tenant,
        Write,
    ),
    (
        Method::DELETE,
        "/open-apis/cardkit/v1/cards/:card_id/elements/:element_id",
        Tenant,
        Write,
    ),
    (
        Method::PUT,
        "/open-apis/cardkit/v1/cards/:card_id/elements/:element_id/content",
        Tenant,
        Write,
    ),
];

const SUPPORT: &[(Method, &str, Identity, Operation)] = &[
    (
        Method::GET,
        "/open-apis/docx/v1/documents/:document_id/raw_content",
        Either,
        Read,
    ),
    (
        Method::GET,
        "/open-apis/application/v6/scopes",
        Tenant,
        Read,
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn message_keys_are_limited_in_characters() {
        assert!(validate_message_key(Some(&"界".repeat(50))).is_ok());
        assert!(validate_message_key(Some(&"界".repeat(51))).is_err());
    }

    #[test]
    fn every_route_matches_its_method_and_only_its_path() {
        for (verb, template, identity, operation) in IM.iter().chain(CARDKIT).chain(SUPPORT) {
            let route = Route::find(template, verb).unwrap();
            assert_eq!(route.template, *template);
            assert_eq!(route.operation, *operation);
            assert_eq!(route.identity, *identity);
            assert!(Route::find(template, &Method::OPTIONS).is_none());
        }
        assert!(Route::find("/open-apis/im/v1/messages/id/reply/extra", &Method::POST).is_none());
        assert!(Route::find("/open-apis/cardkit/v1/cards/id/revisions", &Method::POST).is_none());
        assert!(Route::find("/open-apis/application/v6/scopes/apply", &Method::POST).is_none());
    }
}
