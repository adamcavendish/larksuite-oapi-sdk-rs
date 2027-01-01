#![cfg(feature = "ws")]

mod common;

use std::collections::HashMap;
use std::future::{Future, pending, ready};
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
#[cfg(feature = "channel")]
use std::time::{SystemTime, UNIX_EPOCH};

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use common::{http_response, http_response_with_headers, mock_server_with_requests};
use futures_util::{SinkExt as _, StreamExt as _};
#[cfg(feature = "channel")]
use larksuite_oapi_sdk_rs::EventError;
#[cfg(feature = "channel")]
use larksuite_oapi_sdk_rs::channel::{BotIdentity, Channel};
#[cfg(feature = "channel")]
use larksuite_oapi_sdk_rs::event::{CardActionTriggerResponse, EventReq, Toast};
use larksuite_oapi_sdk_rs::ws::{
    TenantAccessTokenProvider, TenantDPoPBindingProvider, WsClient, proto,
};
use larksuite_oapi_sdk_rs::{
    ClientAssertionProvider, CodeError, CodeErrorInfo, DPoPBinding, DPoPClock, DPoPError, DPoPKey,
    EventDispatcher, LarkClient, LarkError, TargetInfo, Token,
};
use p256::ecdsa::{Signature, VerifyingKey, signature::Verifier as _};
use prost::Message as _;
use serde_json::Value;
use sha2::{Digest, Sha256};
use tokio::net::TcpListener;
use tokio::sync::{mpsc, oneshot};
use tokio::time::timeout;
use tokio_tungstenite::accept_hdr_async;
use tokio_tungstenite::tungstenite::handshake::server::{Request, Response};
use tokio_tungstenite::tungstenite::{Error as WsError, Message};
use tracing_subscriber::fmt::writer::{MakeWriter, MakeWriterExt};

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

impl<F, Fut> TenantDPoPBindingProvider for Provider<F>
where
    F: Fn() -> Fut + Send + Sync,
    Fut: Future<Output = Result<DPoPBinding, LarkError>> + Send + 'static,
{
    fn retrieve_binding(
        &self,
    ) -> Pin<Box<dyn Future<Output = Result<DPoPBinding, LarkError>> + Send + '_>> {
        Box::pin((self.0)())
    }
}

#[derive(Debug)]
struct TestClock(Option<i64>);

impl DPoPClock for TestClock {
    fn now_unix_seconds(&self) -> Result<i64, DPoPError> {
        self.0.ok_or(DPoPError::Clock)
    }
}

fn client(addr: SocketAddr) -> LarkClient {
    LarkClient::builder("app-id", "app-secret")
        .base_url(format!("http://{addr}"))
        .timeout(Duration::from_secs(2))
        .build()
        .unwrap()
}

// Check outside the callbacks because the client isolates callback panics.
async fn start_without_ready_or_retry(ws: WsClient) -> Result<(), LarkError> {
    let (tx, mut callbacks) = mpsc::unbounded_channel();
    let ready_tx = tx.clone();
    let ready_control = ws.control();
    let retry_control = ws.control();
    let ws = ws
        .on_ready(move || {
            let _ = ready_tx.send("ready");
            ready_control.close();
        })
        .on_reconnecting(move || {
            let _ = tx.send("reconnecting");
            retry_control.close();
        });
    let result = timeout(Duration::from_secs(3), ws.start()).await.unwrap();
    assert_eq!(callbacks.try_recv().ok(), None);
    result
}

#[tokio::test]
async fn invalid_gateway_settings_stop_before_token_lookup_in_both_modes() {
    let (addr, server, requests) = mock_server_with_requests(vec![http_response(200, "{}")]).await;
    let sdk = client(addr);
    for reconnect in [true, false] {
        let ws = || {
            sdk.ws_client(EventDispatcher::new("", ""))
                .auto_reconnect(reconnect)
                .tenant_access_token_provider(Arc::new(Provider(
                    || -> std::future::Ready<Result<String, LarkError>> {
                        panic!("invalid gateway settings reached token retrieval")
                    },
                )))
        };
        for configured in [
            ws().connection_host(""),
            ws().connection_host("secret@host.example"),
            ws().connection_host("host.example:99999"),
            ws().connection_headers(HashMap::from([(
                "sEc-WeBsOcKeT-Key".into(),
                "secret".into(),
            )])),
        ] {
            let result = start_without_ready_or_retry(configured).await;
            assert!(
                matches!(result, Err(LarkError::IllegalParam(message)) if !format!("{message:?} {message}").contains("secret"))
            );
        }
    }
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

#[tokio::test]
async fn forbidden_gateway_keeps_the_wire_url_private_and_stops_reconnecting() {
    static LOGS: Mutex<Vec<u8>> = Mutex::new(Vec::new());
    // Other tests can register the shared WebSocket callsites first. Give the
    // test binary one subscriber, and capture only this current-thread runtime.
    let owner = std::thread::current().id();
    tracing::subscriber::set_global_default(
        tracing_subscriber::fmt()
            .with_ansi(false)
            .with_max_level(tracing::Level::INFO)
            .with_writer(
                (|| LOGS.make_writer()).with_filter(move |_| std::thread::current().id() == owner),
            )
            .finish(),
    )
    .unwrap();
    let (gateway, gateway_server, handshakes) =
        mock_server_with_requests(vec![http_response_with_headers(
            403,
            "Handshake-Msg: private-echo\r\nX-Tt-Logid: gateway-id\r\n",
            "private-body",
        )])
        .await;
    let target =
        "/private-path?device_id=private-device&service_id=515151&signature=private-signature";
    let body = serde_json::json!({"code":0,"data":{"URL":format!("ws://{gateway}{target}")}});
    let (addr, server, requests) =
        mock_server_with_requests(vec![http_response(200, &body.to_string())]).await;
    let (tx, mut errors) = mpsc::unbounded_channel();
    let ws = client(addr)
        .ws_client(EventDispatcher::new("", ""))
        .tenant_access_token_provider(Arc::new(Provider(|| ready(Ok("private-token".into())))))
        .on_error(move |error| {
            tx.send(format!("{error} {error:?}")).unwrap();
            panic!("private-callback-panic");
        });
    let result = start_without_ready_or_retry(ws).await;
    assert_eq!(requests.lock().unwrap().len(), 1);
    let handshakes = handshakes.lock().unwrap();
    assert_eq!(handshakes.len(), 1);
    assert!(handshakes[0].starts_with(&format!("GET {target} HTTP/1.1")));
    assert!(!handshakes[0].contains("private-token"));
    let logs = String::from_utf8(LOGS.lock().unwrap().clone()).unwrap();
    assert!(logs.contains(&format!("ws://{gateway}")), "{logs:?}");
    assert!(logs.contains("ws error callback panicked"), "{logs:?}");
    assert!(!logs.contains("private-") && !logs.contains("515151"));
    let error = result.unwrap_err();
    let reported = errors.try_recv().unwrap();
    assert_eq!(reported, format!("{error} {error:?}"));
    assert!(!reported.contains("private-"));
    assert!(errors.try_recv().is_err());
    assert_eq!(error.status(), Some(403));
    assert_eq!(error.api_code(), None);
    assert_eq!(error.log_id(), Some("gateway-id"));
    assert!(matches!(
        error.event(),
        Some(larksuite_oapi_sdk_rs::EventError::Handshake { code: None, .. })
    ));
    gateway_server.abort();
    server.abort();
}

#[tokio::test]
async fn handshake_headers_override_http_status_and_only_connection_limits_stop_514() {
    let response = http_response(
        200,
        r#"{"code":0,"data":{"URL":"wss://gateway.example/ws"}}"#,
    );
    let (addr, server, requests) = mock_server_with_requests(vec![response]).await;
    let cases = [
        (503, "403", "", 403, true),
        (403, "0", "", 403, true),
        (403, "invalid", "", 403, true),
        (403, "514", "1000040350", 514, true),
        (403, "514", "1000040351", 514, false),
        (403, "514", "invalid", 514, false),
        (503, "0", "", 503, false),
    ];
    for (status, code, auth, expected, terminal) in cases {
        let (tx, mut errors) = mpsc::unbounded_channel();
        let ws = client(addr)
            .ws_client(EventDispatcher::new("", ""))
            .websocket_connector(move |_| async move {
                Err(WsError::Http(
                    http::Response::builder()
                        .status(status)
                        .header("Handshake-Status", code)
                        .header("Handshake-Autherrcode", auth)
                        .header("Handshake-Msg", "private-message")
                        .body(Some(b"private-body".to_vec()))
                        .unwrap(),
                ))
            })
            .on_error(move |err| {
                let Some(larksuite_oapi_sdk_rs::EventError::Handshake {
                    code: gateway,
                    auth_code,
                    ..
                }) = err.event()
                else {
                    panic!("expected handshake status")
                };
                assert_eq!(err.status(), Some(status));
                assert_eq!(err.api_code(), None);
                assert_eq!(
                    *gateway,
                    code.parse::<i64>().ok().filter(|&value| value != 0)
                );
                assert_eq!(*auth_code, auth.parse::<i64>().ok());
                assert!(!format!("{err:?}").contains("private-"));
                tx.send(gateway.unwrap_or(i64::from(status))).unwrap();
            });
        let control = ws.control();
        let ws = ws.on_reconnecting(move || control.close());
        let result = timeout(Duration::from_secs(3), ws.start()).await.unwrap();
        assert_eq!(errors.try_recv().unwrap(), expected);
        assert_eq!(result.is_err(), terminal);
    }
    assert_eq!(requests.lock().unwrap().len(), cases.len());
    server.abort();
}

#[tokio::test]
async fn rejected_candidate_stream_never_becomes_ready() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let gateway = listener.local_addr().unwrap();
    let peer = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        tokio_tungstenite::accept_async(stream).await.unwrap()
    });
    let body =
        serde_json::json!({"code":0,"data":{"URL":format!("ws://{gateway}/ws?device_id=unused")}});
    let (addr, server, _) =
        mock_server_with_requests(vec![http_response(200, &body.to_string())]).await;
    let ws = client(addr)
        .ws_client(EventDispatcher::new("", ""))
        .websocket_connector(|url| async move {
            let (stream, mut response) = tokio_tungstenite::connect_async(url).await?;
            *response.status_mut() = http::StatusCode::FORBIDDEN;
            Ok((stream, response))
        });
    let control = ws.control();
    let result = start_without_ready_or_retry(ws).await;
    assert!(
        matches!(result, Err(error) if error.status() == Some(403) && error.api_code().is_none())
    );
    assert!(control.connection_id().is_none());
    drop(peer.await.unwrap());
    server.abort();
}

#[tokio::test]
async fn custom_connector_failure_hides_dial_details_and_keeps_one_attempt_semantics() {
    let response = http_response(
        200,
        r#"{"code":0,"data":{"URL":"wss://gateway.example/private-path"}}"#,
    );
    let (addr, server, requests) = mock_server_with_requests(vec![response]).await;
    let (tx, mut errors) = mpsc::unbounded_channel();
    client(addr)
        .ws_client(EventDispatcher::new("", ""))
        .auto_reconnect(false)
        .websocket_connector(|url| async move {
            Err(WsError::Io(std::io::Error::new(
                std::io::ErrorKind::ConnectionRefused,
                url,
            )))
        })
        .on_error(move |error| {
            assert!(matches!(
                error.event(),
                Some(larksuite_oapi_sdk_rs::EventError::WebSocket {
                    operation: larksuite_oapi_sdk_rs::WebSocketOperation::Connect,
                    reason: larksuite_oapi_sdk_rs::WebSocketFailure::Io,
                    ..
                })
            ));
            tx.send(format!("{error} {error:?}")).unwrap();
        })
        .start()
        .await
        .unwrap();
    let error = errors.try_recv().unwrap();
    assert!(error.contains("ConnectionRefused"));
    assert!(!error.contains("private-path"));
    assert_eq!(requests.lock().unwrap().len(), 1);
    server.abort();
}

#[tokio::test]
async fn tenant_token_bootstrap_rotates_on_reconnect_and_keeps_headers_separate() {
    check_reconnect(None).await;
}

#[tokio::test]
async fn discovery_rotates_bound_tokens_and_keys_without_forwarding_proofs() {
    check_reconnect(Some([DPoPKey::generate(), DPoPKey::generate()])).await;
}

fn check_discovery_proof(proof: &str, expected_key: &DPoPKey, addr: SocketAddr) -> String {
    let (signed, signature) = proof.rsplit_once('.').unwrap();
    let (header, payload) = signed.split_once('.').unwrap();
    let decode =
        |s: &str| serde_json::from_slice::<Value>(&URL_SAFE_NO_PAD.decode(s).unwrap()).unwrap();
    let header = decode(header);
    assert_eq!(header["typ"], "dpop+jwt");
    assert_eq!(header["alg"], "ES256");
    let jwk = &header["jwk"];
    let thumbprint = URL_SAFE_NO_PAD.encode(Sha256::digest(serde_json::to_vec(jwk).unwrap()));
    assert_eq!(thumbprint, expected_key.thumbprint());
    let mut point = vec![4];
    for coord in ["x", "y"] {
        point.extend(
            URL_SAFE_NO_PAD
                .decode(jwk[coord].as_str().unwrap())
                .unwrap(),
        );
    }
    let key = VerifyingKey::from_sec1_bytes(&point).unwrap();
    let signature = Signature::from_slice(&URL_SAFE_NO_PAD.decode(signature).unwrap()).unwrap();
    key.verify(signed.as_bytes(), &signature).unwrap();

    let claims = decode(payload);
    assert_eq!(claims.as_object().unwrap().len(), 4);
    assert_eq!(claims["htm"], "POST");
    assert_eq!(
        claims["htu"],
        format!("http://{addr}/mapped/~/callback/ws/v2/endpoint")
    );
    assert_eq!(claims["iat"], 1_700_000_000);
    let id = claims["jti"].as_str().unwrap();
    assert!(!id.is_empty());
    id.to_owned()
}

async fn check_reconnect(keys: Option<[DPoPKey; 2]>) {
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
                assert!(!req.headers().contains_key("dpop"));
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
        .dpop_clock(Arc::new(TestClock(Some(1_700_000_000))))
        .platform_url_resolver(Arc::new(move |url: &str| {
            assert_eq!(url, "https://bootstrap.example/callback/ws/v2/endpoint");
            Ok(format!(
                "http://{addr}/mapped/%7e/callback/ws/v2/endpoint?route=one"
            ))
        }))
        .build()
        .unwrap();
    let calls = Arc::new(AtomicUsize::new(0));
    let provider_calls = Arc::clone(&calls);
    let (ready_tx, mut connected) = mpsc::unbounded_channel();
    let ws = client.ws_client(EventDispatcher::new("", ""));
    let mut headers = HashMap::from([("X-Bootstrap".into(), "bootstrap".into())]);
    let ws = if let Some(signing_keys) = keys.clone() {
        ws.tenant_dpop_binding_provider(Arc::new(Provider(move || {
            let index = provider_calls.fetch_add(1, Ordering::Relaxed);
            let binding = DPoPBinding::new(
                format!("Tenant-Token-{}", index + 1),
                signing_keys[index].clone(),
            )
            .unwrap();
            ready(Ok(binding))
        })))
    } else {
        headers.insert("Authorization".into(), "caller-value".into());
        headers.insert("AUTHORIZATION".into(), "other-caller-value".into());
        ws.tenant_access_token_provider(Arc::new(Provider(move || {
            let call = provider_calls.fetch_add(1, Ordering::Relaxed) + 1;
            ready(Ok(format!("Tenant-Token-{call}")))
        })))
    };
    let ws = ws
        .headers(headers)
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
    let mut previous_id = None;
    for (index, request) in requests.iter().enumerate() {
        let (headers, body) = request.split_once("\r\n\r\n").unwrap();
        assert_eq!(
            headers.lines().next().unwrap(),
            "POST /mapped/%7e/callback/ws/v2/endpoint?route=one HTTP/1.1"
        );
        assert_eq!(body, "{}");
        let values = |key: &str| {
            headers
                .lines()
                .filter_map(|line| line.split_once(':'))
                .filter(|(name, _)| name.eq_ignore_ascii_case(key))
                .map(|(_, value)| value.trim())
                .collect::<Vec<_>>()
        };
        let scheme = if keys.is_some() { "DPoP" } else { "Bearer" };
        assert_eq!(
            values("authorization"),
            [format!("{scheme} Tenant-Token-{}", index + 1)]
        );
        let proofs = values("dpop");
        if let Some(keys) = &keys {
            assert_eq!(proofs.len(), 1);
            let id = check_discovery_proof(proofs[0], &keys[index], addr);
            assert_ne!(previous_id.as_ref(), Some(&id));
            previous_id = Some(id);
        } else {
            assert!(proofs.is_empty());
        }
        let headers = headers.to_ascii_lowercase();
        assert!(headers.lines().any(|line| line == "x-bootstrap: bootstrap"));
        assert!(!headers.contains("x-handshake:"));
    }
    bootstrap.abort();
}

#[derive(Debug)]
enum Assertion {
    Empty,
    Unavailable,
    Proxy(SocketAddr),
}

impl ClientAssertionProvider for Assertion {
    fn retrieve_token(
        &self,
        audience: &str,
    ) -> Pin<Box<dyn Future<Output = Result<Token, LarkError>> + Send + '_>> {
        let result = match self {
            Self::Empty => Ok(Token {
                value: String::new(),
                target_info: None,
            }),
            Self::Unavailable => Err({
                let mut error = CodeError::new(19001, "private-provider");
                error.error = Some(CodeErrorInfo {
                    log_id: Some("provider-id".into()),
                    message: Some("private-details".into()),
                    ..Default::default()
                });
                error
            }
            .into()),
            Self::Proxy(addr) => {
                assert_eq!(audience, "logical.example");
                Ok(Token {
                    value: "private-assertion".into(),
                    target_info: Some(TargetInfo {
                        target_service: format!("http://{addr}"),
                        target_prefix: "/proxy".into(),
                    }),
                })
            }
        };
        Box::pin(ready(result))
    }
}

#[tokio::test]
async fn missing_credentials_and_empty_assertions_stop_before_bootstrap() {
    let (addr, server, requests) = mock_server_with_requests(vec![http_response(200, "{}")]).await;
    let domain = format!("http://{addr}");
    let missing = LarkClient::builder("app", "")
        .base_url(&domain)
        .build()
        .unwrap();
    let empty = LarkClient::builder("app", "unused")
        .base_url(&domain)
        .client_assertion_provider(Arc::new(Assertion::Empty))
        .build()
        .unwrap();
    let missing = start_without_ready_or_retry(missing.ws_client(EventDispatcher::new("", "")))
        .await
        .unwrap_err();
    assert!(matches!(missing, LarkError::IllegalParam(field) if field.field == "app_secret"));
    let empty = start_without_ready_or_retry(empty.ws_client(EventDispatcher::new("", "")))
        .await
        .unwrap_err();
    assert_eq!(
        empty.token_error(),
        Some(&larksuite_oapi_sdk_rs::TokenError::EmptyAssertion)
    );
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

#[tokio::test]
async fn assertion_provider_failure_retries_without_leaking_details_or_using_the_secret() {
    let (addr, server, requests) = mock_server_with_requests(vec![http_response(200, "{}")]).await;
    let (tx, mut errors) = mpsc::unbounded_channel();
    let ws = LarkClient::builder("app", "unused")
        .base_url(format!("http://{addr}"))
        .client_assertion_provider(Arc::new(Assertion::Unavailable))
        .build()
        .unwrap()
        .ws_client(EventDispatcher::new("", ""))
        .on_error(move |error| tx.send(format!("{error} {error:?}")).unwrap());
    let control = ws.control();
    let ws = ws.on_reconnecting(move || control.close());
    timeout(Duration::from_secs(3), ws.start())
        .await
        .unwrap()
        .unwrap();
    let error = errors.try_recv().unwrap();
    assert!(!error.contains("private-"));
    assert!(error.contains("19001") && error.contains("provider-id"));
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

#[tokio::test]
async fn app_secret_and_proxied_assertion_stop_on_redacted_bootstrap_rejection() {
    let denied = http_response_with_headers(
        200,
        "X-Tt-Logid: rejected-id\r\n",
        r#"{"code":19001,"msg":"private-echo","data":[]}"#,
    );
    let (addr, server, requests) = mock_server_with_requests(vec![denied; 2]).await;
    let proxy = LarkClient::builder("app-id", "unused-secret")
        .base_url("https://logical.example")
        .oauth_audience("oauth-only.example")
        .client_assertion_provider(Arc::new(Assertion::Proxy(addr)))
        .build()
        .unwrap();
    for sdk in [client(addr), proxy] {
        let (tx, mut errors) = mpsc::unbounded_channel();
        let ws = sdk
            .ws_client(EventDispatcher::new("", ""))
            .channel_tag("trusted")
            .headers(HashMap::from([(
                "x-TaRget-service".into(),
                "caller.example".into(),
            )]))
            .on_error(move |error| tx.send(format!("{error} {error:?}")).unwrap());
        let result = start_without_ready_or_retry(ws).await;
        let error = result.unwrap_err();
        let reported = errors.try_recv().unwrap();
        assert_eq!(reported, format!("{error} {error:?}"));
        assert!(!reported.contains("private-"));
        assert!(errors.try_recv().is_err());
        let LarkError::Api(api) = error else {
            panic!("expected a platform rejection")
        };
        assert_eq!(api.code, 19001);
        assert_eq!(api.error.unwrap().log_id.as_deref(), Some("rejected-id"));
    }
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    assert!(requests[0].starts_with("POST /callback/ws/endpoint "));
    assert!(requests[0].contains(r#""AppSecret":"app-secret""#));
    let (headers, body) = requests[1].split_once("\r\n\r\n").unwrap();
    assert!(headers.starts_with("POST /proxy/callback/ws/endpoint "));
    let targets: Vec<_> = headers
        .lines()
        .filter_map(|line| line.split_once(':'))
        .filter(|(name, _)| name.eq_ignore_ascii_case("x-target-service"))
        .map(|(_, value)| value.trim())
        .collect();
    assert_eq!(targets, ["logical.example"]);
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(body).unwrap(),
        serde_json::json!({
            "AppID":"app-id","AppSecret":"","ClientAssertion":"private-assertion","ChannelTag":"trusted"
        })
    );
    server.abort();
}

#[tokio::test]
async fn app_secret_bootstrap_accepts_only_http_200_and_retries_temporary_failures() {
    let cases = [
        (
            201,
            r#"{"code":0,"data":{"URL":"wss://gateway.example","ClientConfig":{"ReconnectCount":0}}}"#,
        ),
        (401, r#"{"code":19001,"msg":"private-echo"}"#),
        (503, "private-body"),
        (200, r#"{"code":1,"msg":"private-busy"}"#),
        (200, r#"{"code":1000040343,"msg":"private-error"}"#),
        (
            200,
            r#"{"code":0,"data":{"URL":"https://private-endpoint"}}"#,
        ),
    ];
    let responses = cases
        .iter()
        .map(|(status, body)| {
            http_response_with_headers(*status, "X-Request-Id: transient-id\r\n", body)
        })
        .collect();
    let (addr, server, requests) = mock_server_with_requests(responses).await;
    for (status, _) in cases {
        let (tx, mut errors) = mpsc::unbounded_channel();
        let ws = client(addr)
            .ws_client(EventDispatcher::new("", ""))
            .websocket_connector(|_| async { panic!("invalid bootstrap reached the gateway") })
            .on_error(move |error| tx.send(error.clone()).unwrap());
        let control = ws.control();
        let ws = ws.on_reconnecting(move || control.close());
        timeout(Duration::from_secs(3), ws.start())
            .await
            .unwrap()
            .unwrap();
        let error = errors.try_recv().unwrap();
        assert_eq!(error.status(), Some(status));
        assert_eq!(error.log_id(), Some("transient-id"));
        assert!(!format!("{error} {error:?}").contains("private-"));
    }
    assert_eq!(requests.lock().unwrap().len(), cases.len());
    server.abort();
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
            .tenant_access_token_provider(provider.clone());
        let result = start_without_ready_or_retry(ws).await;
        assert!(
            matches!(result, Err(LarkError::IllegalParam(message)) if message.field == "app_id")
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
    assert!(matches!(result, Err(LarkError::IllegalParam(message)) if message.field == "provider"));
    let result = client(addr)
        .ws_client(EventDispatcher::new("", ""))
        .tenant_access_token_provider(provider)
        .channel_tag("trusted")
        .start()
        .await;
    assert!(
        matches!(result, Err(LarkError::IllegalParam(message)) if message.field == "channel_tag")
    );
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

#[tokio::test]
async fn bound_discovery_rejects_conflicting_credentials_before_lookup() {
    let (addr, server, requests) = mock_server_with_requests(vec![http_response(200, "{}")]).await;
    let provider = Arc::new(Provider(
        || -> std::future::Ready<Result<DPoPBinding, LarkError>> {
            panic!("invalid configuration must not request a binding");
        },
    ));
    let new_ws = |client: LarkClient| {
        client
            .ws_client(EventDispatcher::new("", ""))
            .tenant_dpop_binding_provider(provider.clone())
    };
    let builder = |app_id: &str| LarkClient::builder(app_id, "").base_url(format!("http://{addr}"));
    let mut defaults = http::HeaderMap::new();
    defaults.insert("DPoP", http::HeaderValue::from_static("manual-secret"));
    for ws in [
        new_ws(builder(" ").build().unwrap()),
        new_ws(
            builder("app")
                .client_assertion_provider(Arc::new(UnusedAssertionProvider))
                .build()
                .unwrap(),
        ),
        new_ws(builder("app").default_headers(defaults).build().unwrap()),
        new_ws(client(addr)).channel_tag("trusted"),
        new_ws(client(addr)).domain(format!("http://{addr}/?secret")),
        new_ws(client(addr)).domain(format!("http://{addr}/#secret")),
        new_ws(client(addr))
            .tenant_access_token_provider(Arc::new(Provider(|| ready(Ok("bearer".into()))))),
        new_ws(client(addr)).headers(HashMap::from([(
            "aUthorization".into(),
            "manual-secret".into(),
        )])),
        new_ws(client(addr)).headers(HashMap::from([("dPoP".into(), "manual-secret".into())])),
        new_ws(client(addr))
            .connection_headers(HashMap::from([("DPOP".into(), "manual-secret".into())])),
    ] {
        let err = start_without_ready_or_retry(ws).await.unwrap_err();
        assert!(matches!(err, LarkError::IllegalParam(_)));
        assert!(!format!("{err:?}").contains("secret"));
    }
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

#[tokio::test]
async fn invalid_binding_and_clock_stop_without_leaking_or_falling_back() {
    let (addr, server, requests) = mock_server_with_requests(vec![http_response(200, "{}")]).await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .dpop_clock(Arc::new(TestClock(None)))
        .build()
        .unwrap();
    for token in ["DPoP prefixed-secret", "token-secret"] {
        let ws = client
            .ws_client(EventDispatcher::new("", ""))
            .tenant_dpop_binding_provider(Arc::new(Provider(move || {
                ready(Ok(DPoPBinding::new(token, DPoPKey::generate()).unwrap()))
            })));
        let err = start_without_ready_or_retry(ws).await.unwrap_err();
        if token.contains(' ') {
            assert!(matches!(err, LarkError::Token(_)));
        } else {
            assert!(matches!(err, LarkError::DPoPProof(DPoPError::Clock)));
        }
        assert!(!format!("{err:?} {err}").contains("secret"));
    }
    let (tx, mut errors) = mpsc::unbounded_channel();
    client
        .ws_client(EventDispatcher::new("", ""))
        .tenant_dpop_binding_provider(Arc::new(Provider(|| {
            ready(Err(LarkError::from(std::io::Error::other(
                "provider-secret",
            ))))
        })))
        .auto_reconnect(false)
        .on_error(move |err| {
            let _ = tx.send(format!("{err:?} {err}"));
        })
        .start()
        .await
        .unwrap();
    assert!(!errors.try_recv().unwrap().contains("secret"));
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

#[tokio::test]
async fn malformed_proof_target_stops_before_sending_credentials() {
    let (addr, server, requests) = mock_server_with_requests(vec![http_response(200, "{}")]).await;
    let ws = client(addr)
        .ws_client(EventDispatcher::new("", ""))
        .domain(format!("http://{addr}/%zz-secret"))
        .tenant_dpop_binding_provider(Arc::new(Provider(|| {
            ready(Ok(
                DPoPBinding::new("token-secret", DPoPKey::generate()).unwrap()
            ))
        })));
    let err = start_without_ready_or_retry(ws).await.unwrap_err();
    assert!(matches!(err, LarkError::DPoPProof(DPoPError::InvalidUrl)));
    assert!(!format!("{err:?} {err}").contains("secret"));
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

#[tokio::test]
async fn signed_endpoint_request_does_not_follow_redirects() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response_with_headers(307, "Location: /redirected\r\n", ""),
        http_response(200, "{}"),
    ])
    .await;
    let (tx, mut errors) = mpsc::unbounded_channel();
    client(addr)
        .ws_client(EventDispatcher::new("", ""))
        .tenant_dpop_binding_provider(Arc::new(Provider(|| {
            ready(Ok(DPoPBinding::new("bound", DPoPKey::generate()).unwrap()))
        })))
        .auto_reconnect(false)
        .on_error(move |err| {
            let _ = tx.send(err.to_string());
        })
        .start()
        .await
        .unwrap();
    assert!(errors.try_recv().is_ok());
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    assert!(requests[0].starts_with("POST /callback/ws/v2/endpoint HTTP/1.1"));
    assert!(
        requests[0]
            .to_ascii_lowercase()
            .contains("authorization: dpop bound\r\n")
    );
    assert!(!requests[0].contains("app-secret"));
    server.abort();
}

#[tokio::test]
async fn closing_websocket_cancels_pending_tenant_token_retrieval() {
    check_pending_lookup(false).await;
    check_pending_lookup(true).await;
}

async fn check_pending_lookup(bound: bool) {
    let (addr, server, requests) = mock_server_with_requests(vec![http_response(200, "{}")]).await;
    let (entered_tx, mut entered) = mpsc::unbounded_channel();
    let entered_tx = Mutex::new(Some(entered_tx));
    async fn lookup<T>(entered: mpsc::UnboundedSender<()>) -> Result<T, LarkError> {
        entered.send(()).unwrap();
        let result = pending().await;
        drop(entered);
        result
    }
    let ws = client(addr).ws_client(EventDispatcher::new("", ""));
    let ws = if bound {
        ws.tenant_dpop_binding_provider(Arc::new(Provider(move || {
            lookup(entered_tx.lock().unwrap().take().unwrap())
        })))
    } else {
        ws.tenant_access_token_provider(Arc::new(Provider(move || {
            lookup(entered_tx.lock().unwrap().take().unwrap())
        })))
    };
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
            .on_error(move |error| error_tx.send(error.clone()).unwrap());
        let control = ws.control();
        // Only the retry callback can end this run successfully.
        let ws = ws.on_reconnecting(move || control.close());
        timeout(Duration::from_secs(2), ws.start())
            .await
            .unwrap()
            .unwrap();
        let error = errors.try_recv().unwrap();
        assert_eq!(error.status(), Some(200));
        assert_eq!(error.log_id(), Some("bad-gateway"));
        assert!(!format!("{error:?} {error}").contains("secret"));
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
            ready(Err({
                let mut error = CodeError::new(123, "provider-secret");
                error.error = Some(CodeErrorInfo {
                    log_id: Some("provider-request".into()),
                    message: Some("rendered-secret".into()),
                    troubleshooter: Some("url-secret".into()),
                    ..Default::default()
                });
                error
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
                        .map_err(|err| LarkError::from(std::io::Error::other(err))),
                )
            })))
            .on_error(move |error| captured.lock().unwrap().push(error.to_string()))
            .auto_reconnect(false)
            .start()
            .await
            .unwrap();
        let errors = errors.lock().unwrap();
        assert_eq!(errors.len(), 1);
        assert!(errors[0].contains("access token"));
        assert!(!errors[0].contains("secret"));
    }
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

#[tokio::test]
async fn invalid_tenant_token_stops_before_bootstrap_without_reconnecting() {
    let (addr, server, requests) = mock_server_with_requests(vec![http_response(200, "{}")]).await;
    for token in ["", "Bearer secret", "secret\x7f"] {
        let ws = client(addr)
            .ws_client(EventDispatcher::new("", ""))
            .tenant_access_token_provider(Arc::new(Provider(move || ready(Ok(token.into())))));
        let result = start_without_ready_or_retry(ws).await;
        assert!(
            matches!(result, Err(LarkError::Token(message)) if !format!("{message:?} {message}").contains("secret"))
        );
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
        let ws = client(addr)
            .ws_client(EventDispatcher::new("", ""))
            .tenant_access_token_provider(Arc::new(Provider(|| ready(Ok("token".into())))))
            .auto_reconnect(reconnect)
            .on_error(move |err| tx.send(format!("{err} {err:?}")).unwrap());
        let result = start_without_ready_or_retry(ws).await;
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
                    Err(CodeError::new(19001, "").into())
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
            .on_error(move |error| captured.lock().unwrap().push(error.clone()))
            .auto_reconnect(false)
            .start()
            .await
            .unwrap();
    }
    let errors = errors.lock().unwrap();
    assert_eq!(errors.len(), 2);
    assert_eq!(errors[0].status(), Some(404));
    assert_eq!(errors[0].log_id(), Some("missing-route"));
    assert_eq!(errors[0].api_code(), None);
    assert_eq!(errors[1].status(), Some(401));
    assert_eq!(errors[1].api_code(), Some(123));
    assert_eq!(errors[1].log_id(), Some("rejected-token"));
    assert!(
        errors
            .iter()
            .all(|error| !format!("{error:?} {error}").contains("reflected-secret"))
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

async fn local_gateway(
    dispatcher: EventDispatcher,
) -> (WsClient, TcpListener, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let gateway = listener.local_addr().unwrap();
    let body = serde_json::json!({"code":0,"data":{"URL":format!("ws://{gateway}/?device_id=active&service_id=1")}});
    let (addr, server, _) =
        mock_server_with_requests(vec![http_response(200, &body.to_string())]).await;
    (client(addr).ws_client(dispatcher), listener, server)
}

#[tokio::test]
async fn aborting_connected_client_clears_the_published_device() {
    let (ws, listener, server) = local_gateway(EventDispatcher::new("", "")).await;
    let (tx, mut ready) = mpsc::unbounded_channel();
    let control = ws.control();
    let running = tokio::spawn(ws.on_ready(move || tx.send(()).unwrap()).start());
    let (socket, _) = timeout(Duration::from_secs(3), listener.accept())
        .await
        .unwrap()
        .unwrap();
    let _peer = tokio_tungstenite::accept_async(socket).await.unwrap();
    assert_eq!(
        timeout(Duration::from_secs(3), ready.recv()).await.unwrap(),
        Some(())
    );
    assert_eq!(control.connection_id().as_deref(), Some("active"));
    running.abort();
    assert!(running.await.unwrap_err().is_cancelled());
    assert_eq!(control.connection_id(), None);
    assert!(matches!(
        control.attach_user("token").await,
        Err(LarkError::IllegalParam(_))
    ));
    server.abort();
}

#[tokio::test]
async fn clean_close_reports_reconnection_and_honors_close_from_callback() {
    let (ws, listener, server) = local_gateway(EventDispatcher::new("", "")).await;
    let control = ws.control();
    let (tx, mut events) = mpsc::unbounded_channel();
    let ready = tx.clone();
    let disconnected = tx.clone();
    let retry = tx.clone();
    let ws = ws
        .on_ready(move || ready.send("ready").unwrap())
        .on_disconnected(move || disconnected.send("disconnected").unwrap())
        .on_reconnecting(move || {
            retry.send("reconnecting").unwrap();
            panic!("retry panic");
        })
        .on_reconnected(move || {
            tx.send("reconnected").unwrap();
            control.close();
            panic!("reconnected panic");
        });
    let peer = tokio::spawn(async move {
        let (socket, _) = listener.accept().await.unwrap();
        let mut first = tokio_tungstenite::accept_async(socket).await.unwrap();
        first.close(None).await.unwrap();
        let (socket, _) = listener.accept().await.unwrap();
        tokio_tungstenite::accept_async(socket).await.unwrap()
    });
    timeout(Duration::from_secs(10), ws.start())
        .await
        .unwrap()
        .unwrap();
    drop(peer.await.unwrap());
    let mut observed = Vec::new();
    while let Ok(event) = events.try_recv() {
        observed.push(event);
    }
    assert_eq!(
        observed,
        [
            "ready",
            "disconnected",
            "reconnecting",
            "reconnected",
            "disconnected"
        ]
    );
    server.abort();
}

#[tokio::test]
async fn callback_panics_leave_the_session_available_for_the_next_event() {
    let (tx, mut dispatched) = mpsc::unbounded_channel();
    let dispatcher = EventDispatcher::new("", "")
        .on_event("test.panic", move |_| {
            let tx = tx.clone();
            async move {
                tokio::task::yield_now().await;
                tx.send(()).unwrap();
                panic!("event panic")
            }
        })
        .on_event("test.ok", |_| async { Ok(()) });
    let (ws, listener, server) = local_gateway(dispatcher).await;
    let (tx, mut events) = mpsc::unbounded_channel();
    let ready = tx.clone();
    let ws = ws
        .auto_reconnect(false)
        .on_ready(move || {
            ready.send("ready").unwrap();
            panic!("ready panic");
        })
        .on_disconnected(move || {
            tx.send("disconnected").unwrap();
            panic!("disconnect panic");
        });
    let control = ws.control();
    let running = tokio::spawn(ws.start());
    timeout(Duration::from_secs(3), async {
        let (socket, _) = listener.accept().await.unwrap();
        let mut peer = tokio_tungstenite::accept_async(socket).await.unwrap();
        for (seq_id, event_type) in [(1, "test.panic"), (2, "test.ok")] {
            let frame = proto::Frame {
                seq_id,
                method: 1,
                headers: vec![proto::Header {
                    key: "type".into(),
                    value: "event".into(),
                }],
                payload: Some(
                    serde_json::to_vec(&serde_json::json!({
                        "schema":"2.0", "header":{"event_type":event_type}, "event":{}
                    }))
                    .unwrap(),
                ),
                ..Default::default()
            };
            peer.send(Message::Binary(frame.encode_to_vec().into()))
                .await
                .unwrap();
            if seq_id == 1 {
                assert_eq!(dispatched.recv().await, Some(()));
            }
        }
        let bytes = peer.next().await.unwrap().unwrap().into_data();
        let ack = proto::Frame::decode(bytes).unwrap();
        assert_eq!(ack.seq_id, 2);
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&ack.payload.unwrap()).unwrap(),
            serde_json::json!({"code":200})
        );
        peer.close(None).await.unwrap();
        running.await.unwrap().unwrap();
    })
    .await
    .unwrap();
    assert_eq!(events.try_recv().unwrap(), "ready");
    assert_eq!(events.try_recv().unwrap(), "disconnected");
    assert_eq!(control.connection_id(), None);
    server.abort();
}

#[cfg(feature = "channel")]
fn channel_delivery_frame(seq: u64, callback: bool) -> proto::Frame {
    let (key, event) = if callback {
        (
            "card.action.trigger",
            serde_json::json!({"action":{"tag":"button","value":{"sequence":seq}}}),
        )
    } else {
        (
            "im.message.receive_v1",
            serde_json::json!({
                "sender":{"sender_type":"user","sender_id":{"open_id":"ou_user"},"tenant_key":"external"},
                "message":{"message_id":"om_same","chat_type":"p2p","message_type":"text","content":"{}",
                           "create_time": SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis().to_string()}
            }),
        )
    };
    proto::Frame {
        seq_id: seq,
        method: 1,
        headers: vec![proto::Header { key:"type".into(), value:"event".into() }],
        payload: Some(serde_json::to_vec(&serde_json::json!({
            "schema":"2.0","header":{"event_type":key,"app_id":"app-id","tenant_key":"receiver","event_id":format!("ev_{seq}")},"event":event
        })).unwrap()),
        ..Default::default()
    }
}

#[cfg(feature = "channel")]
#[tokio::test]
async fn channel_acknowledges_only_completed_dispatch_and_keeps_state_across_reconnects() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let gateway = listener.local_addr().unwrap();
    let response = |device| {
        http_response(
            200,
            &serde_json::json!({"code":0,"data":{
                "URL":format!("ws://{gateway}/?device_id={device}&service_id=1")
            }})
            .to_string(),
        )
    };
    let (addr, server, requests) =
        mock_server_with_requests(vec![response("first"), response("second")]).await;
    let (tx, mut lifecycle) = mpsc::unbounded_channel();
    let ready = tx.clone();
    let disconnect = tx.clone();
    let reconnect = tx.clone();
    let (panic_tx, mut panics) = mpsc::unbounded_channel();
    let card_panic = panic_tx.clone();
    let deliveries = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&deliveries);
    let responses = Arc::new(AtomicUsize::new(0));
    let replied = Arc::clone(&responses);
    let channel = Channel::builder(&client(addr), EventDispatcher::new("verify", ""))
        .bot_identity(
            "receiver",
            BotIdentity {
                open_id: Some("ou_bot".parse().unwrap()),
                ..Default::default()
            },
        )
        .on_message(move |message| {
            let attempt = count.fetch_add(1, Ordering::SeqCst);
            let signal = panic_tx.clone();
            async move {
                assert_eq!(message.context.as_ref().unwrap().tenant_key, "receiver");
                assert_eq!(message.sender.tenant_key, "external");
                match attempt {
                    0 => {
                        signal.send("message").unwrap();
                        panic!("message panic")
                    }
                    1 => Err(LarkError::Event(EventError::Handler)),
                    _ => Ok(()),
                }
            }
        })
        .respond_to_card_action(move |action| {
            let signal = card_panic.clone();
            replied.fetch_add(1, Ordering::SeqCst);
            async move {
                match action.as_request().event_id.as_deref() {
                    Some("ev_5") => Err(LarkError::Event(EventError::Handler)),
                    Some("ev_6") => {
                        signal.send("card").unwrap();
                        panic!("card panic")
                    }
                    _ => {
                        Ok(CardActionTriggerResponse::acknowledge().toast(Toast::new("received")?))
                    }
                }
            }
        })
        .on_ready(move || ready.send("ready").unwrap())
        .on_reconnecting(move || reconnect.send("reconnecting").unwrap())
        .on_reconnected(move || tx.send("reconnected").unwrap())
        .on_disconnected(move || disconnect.send("disconnected").unwrap())
        .build()
        .unwrap();
    // The exact same unsigned payload is rejected at the HTTP boundary.
    let unsigned = channel
        .dispatcher()
        .handle(EventReq {
            headers: Default::default(),
            body: channel_delivery_frame(1, false).payload.unwrap(),
            request_uri: "/events".into(),
        })
        .await;
    assert_eq!(unsigned.status_code, 500);
    assert_eq!(deliveries.load(Ordering::SeqCst), 0);

    let control = channel.control();
    let running = tokio::spawn(channel.start());
    timeout(Duration::from_secs(15), async {
        let (socket, _) = listener.accept().await.unwrap();
        let mut peer = tokio_tungstenite::accept_async(socket).await.unwrap();
        assert_eq!(lifecycle.recv().await, Some("ready"));
        assert_eq!(control.connection_id().as_deref(), Some("first"));
        for seq in 1..=7 {
            let frame = channel_delivery_frame(seq, seq >= 5);
            peer.send(Message::Binary(frame.encode_to_vec().into()))
                .await
                .unwrap();
            if matches!(seq, 1 | 6) {
                assert_eq!(
                    panics.recv().await,
                    Some(if seq == 1 { "message" } else { "card" })
                );
                continue;
            }
            let bytes = peer.next().await.unwrap().unwrap().into_data();
            let ack = proto::Frame::decode(bytes).unwrap();
            // The next completed delivery must be the first ACK after a panic.
            assert_eq!(ack.seq_id, seq);
            let body = serde_json::from_slice::<Value>(&ack.payload.unwrap()).unwrap();
            match seq {
                2 | 5 => assert_eq!(body, serde_json::json!({"code":500})),
                3 | 4 => assert_eq!(body, serde_json::json!({"code":200})),
                7 => {
                    assert_eq!(body["code"], 200);
                    let data = base64::engine::general_purpose::STANDARD
                        .decode(body["data"].as_str().unwrap())
                        .unwrap();
                    assert_eq!(
                        serde_json::from_slice::<Value>(&data).unwrap(),
                        serde_json::json!({"toast":{"type":"info","content":"received"}})
                    );
                }
                _ => unreachable!(),
            }
        }
        peer.close(None).await.unwrap();
        assert_eq!(lifecycle.recv().await, Some("disconnected"));
        assert_eq!(lifecycle.recv().await, Some("reconnecting"));
        let (socket, _) = listener.accept().await.unwrap();
        let mut second = tokio_tungstenite::accept_async(socket).await.unwrap();
        assert_eq!(lifecycle.recv().await, Some("reconnected"));
        assert_eq!(lifecycle.recv().await, Some("ready"));
        assert_eq!(control.connection_id().as_deref(), Some("second"));
        second
            .send(Message::Binary(
                channel_delivery_frame(8, false).encode_to_vec().into(),
            ))
            .await
            .unwrap();
        let bytes = second.next().await.unwrap().unwrap().into_data();
        let duplicate = proto::Frame::decode(bytes).unwrap();
        assert_eq!(duplicate.seq_id, 8);
        assert_eq!(
            serde_json::from_slice::<Value>(&duplicate.payload.unwrap()).unwrap(),
            serde_json::json!({"code":200})
        );
        control.close_and_wait().await;
        running.await.unwrap().unwrap();
        assert_eq!(lifecycle.recv().await, Some("disconnected"));
    })
    .await
    .unwrap();
    assert_eq!(control.connection_id(), None);
    assert_eq!(deliveries.load(Ordering::SeqCst), 3);
    assert_eq!(responses.load(Ordering::SeqCst), 3);
    assert_eq!(requests.lock().unwrap().len(), 2);
    server.abort();
}
