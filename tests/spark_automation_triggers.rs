mod common;

use std::collections::BTreeMap;
use std::io::{self, Write};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex, OnceLock};

use common::{http_response, http_response_with_headers, mock_server_with_requests};
use larksuite_oapi_sdk_rs::service::spark::v1::{
    AutomationTriggerType, ListAutomationTriggersQuery,
};
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use serde_json::{Value, json};

const WEBHOOK_TOKEN: &str = "synthetic-automation-webhook-token";
const PREVIEW_URL: &str = "https://example.invalid/webhook/private-preview";
const RUNTIME_URL: &str = "https://example.invalid/webhook/private-runtime";

#[derive(Clone, Default)]
struct Logs(Arc<Mutex<Vec<u8>>>);

impl Write for Logs {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn logs() -> &'static Logs {
    static LOGS: OnceLock<Logs> = OnceLock::new();
    LOGS.get_or_init(|| {
        let logs = Logs::default();
        let writer = logs.clone();
        tracing::subscriber::set_global_default(
            tracing_subscriber::fmt()
                .with_ansi(false)
                .with_max_level(tracing::Level::DEBUG)
                .with_writer(move || writer.clone())
                .finish(),
        )
        .unwrap();
        logs
    })
}

fn client(addr: SocketAddr, max_retries: u32) -> LarkClient {
    logs();
    LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}/gateway"))
        .max_retries(max_retries)
        .log_req_at_debug()
        .build()
        .unwrap()
}

fn user_option() -> RequestOption {
    RequestOption {
        user_access_token: Some("spark-user".into()),
        ..Default::default()
    }
}

fn ok_response(data: Value) -> String {
    http_response(200, &json!({"code": 0, "data": data}).to_string())
}

fn check_no_credentials(text: &str) {
    for secret in [WEBHOOK_TOKEN, PREVIEW_URL, RUNTIME_URL] {
        assert!(!text.contains(secret), "credential leaked: {text}");
    }
}

fn check_logs(addr: SocketAddr, response_count: usize) {
    let bytes = logs().0.lock().unwrap();
    let text = String::from_utf8_lossy(&bytes);
    let url = format!("url=http://{addr}/gateway/open-apis/spark/v1/apps/");
    let responses: Vec<_> = text
        .lines()
        .filter(|line| line.contains("lark.response") && line.contains(&url))
        .collect();
    assert_eq!(responses.len(), response_count, "{responses:?}");
    for line in responses {
        assert!(
            line.contains("<omitted sensitive token response>"),
            "{line}"
        );
    }
    check_no_credentials(&text);
}

#[tokio::test]
async fn list_and_get_encode_paths_and_keep_cursors_and_webhook_credentials_separate() {
    let trigger = json!({
        "name": "route/?审批#",
        "description": "Inbound workflow",
        "trigger_type": "webhook",
        "status": "enabled",
        "trigger_condition": {
            "preview_url": PREVIEW_URL,
            "runtime_url": RUNTIME_URL,
            "token_enabled": false,
            "token_value": WEBHOOK_TOKEN,
            "white_ip_list": ["192.0.2.0/24"],
            "unknown": { "token_value": WEBHOOK_TOKEN },
        },
    });
    let cursor = "next+ /?=审批";
    let (addr, server, requests) = mock_server_with_requests(vec![
        ok_response(json!({"items": [trigger.clone()], "has_more": true, "page_token": cursor})),
        ok_response(json!({"items": [], "has_more": false, "page_token": ""})),
        ok_response(json!({"trigger": trigger})),
    ])
    .await;

    let client = client(addr, 1);
    let spark = client.spark();
    let option = user_option();
    let query = ListAutomationTriggersQuery::new(" app/:name ")
        .trigger_type(AutomationTriggerType::Webhook)
        .page_size(20);
    let first = spark.automation.list(&query, &option).await.unwrap();
    assert!(first.has_more);
    assert_eq!(first.page_token.as_deref(), Some(cursor));
    let second = spark
        .automation
        .list(&query.page_token(first.page_token.as_deref()), &option)
        .await
        .unwrap();
    assert!(second.items.is_empty());
    assert!(!second.has_more);
    let detail = spark
        .automation
        .get("app/:name", " route/?审批# ", &option)
        .await
        .unwrap();
    assert_eq!(first.items.as_slice(), std::slice::from_ref(&detail));
    assert_eq!(detail.description.as_deref(), Some("Inbound workflow"));
    assert_eq!(detail.status.as_deref(), Some("enabled"));
    let condition = detail.trigger_condition.as_ref().unwrap();
    assert_eq!(condition.token_enabled, Some(false));
    assert_eq!(condition.preview_url(), Some(PREVIEW_URL));
    assert_eq!(condition.runtime_url(), Some(RUNTIME_URL));
    assert_eq!(
        condition.white_ip_list.as_deref().unwrap(),
        ["192.0.2.0/24"]
    );
    check_no_credentials(&format!("{first:?} {detail:?}"));
    let serialized = serde_json::to_string(&(first, detail)).unwrap();
    check_no_credentials(&serialized);
    assert!(!serialized.contains("token_value"));
    assert!(serialized.contains(r#""token_enabled":false"#));
    check_logs(addr, 3);

    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    for (index, request) in requests[..2].iter().enumerate() {
        let first_line = request.lines().next().unwrap();
        let mut parts = first_line.split_whitespace();
        assert_eq!(parts.next(), Some("GET"));
        let url = url::Url::parse(&format!("http://localhost{}", parts.next().unwrap())).unwrap();
        assert_eq!(
            url.path(),
            "/gateway/open-apis/spark/v1/apps/app%2F%3Aname/triggers"
        );
        let mut expected = BTreeMap::from([("trigger_type", "webhook"), ("page_size", "20")]);
        if index == 1 {
            expected.insert("page_token", cursor);
        }
        let query: BTreeMap<_, _> = url.query_pairs().collect();
        assert_eq!(
            query,
            expected
                .into_iter()
                .map(|(key, value)| (key.into(), value.into()))
                .collect()
        );
    }
    assert!(requests[2].starts_with(
        "GET /gateway/open-apis/spark/v1/apps/app%2F%3Aname/triggers/route%2F%3F%E5%AE%A1%E6%89%B9%23 "
    ));
    for request in requests.iter() {
        assert!(
            request
                .to_ascii_lowercase()
                .contains("authorization: bearer spark-user\r\n")
        );
    }
    server.abort();
}

#[tokio::test]
async fn list_accepts_the_alternate_cursor_and_prefers_the_primary_cursor() {
    let cursor = "next+/=审批";
    let (addr, server, _) = mock_server_with_requests(vec![
        ok_response(json!({"items": [], "has_more": true, "next_page_token": cursor})),
        ok_response(json!({"items": [], "has_more": true, "page_token": "", "next_page_token": cursor})),
        ok_response(json!({"items": [], "has_more": true, "page_token": "primary", "next_page_token": cursor})),
        ok_response(json!({"items": [], "has_more": false, "page_token": "", "next_page_token": ""})),
    ])
    .await;
    let client = client(addr, 1);
    let spark = client.spark();
    let option = user_option();
    let query = ListAutomationTriggersQuery::new("app_x");

    for (has_more, expected) in [
        (true, Some(cursor)),
        (true, Some(cursor)),
        (true, Some("primary")),
        (false, None),
    ] {
        let page = spark.automation.list(&query, &option).await.unwrap();
        assert_eq!(page.has_more, has_more);
        assert_eq!(page.page_token.as_deref(), expected);
    }
    server.abort();
}

#[tokio::test]
async fn reads_other_condition_types_and_preserves_unknown_trigger_types() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        ok_response(json!({"items": [
            {"name": "tick", "trigger_type": "cron", "trigger_condition": {"cron": "0 9 * * *", "timezone": "Asia/Shanghai"}},
            {"name": "change", "trigger_type": "record_change", "trigger_condition": {"event": "UPDATE", "table": "orders", "fields": ["state"]}},
            {"name": "approval", "trigger_type": "feishu_approval", "trigger_condition": {"event_type": "approval_instance", "status": ["APPROVED"], "approval_code": "definition"}},
            {"name": "new", "trigger_type": "future_type", "status": "future_status", "trigger_condition": null},
        ]})),
        ok_response(json!({"items": null})),
        ok_response(json!({})),
    ])
    .await;
    let client = client(addr, 1);
    let spark = client.spark();
    let option = user_option();
    let query = ListAutomationTriggersQuery::new("app_x");
    let page = spark.automation.list(&query, &option).await.unwrap();
    let cron = page.items[0].trigger_condition.as_ref().unwrap();
    assert_eq!(cron.cron.as_deref(), Some("0 9 * * *"));
    assert_eq!(cron.timezone.as_deref(), Some("Asia/Shanghai"));
    let change = page.items[1].trigger_condition.as_ref().unwrap();
    assert_eq!(change.event.as_deref(), Some("UPDATE"));
    assert_eq!(change.table.as_deref(), Some("orders"));
    assert_eq!(change.fields.as_deref().unwrap(), ["state"]);
    let approval = page.items[2].trigger_condition.as_ref().unwrap();
    assert_eq!(approval.event_type.as_deref(), Some("approval_instance"));
    assert_eq!(approval.approval_statuses.as_deref().unwrap(), ["APPROVED"]);
    assert_eq!(approval.approval_code.as_deref(), Some("definition"));
    assert_eq!(page.items[3].trigger_type, "future_type");
    assert_eq!(page.items[3].status.as_deref(), Some("future_status"));
    assert!(page.items[3].trigger_condition.is_none());
    let empty = spark.automation.list(&query, &option).await.unwrap();
    assert!(empty.items.is_empty());
    assert!(!empty.has_more);
    assert!(empty.page_token.is_none());
    let error = spark
        .automation
        .get("app_x", "missing", &option)
        .await
        .unwrap_err();
    assert!(
        error.to_string().contains("missing data.trigger"),
        "{error}"
    );
    let requests = requests.lock().unwrap();
    assert!(requests[..2].iter().all(|request| {
        request.starts_with("GET /gateway/open-apis/spark/v1/apps/app_x/triggers ")
    }));
    server.abort();
}

#[tokio::test]
async fn rejects_missing_user_tokens_and_invalid_request_parameters_before_sending() {
    let (addr, server, requests) = mock_server_with_requests(vec![http_response(200, "{}")]).await;
    let client = client(addr, 1);
    let spark = client.spark();
    let query = ListAutomationTriggersQuery::new("app_x");
    for token in [None, Some(""), Some(" ")] {
        let option = RequestOption {
            tenant_access_token: Some("wrong-token".into()),
            user_access_token: token.map(str::to_owned),
            ..Default::default()
        };
        assert!(matches!(
            spark.automation.list(&query, &option).await,
            Err(LarkError::IllegalParam(_))
        ));
        assert!(matches!(
            spark.automation.get("app_x", "name", &option).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    let option = user_option();
    for input in ["", " ", ".", ".."] {
        assert!(matches!(
            spark
                .automation
                .list(&ListAutomationTriggersQuery::new(input), &option)
                .await,
            Err(LarkError::IllegalParam(_))
        ));
        assert!(matches!(
            spark.automation.get("app_x", input, &option).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    for size in [-1, 0, 101] {
        assert!(matches!(
            spark.automation.list(&query.page_size(size), &option).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

#[tokio::test]
async fn keeps_safe_platform_http_and_gateway_diagnostics() {
    let private_body = format!("{WEBHOOK_TOKEN} {RUNTIME_URL}");
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response_with_headers(403, "Content-Type: application/json\r\nX-Request-Id: denied\r\n", &json!({"code": 99991672, "msg": private_body, "error": {"details": [private_body]}}).to_string()),
        http_response_with_headers(401, "Content-Type: application/json\r\nX-Tt-Logid: \r\nX-Request-Id: token-error\r\n", &json!({"code": 99991671, "msg": private_body, "error": {"message": private_body}}).to_string()),
        http_response_with_headers(502, "Content-Type: text/plain\r\nX-Tt-Logid: bad-gateway\r\n", &private_body),
        http_response_with_headers(429, "Content-Type: application/json\r\nX-Request-Id:\r\nRequest-Id: rate-gateway-id\r\n", &json!({"code": 42901, "msg": private_body}).to_string()),
        http_response_with_headers(504, "Content-Type: application/json\r\nX-Request-Id: \r\nRequest-Id: timeout-gateway-id\r\nX-Tt-Logid: timeout-log-id\r\n", &json!({"code": 50401, "msg": private_body}).to_string()),
        format!("HTTP/1.1 502 Bad Gateway\r\nConnection: close\r\nContent-Type: text/plain\r\nX-Request-Id: truncated\r\nContent-Length: {}\r\n\r\n{private_body}", private_body.len() + 100),
    ])
    .await;
    let client = client(addr, 1);
    let spark = client.spark();
    let option = user_option();
    let mut errors = Vec::new();
    for _ in 0..6 {
        errors.push(
            spark
                .automation
                .get("app_x", "name", &option)
                .await
                .unwrap_err(),
        );
    }
    assert!(
        matches!(&errors[0], LarkError::Api(error) if error.code == 99991672
        && error.msg.contains("HTTP 403")
        && error.error.as_ref().and_then(|info| info.log_id.as_deref()) == Some("denied"))
    );
    assert!(
        matches!(&errors[1], LarkError::Api(error) if error.code == 99991671
        && error.msg.contains("HTTP 401")
        && error.error.as_ref().and_then(|info| info.log_id.as_deref()) == Some("token-error"))
    );
    assert!(
        matches!(&errors[2], LarkError::Http(_) if errors[2].to_string().contains("HTTP 502")
        && errors[2].to_string().contains("bad-gateway"))
    );
    assert!(
        matches!(&errors[3], LarkError::RateLimited(msg) if msg.contains("42901") && msg.contains("(request ID: rate-gateway-id)"))
    );
    assert!(
        matches!(&errors[4], LarkError::ServerTimeout(msg) if msg.contains("50401")
            && msg.contains("(request ID: timeout-gateway-id)") && msg.contains("(log ID: timeout-log-id)"))
    );
    assert!(
        matches!(&errors[5], LarkError::Http(_) if errors[5].to_string().contains("HTTP 502")
        && errors[5].to_string().contains("truncated"))
    );
    for error in errors {
        check_no_credentials(&format!("{error:?} {error}"));
    }
    check_logs(addr, 3);
    assert_eq!(requests.lock().unwrap().len(), 6);
    server.abort();
}
