mod common;

use std::sync::{Arc, Mutex};

use larksuite_oapi_sdk_rs::LarkClient;
use larksuite_oapi_sdk_rs::cache::{Cache, LocalCache};
use larksuite_oapi_sdk_rs::error::LarkError;
use larksuite_oapi_sdk_rs::registration::{QRCodeInfo, RegisterAppResult};
use larksuite_oapi_sdk_rs::service::application::{v6, v7};
use larksuite_oapi_sdk_rs::service::auth::{
    CreateAppAccessTokenQuery, CreateAppAccessTokenReqBody,
};
use larksuite_oapi_sdk_rs::service::authen::{
    AccessTokenRespData, CreateAccessTokenReqBody, CreateRefreshAccessTokenReqBody,
    DeviceAuthorization, TokenInfo,
};
use larksuite_oapi_sdk_rs::service::ext::AuthenAccessTokenRespBody;
use larksuite_oapi_sdk_rs::service::{admin, calendar, directory, drive, vc};
use larksuite_oapi_sdk_rs::token::{
    AppTicketManager, AppTokenResponse, ClientAssertionProvider, IssuedToken,
    MarketplaceAppTokenReq, ResendAppTicketResponse, TargetInfo, TenantTokenResponse, Token,
    TokenManager,
};

use common::{http_response, mock_server, mock_server_with_requests};

#[test]
fn token_debug_omits_credentials_at_each_exchange_boundary() {
    let app = MarketplaceAppTokenReq {
        app_id: "app".into(),
        app_secret: "private-secret".into(),
        app_ticket: "private-ticket".into(),
    };
    let body = CreateAppAccessTokenReqBody {
        app_secret: Some(app.app_secret.clone()),
        app_ticket: Some(app.app_ticket.clone()),
        ..Default::default()
    };
    let code = CreateAccessTokenReqBody {
        code: Some("private-code".into()),
        ..Default::default()
    };
    let refresh = CreateRefreshAccessTokenReqBody {
        refresh_token: Some("private-refresh".into()),
        ..Default::default()
    };
    let assertion = Token {
        value: "private-assertion".into(),
        target_info: Some(TargetInfo {
            target_service: "https://private-gateway.invalid".into(),
            target_prefix: "private-prefix".into(),
        }),
    };
    let tokens = r#"{"code":0,"msg":"private-echo","access_token":"private-access","refresh_token":"private-refresh","app_access_token":"private-app","tenant_access_token":"private-tenant"}"#;
    let response: AppTokenResponse = serde_json::from_str(tokens).unwrap();
    let tenant: TenantTokenResponse = serde_json::from_str(tokens).unwrap();
    let oauth: AccessTokenRespData = serde_json::from_str(tokens).unwrap();
    let oidc: TokenInfo = serde_json::from_str(tokens).unwrap();
    let ext: AuthenAccessTokenRespBody = serde_json::from_str(tokens).unwrap();
    let device = DeviceAuthorization {
        device_code: "private-device".into(),
        user_code: "private-user".into(),
        verification_uri: "https://example.invalid".into(),
        verification_uri_complete: "https://example.invalid/?code=private-code".into(),
        expires_in: 300,
        interval: 5,
    };
    let qr = QRCodeInfo {
        url: device.verification_uri_complete.clone(),
        expire_in: 300,
    };
    let registration = RegisterAppResult {
        client_id: "app".into(),
        client_secret: "private-secret".into(),
        user_info: None,
    };
    let values: &[&dyn std::fmt::Debug] = &[
        &app,
        &CreateAppAccessTokenQuery::new(&body),
        &code,
        &refresh,
        &assertion,
        &assertion.target_info,
        &IssuedToken::bearer("private-access"),
        &response,
        &tenant,
        &oauth,
        &oidc,
        &ext,
        &device,
        &qr,
        &registration,
    ];
    for value in values {
        assert!(!format!("{value:?} {value:#?}").contains("private"));
    }
    assert_eq!(
        serde_json::to_value(body).unwrap()["app_secret"],
        "private-secret"
    );
    assert_eq!(
        serde_json::to_value(oauth).unwrap()["refresh_token"],
        "private-refresh"
    );
    assert_eq!(tenant.tenant_access_token, "private-tenant");
}

#[test]
fn token_debug_preserves_only_the_numeric_platform_code() {
    let rejected = r#"{"code":21001,"msg":"private-reason"}"#;
    let app: AppTokenResponse = serde_json::from_str(rejected).unwrap();
    let tenant: TenantTokenResponse = serde_json::from_str(rejected).unwrap();
    let ticket: ResendAppTicketResponse = serde_json::from_str(rejected).unwrap();
    let values: &[&dyn std::fmt::Debug] = &[&app, &tenant, &ticket];
    for value in values {
        for output in [format!("{value:?}"), format!("{value:#?}")] {
            assert!(output.contains("21001") && !output.contains("private"));
        }
    }
}

#[test]
fn webhook_and_application_credentials_stay_private_in_nested_models() {
    let webhook = serde_json::json!({"verification_token":"private-verification","encryption_key":"private-key"});
    let data: v6::GetApplicationRespData = serde_json::from_value(serde_json::json!({
        "app":{"secret":"private-secret","encryption":webhook}
    }))
    .unwrap();
    let app = data.app.as_ref().unwrap();
    let patch = v6::PatchApplicationQuery::new("cli_demo", app);
    let v7: v7::EventAndCallbackEncryptStrategy = serde_json::from_value(webhook).unwrap();
    let values: &[&dyn std::fmt::Debug] = &[&data, app, &patch, &app.encryption, &v7];
    for value in values {
        assert!(!format!("{value:?} {value:#?}").contains("private"));
    }
    assert_eq!(
        serde_json::to_value(patch.body).unwrap()["secret"],
        "private-secret"
    );
    assert_eq!(
        v7.verification_token.as_deref(),
        Some("private-verification")
    );
}

#[test]
fn password_models_hide_values_without_affecting_the_wire_format() {
    let fields = r#"{"password":"private-password","enterprise_email_password":"private-email"}"#;
    let admin = admin::ResetPasswordReqBody {
        password: Some(serde_json::json!({"value":"private-password"}).into()),
        ..Default::default()
    };
    let account: directory::CreateEmployeeOptions = serde_json::from_str(fields).unwrap();
    let meeting: calendar::MeetingSettings = serde_json::from_str(fields).unwrap();
    let caldav: calendar::CaldavConfData = serde_json::from_str(fields).unwrap();
    let created: drive::CreatePermissionPublicPasswordRespData =
        serde_json::from_str(fields).unwrap();
    let updated: drive::UpdatePermissionPublicPasswordRespData =
        serde_json::from_str(fields).unwrap();
    let call: vc::ResponseMeeting = serde_json::from_str(fields).unwrap();
    let reservation: vc::Reserve = serde_json::from_str(fields).unwrap();
    let settings: vc::ReserveMeetingSetting = serde_json::from_str(fields).unwrap();
    let values: &[&dyn std::fmt::Debug] = &[
        &admin,
        &account,
        &meeting,
        &caldav,
        &created,
        &updated,
        &call,
        &reservation,
        &settings,
    ];
    for value in values {
        assert!(!format!("{value:?} {value:#?}").contains("private"));
    }
    assert_eq!(
        serde_json::to_value(admin).unwrap()["password"]["value"],
        "private-password"
    );
    assert_eq!(
        account.enterprise_email_password.as_deref(),
        Some("private-email")
    );
    assert_eq!(updated.password.as_deref(), Some("private-password"));
}

#[derive(Debug)]
struct TestAssertion;

impl ClientAssertionProvider for TestAssertion {
    fn retrieve_token(
        &self,
        _aud: &str,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Token, LarkError>> + Send + '_>>
    {
        Box::pin(async {
            Ok(Token {
                value: "signed-assertion".into(),
                target_info: None,
            })
        })
    }
}

#[derive(Debug, Default)]
struct RecordingAssertion {
    audiences: Mutex<Vec<String>>,
    target_info: Option<TargetInfo>,
}

impl ClientAssertionProvider for RecordingAssertion {
    fn retrieve_token(
        &self,
        aud: &str,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Token, LarkError>> + Send + '_>>
    {
        self.audiences.lock().unwrap().push(aud.into());
        let target_info = self.target_info.clone();
        Box::pin(async move {
            Ok(Token {
                value: "signed-assertion".into(),
                target_info,
            })
        })
    }
}

#[tokio::test]
async fn client_assertion_uses_oauth_host_when_audience_is_unset_or_empty() {
    let (addr, _handle, requests) = mock_server_with_requests(vec![http_response(
        200,
        r#"{"code":0,"access_token":"tenant-token","expires_in":7200}"#,
    )])
    .await;
    let provider = Arc::new(RecordingAssertion::default());
    let builder = || {
        LarkClient::builder("app_id", "secret")
            .oauth_base_url(format!("http://{addr}"))
            .client_assertion_provider(provider.clone())
            .disable_token_cache()
    };
    let tm = TokenManager::new(Arc::new(LocalCache::new()));
    for builder in [
        builder(),
        builder().oauth_audience("override").oauth_audience(""),
    ] {
        let client = builder.build().unwrap();
        tm.get_client_assertion_tenant_token(client.config(), None)
            .await
            .unwrap();
    }

    let host = addr.ip().to_string();
    assert_eq!(*provider.audiences.lock().unwrap(), [host.clone(), host]);
    assert_eq!(requests.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn client_assertion_rejects_policy_denial_even_with_token() {
    let (addr, _handle, requests) = mock_server_with_requests(vec![
        http_response(200, r#"{"code":21001,"msg":"issuance denied","access_token":"denied","expires_in":7200,"data":{"challenge_url":"https://open.feishu.cn/challenge","cli_hint":"review policy"}}"#),
        http_response(200, r#"{"code":0,"access_token":"allowed","expires_in":7200,"status_message":"scopes trimmed"}"#),
        http_response(200, r#"{"code":0,"access_token":"other","expires_in":7200}"#),
    ]).await;
    let client = LarkClient::builder("app_id", "secret")
        .oauth_base_url(format!("http://{addr}"))
        .client_assertion_provider(Arc::new(TestAssertion))
        .build()
        .unwrap();
    let tm = TokenManager::new(Arc::new(LocalCache::new()));

    let err = tm
        .get_tenant_access_token(client.config(), None, None)
        .await
        .unwrap_err();
    assert_eq!(err.api_code(), Some(21001));
    assert_eq!(err.status(), Some(200));
    assert_eq!(
        err.oauth_rejection(),
        Some(larksuite_oapi_sdk_rs::OAuthRejection::Unspecified)
    );
    for private in [
        "issuance denied",
        "https://open.feishu.cn/challenge",
        "review policy",
    ] {
        assert!(!format!("{err:?} {err}").contains(private));
    }
    let result = tm
        .get_client_assertion_tenant_token(client.config(), None)
        .await
        .unwrap();
    assert_eq!(result.access_token, "allowed");
    assert_eq!(result.status_message.as_deref(), Some("scopes trimmed"));
    for output in [format!("{result:?}"), format!("{result:#?}")] {
        assert!(!output.contains("allowed") && !output.contains("scopes trimmed"));
    }
    let cached = tm
        .get_client_assertion_tenant_token(client.config(), None)
        .await
        .unwrap();
    assert_eq!(cached.access_token, "allowed");
    assert_eq!(cached.status_message, None);
    assert_eq!(
        tm.get_tenant_access_token(client.config(), None, None)
            .await
            .unwrap(),
        "allowed"
    );
    let without_advisory = tm
        .get_client_assertion_tenant_token(client.config(), Some("other-tenant"))
        .await
        .unwrap();
    assert_eq!(without_advisory.access_token, "other");
    assert_eq!(without_advisory.status_message, None);
    assert_eq!(requests.lock().unwrap().len(), 3);
}

#[tokio::test]
async fn client_assertion_preserves_non_200_policy_denial() {
    let (addr, _handle, requests) = mock_server_with_requests(vec![http_response(
        403,
        r#"{"code":21000,"msg":"challenge required","data":{"challenge_url":"https://open.feishu.cn/challenge"}}"#,
    )])
    .await;
    let client = LarkClient::builder("app_id", "secret")
        .oauth_base_url(format!("http://{addr}"))
        .client_assertion_provider(Arc::new(TestAssertion))
        .build()
        .unwrap();
    let tm = TokenManager::new(Arc::new(LocalCache::new()));
    let err = tm
        .get_client_assertion_tenant_token(client.config(), None)
        .await
        .unwrap_err();
    assert!(matches!(
        err,
        LarkError::OAuthTokenRejected {
            code: Some(21000),
            status: Some(403),
            ..
        }
    ));
    assert_eq!(requests.lock().unwrap().len(), 1);
}

fn marketplace_assertion_client(
    addr: std::net::SocketAddr,
    enable_token_cache: bool,
) -> LarkClient {
    let mut builder = LarkClient::builder("app_id", "")
        .base_url(format!("http://{addr}"))
        .oauth_base_url(format!("http://{addr}"))
        .marketplace()
        .client_assertion_provider(Arc::new(TestAssertion));
    if !enable_token_cache {
        builder = builder.disable_token_cache();
    }
    builder.build().unwrap()
}

#[tokio::test]
async fn marketplace_client_assertion_sends_explicit_audience_to_proxy() {
    let response = http_response(
        200,
        r#"{"code":0,"access_token":"isv-token","token_type":"Bearer","expires_in":7200}"#,
    );
    let (addr, _handle, requests) = mock_server_with_requests(vec![response]).await;
    let audience = "urn:lark:tenant-token";
    let provider = Arc::new(RecordingAssertion {
        target_info: Some(TargetInfo {
            target_service: format!("http://{addr}"),
            target_prefix: "/gateway".into(),
        }),
        ..Default::default()
    });
    let client = LarkClient::builder("app_id", "")
        .marketplace()
        .oauth_base_url("https://oauth.example")
        .oauth_audience(audience)
        .client_assertion_provider(provider.clone())
        .build()
        .unwrap();
    let tm = TokenManager::new(Arc::new(LocalCache::new()));

    assert_eq!(
        tm.get_tenant_access_token(client.config(), Some("tenant-a"), None)
            .await
            .unwrap(),
        "isv-token"
    );
    assert_eq!(
        tm.get_tenant_access_token(client.config(), Some("tenant-a"), None)
            .await
            .unwrap(),
        "isv-token"
    );

    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    assert!(requests[0].starts_with("POST /gateway/oauth/v3/token "));
    assert!(requests[0].lines().any(|line| {
        line.split_once(':').is_some_and(|(name, value)| {
            name.eq_ignore_ascii_case("X-Target-Service") && value.trim() == audience
        })
    }));
    assert!(requests[0].contains(r#""grant_type":"client_credentials""#));
    assert!(requests[0].contains(r#""tenant_key":"tenant-a""#));
    assert!(requests[0].contains(r#""client_id":"app_id""#));
    assert!(!requests[0].contains("app_secret"));
    assert_eq!(*provider.audiences.lock().unwrap(), [audience]);
}

#[tokio::test]
async fn client_assertion_rejects_invalid_proxy_audience_before_sending() {
    let (addr, _handle, requests) = mock_server_with_requests(vec![http_response(
        200,
        r#"{"code":0,"access_token":"tenant-token","expires_in":7200}"#,
    )])
    .await;
    let client = LarkClient::builder("app_id", "secret")
        .oauth_base_url(format!("http://{addr}"))
        .oauth_audience("invalid\naudience")
        .client_assertion_provider(Arc::new(RecordingAssertion {
            target_info: Some(TargetInfo {
                target_service: format!("http://{addr}"),
                target_prefix: String::new(),
            }),
            ..Default::default()
        }))
        .build()
        .unwrap();
    let tm = TokenManager::new(Arc::new(LocalCache::new()));

    let err = tm
        .get_client_assertion_tenant_token(client.config(), None)
        .await
        .unwrap_err();
    assert!(
        matches!(err, LarkError::IllegalParam(parameter) if parameter.field == "target_service")
    );
    assert!(requests.lock().unwrap().is_empty());
}

#[tokio::test]
async fn marketplace_client_assertion_requires_tenant_key() {
    let (addr, _handle, requests) = mock_server_with_requests(vec![http_response(
        200,
        r#"{"code":0,"access_token":"isv-token","token_type":"Bearer","expires_in":7200}"#,
    )])
    .await;
    let client = marketplace_assertion_client(addr, true);
    let tm = TokenManager::new(Arc::new(LocalCache::new()));

    let err = tm
        .get_tenant_access_token(client.config(), None, None)
        .await
        .unwrap_err();
    assert!(matches!(err, LarkError::IllegalParam(message) if message.field == "tenant_key"));
    assert!(requests.lock().unwrap().is_empty());
}

#[tokio::test]
async fn marketplace_client_assertion_cache_isolated_by_tenant() {
    let response = http_response(
        200,
        r#"{"code":0,"access_token":"isv-token","token_type":"Bearer","expires_in":7200}"#,
    );
    let (addr, _handle, requests) =
        mock_server_with_requests(vec![response.clone(), response]).await;
    let client = marketplace_assertion_client(addr, true);
    let tm = TokenManager::new(Arc::new(LocalCache::new()));

    tm.get_tenant_access_token(client.config(), Some("tenant-a"), None)
        .await
        .unwrap();
    tm.get_tenant_access_token(client.config(), Some("tenant-b"), None)
        .await
        .unwrap();
    tm.get_tenant_access_token(client.config(), Some("tenant-a"), None)
        .await
        .unwrap();

    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    assert!(requests.iter().any(|request| request.contains("tenant-a")));
    assert!(requests.iter().any(|request| request.contains("tenant-b")));
}

#[tokio::test]
async fn marketplace_client_assertion_cache_isolates_explicit_audiences_from_each_other_and_default()
 {
    let (addr, _handle, requests) = mock_server_with_requests(vec![
        http_response(
            200,
            r#"{"code":0,"access_token":"token-a","token_type":"Bearer","expires_in":7200}"#,
        ),
        http_response(
            200,
            r#"{"code":0,"access_token":"token-b","token_type":"Bearer","expires_in":7200}"#,
        ),
    ])
    .await;
    let oauth_base_url = format!("http://{addr}");
    let cache = Arc::new(LocalCache::new());
    cache
        .set(
            &format!("tenant_access_token:client_assertion:app_id:tenant-a:client_credentials:{oauth_base_url}"),
            "legacy-token",
            std::time::Duration::from_secs(600),
        )
        .await
        .unwrap();
    let tm = TokenManager::new(cache);
    let builder = || {
        LarkClient::builder("app_id", "")
            .marketplace()
            .oauth_base_url(&oauth_base_url)
            .client_assertion_provider(Arc::new(TestAssertion))
    };
    let first = builder()
        .oauth_audience(addr.ip().to_string())
        .build()
        .unwrap();
    let second = builder().oauth_audience("audience-b").build().unwrap();
    let default = builder().build().unwrap();

    for (client, expected) in [
        (&first, "token-a"),
        (&second, "token-b"),
        (&default, "legacy-token"),
        (&first, "token-a"),
        (&second, "token-b"),
    ] {
        assert_eq!(
            tm.get_tenant_access_token(client.config(), Some("tenant-a"), None)
                .await
                .unwrap(),
            expected
        );
    }
    assert_eq!(requests.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn marketplace_client_assertion_preserves_http_oauth_error_details() {
    let (addr, _handle, _requests) = mock_server_with_requests(vec![http_response(
        400,
        r#"{"code":0,"error":"invalid_client","error_description":"assertion rejected"}"#,
    )])
    .await;
    let client = marketplace_assertion_client(addr, true);
    let tm = TokenManager::new(Arc::new(LocalCache::new()));

    let err = tm
        .get_tenant_access_token(client.config(), Some("tenant-a"), None)
        .await
        .unwrap_err();
    assert_eq!(err.api_code(), None);
    assert_eq!(err.status(), Some(400));
    assert_eq!(
        err.oauth_rejection(),
        Some(larksuite_oapi_sdk_rs::OAuthRejection::InvalidClient)
    );
    assert!(!format!("{err:?} {err}").contains("assertion rejected"));
}

#[tokio::test]
async fn marketplace_client_assertion_rejects_invalid_response_metadata() {
    let (addr, _handle, _requests) = mock_server_with_requests(vec![http_response(
        200,
        r#"{"code":0,"access_token":"isv-token","token_type":"Other","expires_in":7200}"#,
    )])
    .await;
    let client = marketplace_assertion_client(addr, true);
    let tm = TokenManager::new(Arc::new(LocalCache::new()));

    let err = tm
        .get_tenant_access_token(client.config(), Some("tenant-a"), None)
        .await
        .unwrap_err();
    assert!(matches!(
        err,
        LarkError::InvalidResponseField {
            field: "token_type",
            ..
        }
    ));
}

fn marketplace_client(addr: std::net::SocketAddr) -> LarkClient {
    LarkClient::builder("app_id", "secret")
        .base_url(format!("http://{addr}"))
        .marketplace()
        .disable_token_cache()
        .build()
        .unwrap()
}

fn self_built_client(addr: std::net::SocketAddr) -> LarkClient {
    LarkClient::builder("app_id", "secret")
        .base_url(format!("http://{addr}"))
        .disable_token_cache()
        .build()
        .unwrap()
}

#[tokio::test]
async fn token_marketplace_requires_app_ticket() {
    let client = LarkClient::builder("app_id", "secret")
        .marketplace()
        .disable_token_cache()
        .build()
        .unwrap();

    let cache: Arc<dyn Cache> = Arc::new(LocalCache::new());
    let tm = TokenManager::new(cache);

    let err = tm
        .get_app_access_token(client.config(), None)
        .await
        .unwrap_err();
    assert!(
        matches!(
            err,
            LarkError::Token(larksuite_oapi_sdk_rs::TokenError::MissingAppTicket)
        ),
        "expected Token error, got {err:?}"
    );
}

#[tokio::test]
async fn token_marketplace_tenant_requires_app_ticket() {
    let client = LarkClient::builder("app_id", "secret")
        .marketplace()
        .disable_token_cache()
        .build()
        .unwrap();

    let cache: Arc<dyn Cache> = Arc::new(LocalCache::new());
    let tm = TokenManager::new(cache);

    let err = tm
        .get_tenant_access_token(client.config(), None, None)
        .await
        .unwrap_err();
    assert!(
        matches!(
            err,
            LarkError::Token(larksuite_oapi_sdk_rs::TokenError::MissingAppTicket)
        ),
        "expected Token error, got {err:?}"
    );
}

#[tokio::test]
async fn token_cache_hit_returns_cached_value() {
    let (addr, _handle, requests) = mock_server_with_requests(vec![http_response(
        200,
        r#"{"app_access_token":"cached_token_abc","expire":7200}"#,
    )])
    .await;
    let client = LarkClient::builder("app_id", "secret")
        .base_url(format!("http://{addr}"))
        .build()
        .unwrap();
    let cache: Arc<dyn Cache> = Arc::new(LocalCache::new());
    let tm = TokenManager::new(Arc::clone(&cache));
    let first = tm
        .get_app_access_token(client.config(), None)
        .await
        .unwrap();
    let second = tm
        .get_app_access_token(client.config(), None)
        .await
        .unwrap();

    assert_eq!(first, "cached_token_abc");
    assert_eq!(second, "cached_token_abc");
    assert_eq!(requests.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn token_tenant_cache_hit_returns_cached_value() {
    let (addr, _handle, requests) = mock_server_with_requests(vec![http_response(
        200,
        r#"{"tenant_access_token":"cached_tenant_token","expire":7200}"#,
    )])
    .await;
    let client = LarkClient::builder("app_id", "secret")
        .base_url(format!("http://{addr}"))
        .build()
        .unwrap();
    let cache: Arc<dyn Cache> = Arc::new(LocalCache::new());
    let tm = TokenManager::new(Arc::clone(&cache));
    let first = tm
        .get_tenant_access_token(client.config(), Some("tenant_1"), None)
        .await
        .unwrap();
    let second = tm
        .get_tenant_access_token(client.config(), Some("tenant_1"), None)
        .await
        .unwrap();

    assert_eq!(first, "cached_tenant_token");
    assert_eq!(second, "cached_tenant_token");
    assert_eq!(requests.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn token_cache_does_not_cross_app_secret_rotation() {
    let (addr, _handle, requests) = mock_server_with_requests(vec![
        http_response(
            200,
            r#"{"app_access_token":"token-for-secret-a","expire":7200}"#,
        ),
        http_response(200, r#"{"code":19002,"msg":"invalid app secret"}"#),
    ])
    .await;
    let current = LarkClient::builder("app_id", "secret-a")
        .base_url(format!("http://{addr}"))
        .build()
        .unwrap();
    let rotated = LarkClient::builder("app_id", "secret-b")
        .base_url(format!("http://{addr}"))
        .build()
        .unwrap();
    let tm = TokenManager::new(Arc::new(LocalCache::new()));

    assert_eq!(
        tm.get_app_access_token(current.config(), None)
            .await
            .unwrap(),
        "token-for-secret-a"
    );
    assert!(
        tm.get_app_access_token(rotated.config(), None)
            .await
            .is_err()
    );
    assert_eq!(requests.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn tenant_token_cache_does_not_cross_app_secret_rotation() {
    let (addr, _handle, requests) = mock_server_with_requests(vec![
        http_response(
            200,
            r#"{"tenant_access_token":"token-for-secret-a","expire":7200}"#,
        ),
        http_response(200, r#"{"code":19002,"msg":"invalid app secret"}"#),
    ])
    .await;
    let current = LarkClient::builder("app_id", "secret-a")
        .base_url(format!("http://{addr}"))
        .build()
        .unwrap();
    let rotated = LarkClient::builder("app_id", "secret-b")
        .base_url(format!("http://{addr}"))
        .build()
        .unwrap();
    let tm = TokenManager::new(Arc::new(LocalCache::new()));

    assert_eq!(
        tm.get_tenant_access_token(current.config(), Some("tenant_1"), None)
            .await
            .unwrap(),
        "token-for-secret-a"
    );
    assert!(
        tm.get_tenant_access_token(rotated.config(), Some("tenant_1"), None)
            .await
            .is_err()
    );
    assert_eq!(requests.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn token_marketplace_app_token_fetch() {
    let body = r#"{"app_access_token":"mkt_app_token_123","expire":7200}"#;
    let (addr, _h) = mock_server(vec![http_response(200, body)]).await;

    let client = marketplace_client(addr);
    let cache = Arc::new(LocalCache::new());
    let tm = TokenManager::new(cache);

    let token = tm
        .get_app_access_token(client.config(), Some("ticket_abc"))
        .await
        .unwrap();
    assert_eq!(token, "mkt_app_token_123");
}

#[tokio::test]
async fn token_marketplace_tenant_token_fetch() {
    let app_body = r#"{"app_access_token":"mkt_app_token","expire":7200}"#;
    let tenant_body = r#"{"tenant_access_token":"mkt_tenant_token","expire":7200}"#;
    let (addr, _h) = mock_server(vec![
        http_response(200, app_body),
        http_response(200, tenant_body),
    ])
    .await;

    let client = marketplace_client(addr);
    let cache = Arc::new(LocalCache::new());
    let tm = TokenManager::new(cache);

    let token = tm
        .get_tenant_access_token(client.config(), Some("t1"), Some("ticket_xyz"))
        .await
        .unwrap();
    assert_eq!(token, "mkt_tenant_token");
}

#[tokio::test]
async fn token_request_non_200_returns_error() {
    let (addr, _h) = mock_server(vec![http_response(500, r#"{"error":"internal"}"#)]).await;

    let client = self_built_client(addr);
    let cache = Arc::new(LocalCache::new());
    let tm = TokenManager::new(cache);

    let err = tm
        .get_app_access_token(client.config(), None)
        .await
        .unwrap_err();
    assert_eq!(err.status(), Some(500));
    assert_eq!(err.api_code(), None);
}

#[tokio::test]
async fn app_ticket_manager_set_and_get() {
    use larksuite_oapi_sdk_rs::cache::Cache;

    let cache: Arc<dyn Cache> = Arc::new(LocalCache::new());
    let atm = AppTicketManager::new(Arc::clone(&cache));

    atm.set(
        "test_app",
        "ticket_value",
        std::time::Duration::from_secs(600),
    )
    .await
    .unwrap();

    let key = "app_ticket-test_app";
    let stored = cache.get(key).await.unwrap();
    assert_eq!(stored.as_deref(), Some("ticket_value"));
}

#[tokio::test]
async fn app_ticket_manager_get_triggers_apply_when_missing() {
    use larksuite_oapi_sdk_rs::cache::Cache;

    let body = r#"{"code":0,"msg":"ok"}"#;
    let (addr, _h) = mock_server(vec![http_response(200, body)]).await;

    let client = LarkClient::builder("app_id", "secret")
        .base_url(format!("http://{addr}"))
        .build()
        .unwrap();

    let cache: Arc<dyn Cache> = Arc::new(LocalCache::new());
    let atm = AppTicketManager::new(Arc::clone(&cache));

    let result = atm.get(client.config()).await.unwrap();
    assert!(result.is_none());
}

#[tokio::test]
async fn client_assertion_cache_restores_store_only_dpop_binding() {
    use larksuite_oapi_sdk_rs::{DPoPMode, MemoryDPoPKeyStore};
    for mode in [DPoPMode::Preferred, DPoPMode::Required] {
        let store = Arc::new(MemoryDPoPKeyStore::new());
        let key = store.load_or_generate("default").unwrap();
        let (addr, _handle, requests) = mock_server_with_requests(vec![http_response(
            200,
            r#"{"code":0,"access_token":"unexpected-reissue","token_type":"DPoP","expires_in":7200}"#,
        )]).await;
        let client = LarkClient::builder("app_id", "secret")
            .oauth_base_url(format!("http://{addr}"))
            .client_assertion_provider(Arc::new(TestAssertion))
            .dpop_mode(mode)
            .dpop_key_store(store)
            .build()
            .unwrap();
        let cache = Arc::new(LocalCache::new());
        let cached = serde_json::json!({
            "access_token": "cached-dpop", "token_type": "DPoP",
            "dpop_jkt": key.thumbprint(),
        })
        .to_string();
        cache
            .set(
                "tenant_access_token:client_assertion:app_id--127.0.0.1",
                &cached,
                std::time::Duration::from_secs(600),
            )
            .await
            .unwrap();
        let tm = TokenManager::new(cache);
        for _ in 0..2 {
            let token = tm
                .get_client_assertion_tenant_token(client.config(), None)
                .await
                .unwrap();
            assert_eq!(token.access_token, "cached-dpop", "{mode:?}");
            let binding = token.dpop_binding.unwrap();
            assert_eq!(binding.access_token(), "cached-dpop");
            assert_eq!(binding.key_thumbprint(), key.thumbprint());
        }
        assert!(requests.lock().unwrap().is_empty(), "{mode:?}");
    }
}

#[tokio::test]
async fn client_assertion_cache_reissues_unusable_records() {
    use larksuite_oapi_sdk_rs::{DPoPKey, DPoPMode, MemoryDPoPKeyStore};
    for mode in [DPoPMode::Preferred, DPoPMode::Required, DPoPMode::Disabled] {
        let old_key = DPoPKey::generate();
        let mismatched = serde_json::json!({
            "access_token": "old-dpop", "token_type": "DPoP",
            "dpop_jkt": old_key.thumbprint(),
        })
        .to_string();
        let mut records = vec![mismatched, " {invalid-json".into()];
        if mode == DPoPMode::Required {
            records.push("legacy-bearer".into());
            records.push(r#"{"access_token":"cached-bearer","token_type":"Bearer"}"#.into());
        }
        for record in records {
            let response_type = if mode == DPoPMode::Disabled {
                "Bearer"
            } else {
                "DPoP"
            };
            let response = serde_json::json!({"code":0, "access_token":"fresh-token",
                "token_type":response_type, "expires_in":7200})
            .to_string();
            let (addr, _handle, requests) =
                mock_server_with_requests(vec![http_response(200, &response)]).await;
            let client = LarkClient::builder("app_id", "secret")
                .oauth_base_url(format!("http://{addr}"))
                .client_assertion_provider(Arc::new(TestAssertion))
                .dpop_mode(mode)
                .dpop_key_store(Arc::new(MemoryDPoPKeyStore::new()))
                .build()
                .unwrap();
            let cache = Arc::new(LocalCache::new());
            cache
                .set(
                    "tenant_access_token:client_assertion:app_id--127.0.0.1",
                    &record,
                    std::time::Duration::from_secs(600),
                )
                .await
                .unwrap();
            let tm = TokenManager::new(cache);
            for _ in 0..2 {
                let token = tm
                    .get_client_assertion_tenant_token(client.config(), None)
                    .await
                    .unwrap();
                assert_eq!(token.access_token, "fresh-token", "{mode:?}: {record}");
                assert_eq!(token.dpop_binding.is_some(), mode != DPoPMode::Disabled);
            }
            assert_eq!(requests.lock().unwrap().len(), 1);
        }
    }
}

#[tokio::test]
async fn client_assertion_cache_preserves_legacy_bearer_tokens() {
    use larksuite_oapi_sdk_rs::DPoPMode;
    for mode in [DPoPMode::Preferred, DPoPMode::Disabled] {
        for record in [
            "legacy-bearer",
            r#"{"access_token":"legacy-bearer","token_type":"Bearer"}"#,
        ] {
            let client = LarkClient::builder("app_id", "secret")
                .oauth_base_url("http://127.0.0.1:1")
                .dpop_mode(mode)
                .build()
                .unwrap();
            let cache = Arc::new(LocalCache::new());
            cache
                .set(
                    "tenant_access_token:client_assertion:app_id--127.0.0.1",
                    record,
                    std::time::Duration::from_secs(600),
                )
                .await
                .unwrap();
            let tm = TokenManager::new(cache);
            let token = tm
                .get_client_assertion_tenant_token(client.config(), None)
                .await
                .unwrap();
            assert_eq!(token.access_token, "legacy-bearer");
            assert_eq!(token.token_type, "Bearer");
            assert!(token.dpop_binding.is_none());
        }
    }
}

#[tokio::test]
async fn rotating_the_key_during_issuance_never_relabels_or_caches_the_old_token() {
    use larksuite_oapi_sdk_rs::{DPoPMode, MemoryDPoPKeyStore};
    use tokio::io::{AsyncWriteExt, BufReader};

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let store = Arc::new(MemoryDPoPKeyStore::new());
    let first = store.load_or_generate("default").unwrap();
    let client = LarkClient::builder("app", "secret")
        .oauth_base_url(format!("http://{addr}"))
        .dpop_mode(DPoPMode::Required)
        .dpop_key_store(store.clone())
        .client_assertion_provider(Arc::new(TestAssertion))
        .build()
        .unwrap();
    let server = tokio::spawn({
        let client = client.clone();
        let store = store.clone();
        async move {
            for token in ["old", "fresh"] {
                let (mut stream, _) = listener.accept().await.unwrap();
                let req = common::read_request(&mut BufReader::new(&mut stream))
                    .await
                    .unwrap();
                assert!(req.to_ascii_lowercase().contains("dpop: "));
                if token == "old" {
                    client.rotate_dpop_key().unwrap();
                    store.load_or_generate("default").unwrap();
                }
                let body = serde_json::json!({"code":0, "token_type":"DPoP", "expires_in":7200, "access_token":token});
                stream
                    .write_all(http_response(200, &body.to_string()).as_bytes())
                    .await
                    .unwrap();
                stream.shutdown().await.unwrap();
            }
        }
    });
    let manager = TokenManager::new(client.config().token_cache().clone());
    let issue = || manager.get_client_assertion_tenant_token(client.config(), None);
    assert!(matches!(
        issue().await,
        Err(LarkError::DPoPGrant {
            reason: larksuite_oapi_sdk_rs::DPoPError::KeyChanged,
            status: Some(200),
            ..
        })
    ));
    let replacement = store.load_or_generate("default").unwrap();
    assert_ne!(first.thumbprint(), replacement.thumbprint());
    for _ in 0..2 {
        let issued = issue().await.unwrap();
        assert_eq!(issued.access_token, "fresh");
        assert_eq!(
            issued.dpop_binding.unwrap().key_thumbprint(),
            replacement.thumbprint()
        );
    }
    server.await.unwrap();
}

#[tokio::test]
async fn client_assertion_binding_requires_a_proof_on_the_successful_attempt() {
    use larksuite_oapi_sdk_rs::{DPoPKey, DPoPMode};
    let bearer = http_response(
        200,
        r#"{"code":0,"token_type":"Bearer","access_token":"plain","expires_in":7200}"#,
    );
    let bound = http_response(
        200,
        r#"{"code":0,"token_type":"DPoP","access_token":"bound","expires_in":7200}"#,
    );
    for (mode, replies, expected) in [
        (DPoPMode::Required, vec![bound.clone()], Some("bound")),
        (DPoPMode::Required, vec![bearer.clone()], None),
        (
            DPoPMode::Preferred,
            vec![bearer.clone(), bearer.clone()],
            Some("plain"),
        ),
        (DPoPMode::Preferred, vec![bearer, bound], None),
    ] {
        let count = replies.len();
        let (addr, _server, requests) = mock_server_with_requests(replies).await;
        let key = DPoPKey::generate();
        let client = LarkClient::builder("app", "secret")
            .oauth_base_url(format!("http://{addr}"))
            .dpop_mode(mode)
            .dpop_key(key.clone())
            .client_assertion_provider(Arc::new(TestAssertion))
            .build()
            .unwrap();
        let result = TokenManager::new(client.config().token_cache().clone())
            .get_client_assertion_tenant_token(client.config(), None)
            .await;
        if let Some(expected) = expected {
            let issued = result.unwrap();
            assert_eq!(issued.access_token, expected);
            assert_eq!(
                issued.dpop_binding.map(|binding| binding.key_thumbprint()),
                (expected == "bound").then(|| key.thumbprint())
            );
        } else {
            assert!(matches!(
                result,
                Err(LarkError::DPoPGrant {
                    reason: larksuite_oapi_sdk_rs::DPoPError::ExpectedBoundToken
                        | larksuite_oapi_sdk_rs::DPoPError::MissingProofKey,
                    status: Some(200),
                    ..
                })
            ));
        }
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), count);
        for (index, request) in requests.iter().enumerate() {
            assert_eq!(request.to_ascii_lowercase().contains("dpop: "), index == 0);
        }
    }
}
