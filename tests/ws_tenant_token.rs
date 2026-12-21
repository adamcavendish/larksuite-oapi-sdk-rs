#![cfg(feature = "ws")]

mod common;

use std::collections::HashMap;
use std::future::{Future, pending, ready};
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::{http_response, http_response_with_headers, mock_server_with_requests};
use larksuite_oapi_sdk_rs::ws::TenantAccessTokenProvider;
use larksuite_oapi_sdk_rs::{
    ClientAssertionProvider, CodeError, CodeErrorInfo, EventDispatcher, LarkClient, LarkError,
    Token,
};
use tokio::net::TcpListener;
use tokio::sync::{mpsc, oneshot};
use tokio::time::timeout;
use tokio_tungstenite::accept_hdr_async;
use tokio_tungstenite::tungstenite::handshake::server::{Request, Response};

struct Provider<F>(F);

impl<F, Fut> TenantAccessTokenProvider for Provider<F>
where
    F: Fn() -> Fut + Send + Sync,
    Fut: Future<Output = Result<String, LarkError>> + Send + 'static,
{
    fn retrieve_token(
        &self,
    ) -> Pin<Box<dyn Future<Output = Result<String, LarkError>> + Send + '_>> {
        Box::pin((self.0)())
    }
}

fn client(addr: SocketAddr) -> LarkClient {
    LarkClient::builder("app-id", "app-secret")
        .base_url(format!("http://{addr}"))
        .timeout(Duration::from_secs(2))
        .build()
        .unwrap()
}

#[tokio::test]
async fn tenant_token_bootstrap_rotates_on_reconnect_and_keeps_headers_separate() {
    let ws_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let ws_addr = ws_listener.local_addr().unwrap();
    let (drop_first, first_closed) = oneshot::channel();
    let (drop_second, second_closed) = oneshot::channel();
    let gateway = tokio::spawn(async move {
        for closed in [first_closed, second_closed] {
            let (socket, _) = ws_listener.accept().await.unwrap();
            #[expect(
                clippy::result_large_err,
                reason = "tungstenite defines the handshake callback error type"
            )]
            let ws = accept_hdr_async(socket, |req: &Request, response: Response| {
                assert!(req.headers().get(http::header::AUTHORIZATION).is_none());
                assert!(!req.headers().contains_key("x-bootstrap"));
                assert_eq!(req.headers()["x-handshake"], "handshake");
                Ok(response)
            })
            .await
            .unwrap();
            closed.await.unwrap();
            drop(ws);
        }
    });
    let response = http_response(
        200,
        &format!(
            r#"{{"code":0,"data":{{"URL":"ws://{ws_addr}/?service_id=42","ClientConfig":{{"ReconnectCount":1,"PingInterval":60}}}}}}"#,
        ),
    );
    let (addr, bootstrap, requests) = mock_server_with_requests(vec![response]).await;
    let client = LarkClient::builder("app-id", "")
        .base_url("https://bootstrap.example")
        .timeout(Duration::from_secs(2))
        .platform_url_resolver(Arc::new(move |url: &str| {
            assert_eq!(url, "https://bootstrap.example/callback/ws/v2/endpoint");
            Ok(format!("http://{addr}/mapped/callback/ws/v2/endpoint"))
        }))
        .build()
        .unwrap();
    let calls = Arc::new(AtomicUsize::new(0));
    let provider_calls = Arc::clone(&calls);
    let (ready_tx, mut connected) = mpsc::unbounded_channel();
    let ws = client
        .ws_client(EventDispatcher::new("", ""))
        .tenant_access_token_provider(Arc::new(Provider(move || {
            let call = provider_calls.fetch_add(1, Ordering::Relaxed) + 1;
            ready(Ok(format!("Tenant-Token-{call}")))
        })))
        .headers(HashMap::from([
            ("Authorization".into(), "caller-value".into()),
            ("AUTHORIZATION".into(), "other-caller-value".into()),
            ("X-Bootstrap".into(), "bootstrap".into()),
        ]))
        .connection_headers(HashMap::from([("X-Handshake".into(), "handshake".into())]))
        .on_ready(move || ready_tx.send(()).unwrap());
    let control = ws.control();
    let running = tokio::spawn(ws.start());

    assert_eq!(
        timeout(Duration::from_secs(3), connected.recv())
            .await
            .unwrap(),
        Some(())
    );
    drop_first.send(()).unwrap();
    assert_eq!(
        timeout(Duration::from_secs(10), connected.recv())
            .await
            .unwrap(),
        Some(())
    );
    timeout(Duration::from_secs(3), control.close_and_wait())
        .await
        .unwrap();
    running.await.unwrap().unwrap();
    drop_second.send(()).unwrap();
    gateway.await.unwrap();

    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    assert_eq!(calls.load(Ordering::Relaxed), 2);
    for (index, request) in requests.iter().enumerate() {
        let (headers, body) = request.split_once("\r\n\r\n").unwrap();
        assert_eq!(
            headers.lines().next().unwrap(),
            "POST /mapped/callback/ws/v2/endpoint HTTP/1.1"
        );
        assert_eq!(body, "{}");
        let authorization: Vec<_> = headers
            .lines()
            .filter_map(|line| line.split_once(':'))
            .filter(|(name, _)| name.eq_ignore_ascii_case("authorization"))
            .map(|(_, value)| value.trim())
            .collect();
        assert_eq!(
            authorization,
            [format!("Bearer Tenant-Token-{}", index + 1)]
        );
        let headers = headers.to_ascii_lowercase();
        assert!(headers.lines().any(|line| line == "x-bootstrap: bootstrap"));
        assert!(!headers.contains("x-handshake:"));
    }
    bootstrap.abort();
}

#[derive(Debug)]
struct UnusedAssertionProvider;

impl ClientAssertionProvider for UnusedAssertionProvider {
    fn retrieve_token(
        &self,
        _: &str,
    ) -> Pin<Box<dyn Future<Output = Result<Token, LarkError>> + Send + '_>> {
        panic!("a conflicting assertion provider must not be called");
    }
}

#[tokio::test]
async fn tenant_token_bootstrap_rejects_invalid_configuration_before_io() {
    let (addr, server, requests) = mock_server_with_requests(vec![http_response(200, "{}")]).await;
    let provider = Arc::new(Provider(
        || -> std::future::Ready<Result<String, LarkError>> {
            panic!("invalid configuration must not call the tenant token provider");
        },
    ));
    for app_id in ["", "  ", "\t\u{3000}"] {
        let ws = LarkClient::builder(app_id, "unused-secret")
            .base_url(format!("http://{addr}"))
            .build()
            .unwrap()
            .ws_client(EventDispatcher::new("", ""))
            .tenant_access_token_provider(provider.clone())
            .on_reconnecting(|| panic!("invalid AppID must not trigger reconnects"));
        let result = ws.start().await;
        assert!(
            matches!(result, Err(LarkError::IllegalParam(message)) if message.contains("AppID"))
        );
    }
    let assertion_client = LarkClient::builder("app-id", "")
        .base_url(format!("http://{addr}"))
        .client_assertion_provider(Arc::new(UnusedAssertionProvider))
        .build()
        .unwrap();
    let result = assertion_client
        .ws_client(EventDispatcher::new("", ""))
        .tenant_access_token_provider(provider.clone())
        .start()
        .await;
    assert!(
        matches!(result, Err(LarkError::IllegalParam(message)) if message.contains("ClientAssertion"))
    );
    let result = client(addr)
        .ws_client(EventDispatcher::new("", ""))
        .tenant_access_token_provider(provider)
        .channel_tag("trusted")
        .start()
        .await;
    assert!(
        matches!(result, Err(LarkError::IllegalParam(message)) if message.contains("channel tag"))
    );
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

#[tokio::test]
async fn closing_websocket_cancels_pending_tenant_token_retrieval() {
    let (addr, server, requests) = mock_server_with_requests(vec![http_response(200, "{}")]).await;
    let (entered_tx, mut entered) = mpsc::unbounded_channel();
    let entered_tx = Mutex::new(Some(entered_tx));
    let provider = Provider(move || {
        let entered_tx = entered_tx.lock().unwrap().take().unwrap();
        async move {
            entered_tx.send(()).unwrap();
            let result = pending::<Result<String, LarkError>>().await;
            drop(entered_tx);
            result
        }
    });
    let ws = client(addr)
        .ws_client(EventDispatcher::new("", ""))
        .tenant_access_token_provider(Arc::new(provider));
    let control = ws.control();
    let running = tokio::spawn(ws.start());

    assert_eq!(
        timeout(Duration::from_secs(2), entered.recv())
            .await
            .unwrap(),
        Some(())
    );
    timeout(Duration::from_secs(2), control.close_and_wait())
        .await
        .unwrap();
    assert_eq!(
        entered.try_recv(),
        Err(mpsc::error::TryRecvError::Disconnected)
    );
    running.await.unwrap().unwrap();
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

#[tokio::test]
async fn dropping_start_releases_shutdown_waiters() {
    let ws = LarkClient::builder("app-id", "")
        .build()
        .unwrap()
        .ws_client(EventDispatcher::new("", ""))
        .tenant_access_token_provider(Arc::new(Provider(pending)));
    let control = ws.control();
    let mut running = Box::pin(ws.start());
    assert!(futures_util::poll!(&mut running).is_pending());
    let mut closing = Box::pin(control.close_and_wait());
    assert!(futures_util::poll!(&mut closing).is_pending());
    drop(running);
    timeout(Duration::from_secs(2), closing).await.unwrap();
}

#[tokio::test]
async fn invalid_gateway_does_not_replace_the_reconnect_policy() {
    for url in [
        "",
        "relative?ticket=secret",
        "https://example.com/ws",
        "wss://user:secret@example.com/",
        "wss://example.com/#secret",
    ] {
        let body = serde_json::json!({
            "code": 0,
            "data": { "URL": url, "ClientConfig": {} },
        });
        let (addr, server, _) = mock_server_with_requests(vec![http_response_with_headers(
            200,
            "X-Request-Id: bad-gateway\r\n",
            &body.to_string(),
        )])
        .await;
        let (error_tx, mut errors) = mpsc::unbounded_channel();
        let ws = client(addr)
            .ws_client(EventDispatcher::new("", ""))
            .tenant_access_token_provider(Arc::new(Provider(|| ready(Ok("token".into())))))
            .websocket_connector(|_| async { panic!("invalid gateway must not be dialed") })
            .on_error(move |error| error_tx.send(error.to_string()).unwrap());
        let control = ws.control();
        // Only the retry callback can end this run successfully.
        let ws = ws.on_reconnecting(move || control.close());
        timeout(Duration::from_secs(2), ws.start())
            .await
            .unwrap()
            .unwrap();
        let error = errors.try_recv().unwrap();
        assert!(error.contains("HTTP 200") && error.contains("bad-gateway"));
        assert!(!error.contains("secret"));
        server.abort();
    }
}

#[tokio::test]
async fn provider_api_errors_keep_only_the_code_and_diagnostic_id() {
    let (addr, server, requests) = mock_server_with_requests(vec![http_response(200, "{}")]).await;
    let (tx, mut errors) = mpsc::unbounded_channel();
    client(addr)
        .ws_client(EventDispatcher::new("", ""))
        .tenant_access_token_provider(Arc::new(Provider(|| {
            ready(Err(CodeError {
                code: 123,
                msg: "provider-secret".into(),
                error: Some(CodeErrorInfo {
                    log_id: Some("provider-request".into()),
                    message: Some("rendered-secret".into()),
                    troubleshooter: Some("url-secret".into()),
                    ..Default::default()
                }),
            }
            .into()))
        })))
        .on_error(move |error| {
            let LarkError::Api(api) = error else {
                panic!("expected an API error")
            };
            assert_eq!(api.code, 123);
            assert_eq!(
                api.error.as_ref().unwrap().log_id.as_deref(),
                Some("provider-request")
            );
            tx.send(format!("{error} {error:?}")).unwrap();
        })
        .auto_reconnect(false)
        .start()
        .await
        .unwrap();
    assert!(!errors.try_recv().unwrap().contains("secret"));
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

#[tokio::test]
async fn invalid_tenant_tokens_and_provider_errors_are_redacted_without_fallback() {
    let (addr, server, requests) = mock_server_with_requests(vec![http_response(200, "{}")]).await;
    let client = client(addr);
    for token in [
        Err("provider-secret"),
        Ok(""),
        Ok("Bearer prefixed-secret"),
        Ok("token\nsecret"),
        Ok("token\x7fsecret"),
    ] {
        let errors = Arc::new(Mutex::new(Vec::new()));
        let captured = Arc::clone(&errors);
        client
            .ws_client(EventDispatcher::new("", ""))
            .tenant_access_token_provider(Arc::new(Provider(move || {
                ready(
                    token
                        .map(str::to_owned)
                        .map_err(|err| LarkError::Token(err.into())),
                )
            })))
            .on_error(move |error| captured.lock().unwrap().push(error.to_string()))
            .auto_reconnect(false)
            .start()
            .await
            .unwrap();
        let errors = errors.lock().unwrap();
        assert_eq!(errors.len(), 1);
        assert!(errors[0].contains("tenant access token"));
        assert!(!errors[0].contains("secret"));
    }
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

#[tokio::test]
async fn invalid_tenant_token_stops_before_bootstrap_without_reconnecting() {
    let (addr, server, requests) = mock_server_with_requests(vec![http_response(200, "{}")]).await;
    for token in ["", "Bearer secret", "secret\x7f"] {
        let result = client(addr)
            .ws_client(EventDispatcher::new("", ""))
            .tenant_access_token_provider(Arc::new(Provider(move || ready(Ok(token.into())))))
            .on_reconnecting(|| panic!("invalid credentials must not trigger reconnects"))
            .start()
            .await;
        assert!(matches!(result, Err(LarkError::Token(message)) if !message.contains("secret")));
    }
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

#[tokio::test]
async fn tenant_bootstrap_rejection_stops_with_redacted_code_and_log_id() {
    let denied = http_response_with_headers(
        200,
        "X-Tt-Logid: denied-id\r\n",
        r#"{"code":19001,"msg":"secret","data":[]}"#,
    );
    let (addr, server, requests) = mock_server_with_requests(vec![denied; 2]).await;
    for reconnect in [true, false] {
        let (tx, mut errors) = mpsc::unbounded_channel();
        let result = client(addr)
            .ws_client(EventDispatcher::new("", ""))
            .tenant_access_token_provider(Arc::new(Provider(|| ready(Ok("token".into())))))
            .auto_reconnect(reconnect)
            .on_error(move |err| tx.send(format!("{err} {err:?}")).unwrap())
            .on_reconnecting(|| panic!("business rejection must stop the client"))
            .start()
            .await;
        let error = errors.try_recv().unwrap();
        assert!(error.contains("19001") && error.contains("denied-id"));
        assert!(!error.contains("secret"));
        assert!(errors.try_recv().is_err());
        if reconnect {
            let err = result.unwrap_err();
            assert_eq!(format!("{err} {err:?}"), error);
            assert!(matches!(err, LarkError::Api(api) if api.code == 19001));
        } else {
            result.unwrap();
        }
    }
    assert_eq!(requests.lock().unwrap().len(), 2);
    server.abort();
}

#[tokio::test]
async fn transient_bootstrap_and_provider_failures_keep_the_reconnect_policy() {
    let responses = vec![
        http_response(200, r#"{"code":1}"#),
        http_response(200, r#"{"code":1000040343}"#),
        http_response(401, r#"{"code":19001}"#),
        http_response(503, "unavailable"),
    ];
    let count = responses.len();
    let (addr, server, requests) = mock_server_with_requests(responses).await;
    for attempt in 0..=count {
        let ws = client(addr)
            .ws_client(EventDispatcher::new("", ""))
            .tenant_access_token_provider(Arc::new(Provider(move || {
                ready(if attempt == count {
                    Err(CodeError {
                        code: 19001,
                        ..Default::default()
                    }
                    .into())
                } else {
                    Ok("token".into())
                })
            })));
        let control = ws.control();
        let ws = ws.on_reconnecting(move || control.close());
        timeout(Duration::from_secs(2), ws.start())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(requests.lock().unwrap().len(), (attempt + 1).min(count));
    }
    server.abort();
}

#[tokio::test]
async fn tenant_token_bootstrap_keeps_safe_http_and_platform_diagnostics() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response_with_headers(404, "X-Request-Id: missing-route\r\n", "reflected-secret"),
        http_response_with_headers(
            401,
            "Content-Type: application/json\r\nX-Tt-Logid: rejected-token\r\n",
            r#"{"code":123,"msg":"reflected-secret","error":{"message":"reflected-secret"},"data":[]}"#,
        ),
    ])
    .await;
    let client = client(addr);
    let errors = Arc::new(Mutex::new(Vec::new()));
    for _ in 0..2 {
        let captured = Arc::clone(&errors);
        client
            .ws_client(EventDispatcher::new("", ""))
            .tenant_access_token_provider(Arc::new(Provider(|| {
                ready(Ok("reflected-secret".into()))
            })))
            .on_error(move |error| captured.lock().unwrap().push(error.to_string()))
            .auto_reconnect(false)
            .start()
            .await
            .unwrap();
    }
    let errors = errors.lock().unwrap();
    assert_eq!(errors.len(), 2);
    assert!(errors[0].contains("HTTP 404") && errors[0].contains("missing-route"));
    assert!(errors[1].contains("HTTP 401") && errors[1].contains("code: 123"));
    assert!(errors[1].contains("rejected-token"));
    assert!(
        errors
            .iter()
            .all(|error| !error.contains("reflected-secret"))
    );
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    assert!(
        requests
            .iter()
            .all(|request| request.starts_with("POST /callback/ws/v2/endpoint "))
    );
    server.abort();
}
