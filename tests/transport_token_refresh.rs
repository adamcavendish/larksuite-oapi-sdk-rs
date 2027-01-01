mod common;

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::{http_response, http_response_with_headers, mock_server_with_requests};
use larksuite_oapi_sdk_rs::cache::Cache;
use larksuite_oapi_sdk_rs::service::im::v1::{CreateMessageReqBody, Recipient};
use larksuite_oapi_sdk_rs::{AccessTokenType, ApiReq, LarkClient, LarkError, RequestOption};

fn tenant_token(token: &str) -> String {
    http_response(
        200,
        &serde_json::json!({
            "code":0,"tenant_access_token":token,"expire":7200
        })
        .to_string(),
    )
}

fn rejected_token(code: i64, id: &str) -> String {
    http_response_with_headers(
        401,
        &format!("Content-Type: application/json\r\nX-Tt-Logid: \r\nX-Request-Id: {id}\r\n"),
        &serde_json::json!({"code":code,"msg":"invalid access token"}).to_string(),
    )
}

fn resource(kind: AccessTokenType) -> ApiReq {
    let mut req = ApiReq::new(http::Method::GET, "/open-apis/resource");
    req.supported_access_token_types = vec![kind];
    req
}

#[tokio::test]
async fn rejected_managed_tokens_are_replaced_once_and_the_replacement_is_cached() {
    for (kind, code) in [
        (AccessTokenType::Tenant, 99991663),
        (AccessTokenType::App, 99991664),
    ] {
        let issue = |token: &str| match kind {
            AccessTokenType::Tenant => tenant_token(token),
            _ => http_response(
                200,
                &serde_json::json!({"code":0,"app_access_token":token,"expire":7200}).to_string(),
            ),
        };
        let ok = http_response(200, r#"{"code":0}"#);
        let (addr, _server, requests) = mock_server_with_requests(vec![
            issue("old"),
            rejected_token(code, "expired"),
            issue("new"),
            ok.clone(),
            ok,
        ])
        .await;
        let client = LarkClient::builder("app", "secret")
            .base_url(format!("http://{addr}"))
            .build()
            .unwrap();
        let req = resource(kind);
        for _ in 0..2 {
            client
                .raw_request(&req, &RequestOption::default())
                .await
                .unwrap();
        }
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 5);
        for index in [0, 2] {
            assert!(requests[index].starts_with("POST /open-apis/auth/v3/"));
        }
        for (index, token) in [(1, "old"), (3, "new"), (4, "new")] {
            assert!(requests[index].starts_with("GET /open-apis/resource "));
            assert!(requests[index].contains(&format!("authorization: Bearer {token}\r\n")));
        }
    }
}

fn assert_rejection(error: LarkError, code: i64, id: &str) {
    let LarkError::Api(error) = error else {
        panic!("expected token rejection, got {error:?}");
    };
    assert_eq!(error.code, code);
    assert_eq!(error.error.unwrap().log_id.as_deref(), Some(id));
}

#[tokio::test]
async fn explicit_and_anonymous_requests_return_the_first_rejection() {
    for kind in [
        AccessTokenType::None,
        AccessTokenType::App,
        AccessTokenType::Tenant,
        AccessTokenType::User,
    ] {
        let (addr, _server, requests) =
            mock_server_with_requests(vec![http_response_with_headers(
                200,
                "Content-Type: application/json\r\nX-Request-Id: first\r\n",
                r#"{"code":99991671,"msg":"invalid access token"}"#,
            )])
            .await;
        let client = LarkClient::builder("app", "secret")
            .base_url(format!("http://{addr}"))
            .build()
            .unwrap();
        let mut option = RequestOption::default();
        match kind {
            AccessTokenType::None => {}
            AccessTokenType::App => option.app_access_token = Some("manual".into()),
            AccessTokenType::Tenant => option.tenant_access_token = Some("manual".into()),
            AccessTokenType::User => option.user_access_token = Some("manual".into()),
        }
        let error = client
            .raw_request(&resource(kind), &option)
            .await
            .unwrap_err();
        assert_rejection(error, 99991671, "first");
        assert_eq!(requests.lock().unwrap().len(), 1);
    }
}

#[tokio::test]
async fn exhausted_budget_unchanged_token_and_second_rejection_stop_replay() {
    for (budget, extra, id) in [
        (1, vec![], "first"),
        (4, vec![tenant_token("old")], "first"),
        (
            4,
            vec![tenant_token("new"), rejected_token(99991663, "second")],
            "second",
        ),
    ] {
        let mut responses = vec![tenant_token("old"), rejected_token(99991663, "first")];
        responses.extend(extra);
        let count = responses.len();
        let (addr, _server, requests) = mock_server_with_requests(responses).await;
        let client = LarkClient::builder("app", "secret")
            .base_url(format!("http://{addr}"))
            .max_attempts(budget)
            .build()
            .unwrap();
        let error = client
            .raw_request(
                &resource(AccessTokenType::Tenant),
                &RequestOption::default(),
            )
            .await
            .unwrap_err();
        assert_rejection(error, 99991663, id);
        assert_eq!(requests.lock().unwrap().len(), count);
    }
}

#[tokio::test]
async fn empty_refresh_token_reports_the_original_rejection_without_replay() {
    let (addr, _server, requests) = mock_server_with_requests(vec![
        tenant_token("old"),
        rejected_token(99991663, "first"),
        tenant_token(""),
    ])
    .await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .build()
        .unwrap();
    let error = client
        .raw_request(
            &resource(AccessTokenType::Tenant),
            &RequestOption::default(),
        )
        .await
        .unwrap_err();
    assert_eq!(error.status(), Some(200));
    assert_eq!(
        error.submission_state(),
        larksuite_oapi_sdk_rs::SubmissionState::Rejected
    );
    let LarkError::Refresh { rejection, source } = error else {
        panic!("expected credential refresh failure");
    };
    assert_eq!(rejection.code, 99991663);
    assert_eq!(rejection.status, Some(401));
    assert_eq!(rejection.log_id(), Some("first"));
    assert!(matches!(
        *source,
        LarkError::InvalidResponseField {
            field: "tenant_access_token",
            ..
        }
    ));
    assert_eq!(requests.lock().unwrap().len(), 3);
}

#[tokio::test]
async fn im_create_can_refresh_a_managed_token_only_with_a_nonblank_uuid() {
    for uuid in [None, Some(" "), Some("same-message")] {
        let (addr, _server, requests) = mock_server_with_requests(vec![
            tenant_token("old"),
            rejected_token(99991663, "expired"),
            tenant_token("new"),
            http_response(200, r#"{"code":0,"data":{"message_id":"sent"}}"#),
        ])
        .await;
        let client = LarkClient::builder("app", "secret")
            .base_url(format!("http://{addr}"))
            .build()
            .unwrap();
        let body = CreateMessageReqBody {
            uuid: uuid.map(str::to_owned),
            ..CreateMessageReqBody::new(Recipient::Chat("oc_chat".parse().unwrap()))
        };
        let result = client
            .im()
            .message
            .create(&body, &RequestOption::default())
            .await;
        let requests = requests.lock().unwrap();
        if uuid == Some(" ") {
            assert!(matches!(
                result,
                Err(LarkError::IllegalParam(reason)) if reason.field == "uuid"
            ));
            assert!(requests.is_empty());
            continue;
        }
        assert!(requests[1].contains("authorization: Bearer old\r\n"));
        if uuid == Some("same-message") {
            assert_eq!(
                result
                    .unwrap()
                    .data
                    .unwrap()
                    .message_id
                    .valid()
                    .map(|id| id.as_str()),
                Some("sent")
            );
            assert_eq!(requests.len(), 4);
            assert!(requests[2].starts_with("POST /open-apis/auth/v3/"));
            assert!(requests[3].contains("authorization: Bearer new\r\n"));
            assert_eq!(
                requests[1].split_once("\r\n\r\n").unwrap().1,
                requests[3].split_once("\r\n\r\n").unwrap().1
            );
        } else {
            assert!(matches!(result, Err(LarkError::Api(error)) if error.code == 99991663));
            assert_eq!(requests.len(), 2);
        }
    }
}

#[tokio::test]
async fn single_attempt_write_does_not_refresh_a_managed_token() {
    let (addr, _server, requests) = mock_server_with_requests(vec![
        tenant_token("old"),
        http_response_with_headers(
            401,
            "Content-Type: application/json\r\nX-Tt-Logid: denied\r\n",
            r#"{"code":99991663,"msg":"invalid tenant token"}"#,
        ),
    ])
    .await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .build()
        .unwrap();
    let body =
        serde_json::json!({"action":"prolong","meeting_id":"1234567890123456789","duration":"1"});
    let error = client
        .vc()
        .bot
        .countdown_once(body, &RequestOption::default())
        .await
        .unwrap_err();
    assert_rejection(error, 99991663, "denied");
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    assert!(requests[1].contains("authorization: Bearer old\r\n"));
}

// Simulate a shared cache whose contents change while the resource request is in flight.
struct SharedCache {
    first_key: Mutex<Option<String>>,
    on_recheck: Result<&'static str, &'static str>,
}

impl Cache for SharedCache {
    fn get(
        &self,
        key: &str,
    ) -> Pin<Box<dyn Future<Output = Result<Option<String>, LarkError>> + Send + '_>> {
        let previous = self.first_key.lock().unwrap().replace(key.to_owned());
        let value = match previous {
            None => Ok("old"),
            Some(first) => {
                assert_eq!(key, first);
                self.on_recheck
            }
        };
        Box::pin(async move {
            value
                .map(|token| Some(token.into()))
                .map_err(|message| LarkError::from(std::io::Error::other(message)))
        })
    }

    fn set(
        &self,
        _key: &str,
        value: &str,
        _ttl: Duration,
    ) -> Pin<Box<dyn Future<Output = Result<(), LarkError>> + Send + '_>> {
        assert_eq!(self.on_recheck, Ok("old"), "must reuse an updated token");
        assert_eq!(value, "new", "must only cache a usable replacement");
        Box::pin(async { Err(larksuite_oapi_sdk_rs::TokenError::CacheWrite.into()) })
    }
}

#[tokio::test]
async fn refresh_rechecks_the_same_scope_and_survives_a_failed_cache_write() {
    for on_recheck in ["new", "old"] {
        let mut responses = vec![rejected_token(99991663, "first")];
        if on_recheck == "old" {
            responses.push(tenant_token("new"));
        }
        responses.extend([
            http_response(504, "timeout"),
            http_response(200, r#"{"code":0}"#),
        ]);
        let count = responses.len();
        let (addr, _server, requests) = mock_server_with_requests(responses).await;
        let cache = Arc::new(SharedCache {
            first_key: Mutex::new(None),
            on_recheck: Ok(on_recheck),
        });
        let client = LarkClient::builder("app", "secret")
            .base_url(format!("http://{addr}"))
            .token_cache(cache)
            .max_attempts(3)
            .build()
            .unwrap();
        let option = RequestOption {
            tenant_key: Some("tenant-a".into()),
            ..Default::default()
        };
        client
            .raw_request(&resource(AccessTokenType::Tenant), &option)
            .await
            .unwrap();
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), count);
        assert!(requests[0].contains("authorization: Bearer old\r\n"));
        for request in &requests[count - 2..] {
            assert!(request.contains("authorization: Bearer new\r\n"));
        }
    }
}

#[tokio::test]
async fn same_token_issuance_does_not_renew_a_rejected_cache_entry() {
    let (addr, _server, requests) = mock_server_with_requests(vec![
        rejected_token(99991663, "expired"),
        tenant_token("old"),
    ])
    .await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .token_cache(Arc::new(SharedCache {
            first_key: Mutex::new(None),
            on_recheck: Ok("old"),
        }))
        .build()
        .unwrap();
    let error = client
        .raw_request(
            &resource(AccessTokenType::Tenant),
            &RequestOption::default(),
        )
        .await
        .unwrap_err();
    assert_rejection(error, 99991663, "expired");
    assert_eq!(requests.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn failed_cache_recheck_stops_before_reissuance_or_replay() {
    let (addr, _server, requests) =
        mock_server_with_requests(vec![rejected_token(99991663, "expired")]).await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .token_cache(Arc::new(SharedCache {
            first_key: Mutex::new(None),
            on_recheck: Err("cache unavailable"),
        }))
        .build()
        .unwrap();
    let error = client
        .raw_request(
            &resource(AccessTokenType::Tenant),
            &RequestOption::default(),
        )
        .await
        .unwrap_err();
    assert_eq!(
        error.token_error(),
        Some(&larksuite_oapi_sdk_rs::TokenError::CacheRead)
    );
    assert!(!format!("{error:?} {error}").contains("cache unavailable"));
    assert_eq!(requests.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn failed_reissuance_returns_the_token_error_without_another_resource_request() {
    let (addr, _server, requests) = mock_server_with_requests(vec![
        tenant_token("old"),
        rejected_token(99991663, "first"),
        http_response(200, r#"{"code":123,"msg":"issuance denied"}"#),
    ])
    .await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .build()
        .unwrap();
    let error = client
        .raw_request(
            &resource(AccessTokenType::Tenant),
            &RequestOption::default(),
        )
        .await
        .unwrap_err();
    assert_eq!(error.api_code(), Some(123));
    assert_eq!(error.status(), Some(200));
    assert_eq!(
        error.submission_state(),
        larksuite_oapi_sdk_rs::SubmissionState::Rejected
    );
    assert!(
        matches!(&error, LarkError::Refresh { rejection, .. } if rejection.code == 99991663 && rejection.log_id() == Some("first"))
    );
    assert!(!format!("{error:?} {error}").contains("issuance denied"));
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    assert!(requests[2].starts_with("POST /open-apis/auth/v3/tenant_access_token/internal "));
}

#[tokio::test]
async fn calendar_creation_refreshes_managed_credentials_only_with_a_stable_key() {
    use larksuite_oapi_sdk_rs::service::calendar::{CreateEventQuery, CreateEventReqBody};
    for key in [None, Some("stable")] {
        let (addr, server, requests) = mock_server_with_requests(vec![
            tenant_token("old"),
            rejected_token(99991663, "expired"),
            tenant_token("new"),
            http_response(200, r#"{"code":0,"data":{"event":{"event_id":"one"}}}"#),
        ])
        .await;
        let client = LarkClient::builder("app", "secret")
            .base_url(format!("http://{addr}"))
            .build()
            .unwrap();
        let body = CreateEventReqBody::default();
        let query = CreateEventQuery::new("cal", &body).idempotency_key(key);
        let result = client
            .calendar()
            .event
            .create_by_query(&query, &RequestOption::default())
            .await;
        let requests = requests.lock().unwrap();
        assert!(requests[1].contains("authorization: Bearer old\r\n"));
        if key.is_some() {
            assert!(result.unwrap().success());
            assert_eq!(requests.len(), 4);
            assert!(requests[3].contains("authorization: Bearer new\r\n"));
            for index in [1, 3] {
                assert!(requests[index].starts_with(
                    "POST /open-apis/calendar/v4/calendars/cal/events?idempotency_key=stable "
                ));
            }
        } else {
            assert_rejection(result.unwrap_err(), 99991663, "expired");
            assert_eq!(requests.len(), 2);
        }
        server.abort();
    }
}

#[tokio::test]
async fn calendar_delete_and_reply_stop_on_managed_token_rejection() {
    use larksuite_oapi_sdk_rs::service::calendar::{ReplyEventReqBody, RsvpStatus};

    for delete in [true, false] {
        let (addr, server, requests) = mock_server_with_requests(vec![
            tenant_token("old"),
            rejected_token(99991663, "expired"),
            tenant_token("new"),
            http_response(200, r#"{"code":0}"#),
        ])
        .await;
        let client = LarkClient::builder("app", "secret")
            .base_url(format!("http://{addr}"))
            .build()
            .unwrap();
        let events = client.calendar().event;
        let option = RequestOption::default();
        let result = if delete {
            events.delete("cal", "evt", None, &option).await
        } else {
            events
                .reply(
                    "cal",
                    "evt",
                    &ReplyEventReqBody::new(RsvpStatus::Tentative),
                    &option,
                )
                .await
        };
        assert_rejection(result.unwrap_err(), 99991663, "expired");
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 2);
        assert!(requests[1].contains("authorization: Bearer old\r\n"));
        server.abort();
    }
}
