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

fn client(addr: SocketAddr, max_attempts: u32) -> LarkClient {
    logs();
    LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}/gateway"))
        .max_attempts(max_attempts)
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
    let url = format!("url=http://{addr}/open-apis/spark/v1/apps/:app_id/triggers");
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
        matches!(
            error,
            LarkError::MissingResponseField {
                field: "data.trigger",
                ..
            }
        ),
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
        matches!(&errors[2], LarkError::Transport(_) if errors[2].to_string().contains("HTTP 502")
        && errors[2].to_string().contains("bad-gateway"))
    );
    assert!(
        errors[3].status() == Some(429)
            && errors[3].api_code() == Some(42901)
            && matches!(errors[3].transport(), Some(larksuite_oapi_sdk_rs::TransportError::Status {request_id, ..}) if request_id.as_deref() == Some("rate-gateway-id"))
    );
    assert!(
        errors[4].status() == Some(504)
            && errors[4].api_code() == Some(50401)
            && matches!(errors[4].transport(), Some(larksuite_oapi_sdk_rs::TransportError::Status {request_id, ..}) if request_id.as_deref() == Some("timeout-gateway-id"))
            && errors[4].log_id() == Some("timeout-log-id")
    );
    assert!(
        matches!(&errors[5], LarkError::Transport(_) if errors[5].to_string().contains("HTTP 502")
        && errors[5].to_string().contains("truncated"))
    );
    for error in errors {
        check_no_credentials(&format!("{error:?} {error}"));
    }
    check_logs(addr, 3);
    assert_eq!(requests.lock().unwrap().len(), 6);
    server.abort();
}

mod writes {
    use larksuite_oapi_sdk_rs::service::spark::{
        AutomationApprovalEvent as Approval, AutomationCondition as Condition,
        AutomationRecordEvent as Record, AutomationWebhookEnvironment as Environment,
        CreateAutomationTriggerRequest as Create, ListAutomationTriggersQuery,
        UpdateAutomationTriggerRequest as Update,
    };
    use larksuite_oapi_sdk_rs::{
        AccessTokenType, ApiReq, LarkClient, LarkError, ReqBody, RequestOption,
    };
    use serde_json::json;

    use super::{
        PREVIEW_URL, RUNTIME_URL, WEBHOOK_TOKEN, check_logs, check_no_credentials, client, logs,
        ok_response, user_option,
    };
    use crate::common::{
        check, http_response, http_response_with_headers, mock_server_with_requests,
    };

    const USER: &str = "spark-user";
    const APP: &str = " private-app/%中 ";
    const NAME: &str = " private-hook/%中 ";
    const BASE: &str = "/gateway/open-apis/spark/v1/apps/private-app%2F%25%E4%B8%AD/triggers";
    const ITEM: &str = "/gateway/open-apis/spark/v1/apps/private-app%2F%25%E4%B8%AD/triggers/private-hook%2F%25%E4%B8%AD";

    #[tokio::test]
    async fn create_derives_the_type_and_sends_one_condition_with_optional_initial_status() {
        let (addr, server, requests) = mock_server_with_requests(vec![
            ok_response(
                json!({"trigger":{"name":"daily","trigger_type":"cron","status":"disabled"}}),
            ),
            ok_response(json!({"name":"changed","trigger_type":"record_change"})),
            ok_response(
                json!({"trigger":{"name":"inbound","trigger_type":"webhook","trigger_condition":{
                    "token_value":WEBHOOK_TOKEN,"preview_url":PREVIEW_URL,"runtime_url":RUNTIME_URL
                }}}),
            ),
            ok_response(json!({"name":"approved","status":"disabled"})),
        ])
        .await;
        let sdk = client(addr, 2);
        let automation = sdk.spark().automation;
        let opt = user_option();
        let daily = Create::new(
            APP,
            " daily ",
            Condition::cron("0 9 * * *", "Asia/Shanghai").unwrap(),
        )
        .description(" daily report ");
        let result = automation.create(&daily, &opt).await.unwrap();
        assert_eq!(result.status.as_deref(), Some("disabled"));
        assert_eq!(result.trigger_type.as_deref(), Some("cron"));
        let changed = Create::new(
            APP,
            "changed",
            Condition::record_change(" orders ", Record::Upsert, &["state"]).unwrap(),
        )
        .enabled(true);
        assert_eq!(
            automation.create(&changed, &opt).await.unwrap().name,
            "changed"
        );
        let hook = Create::new(APP, "inbound", Condition::webhook(&[]).unwrap()).enabled(false);
        let result = automation.create(&hook, &opt).await.unwrap();
        let condition = result.trigger_condition.as_ref().unwrap();
        assert_eq!(condition.preview_url(), Some(PREVIEW_URL));
        assert_eq!(condition.runtime_url(), Some(RUNTIME_URL));
        check_no_credentials(&format!("{result:?} {}", json!(result)));
        let approval = Create::new(
            APP,
            "approved",
            Condition::feishu_approval(Approval::Instance, &["approved", " canceled "], None)
                .unwrap(),
        );
        assert!(
            automation
                .create(&approval, &opt)
                .await
                .unwrap()
                .trigger_type
                .is_none()
        );
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 4);
        for (req,body) in requests.iter().zip([
            json!({"name":"daily","description":"daily report","trigger_type":"cron","cron_condition":{"cron":"0 9 * * *","timezone":"Asia/Shanghai"}}),
            json!({"name":"changed","status":"enabled","trigger_type":"record_change","record_change_condition":{"table":"orders","event":"UPSERT","fields":["state"]}}),
            json!({"name":"inbound","status":"disabled","trigger_type":"webhook","webhook_condition":{"white_ip_list":[]}}),
            json!({"name":"approved","trigger_type":"feishu_approval","feishu_approval_condition":{"event_type":"approval_instance","status":["APPROVED","CANCELED"]}}),
        ]) {
            check(req,&format!("POST {BASE}"),USER,Some(body));
        }
        check_logs(addr, 4);
        server.abort();
    }

    #[tokio::test]
    async fn updates_omit_unset_fields_and_status_changes_patch_the_named_trigger() {
        let mut replies = vec![ok_response(json!({"name":"t"})); 4];
        replies.extend([
            ok_response(
                json!({"trigger":{"name":"t","trigger_type":"webhook","trigger_condition":{
                    "token_value":WEBHOOK_TOKEN, "runtime_url":RUNTIME_URL
                }}}),
            ),
            ok_response(json!({"success":true})),
            ok_response(json!({"success":false})),
        ]);
        let (addr, server, requests) = mock_server_with_requests(replies).await;
        let sdk = client(addr, 2);
        let automation = sdk.spark().automation;
        let opt = user_option();
        let desc = "文".repeat(50);
        for update in [
            Update::new(APP, NAME).description(&desc),
            Update::new(APP, NAME).condition(Condition::cron("*/30 * * * *", "UTC").unwrap()),
            Update::new(APP, NAME)
                .condition(Condition::record_change("orders", Record::Insert, &[]).unwrap()),
            Update::new(APP, NAME).description("task").condition(
                Condition::feishu_approval(Approval::Task, &["done"], Some("approval")).unwrap(),
            ),
            Update::new(APP, NAME).condition(
                Condition::webhook(&[" 192.0.2.0/24 ", "2001:db8::1", "2001:db8::/32"]).unwrap(),
            ),
        ] {
            let result = automation.update(&update, &opt).await.unwrap();
            assert_eq!(result.name, "t");
            check_no_credentials(&format!("{result:?} {}", json!(result)));
        }
        assert!(automation.enable(APP, NAME, &opt).await.unwrap());
        assert!(!automation.disable(APP, NAME, &opt).await.unwrap());
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 7);
        for (req,body) in requests.iter().zip([
            json!({"description":desc}),
            json!({"cron_condition":{"cron":"*/30 * * * *","timezone":"UTC"}}),
            json!({"record_change_condition":{"table":"orders","event":"INSERT"}}),
            json!({"description":"task","feishu_approval_condition":{"event_type":"approval_task","status":["DONE"],"approval_code":"approval"}}),
            json!({"webhook_condition":{"white_ip_list":["192.0.2.0/24","2001:db8::1","2001:db8::/32"]}}),
        ]) {
            check(req,&format!("PUT {ITEM}"),USER,Some(body));
        }
        check(
            &requests[5],
            &format!("PATCH {ITEM}"),
            USER,
            Some(json!({"status":"enabled"})),
        );
        check(
            &requests[6],
            &format!("PATCH {ITEM}"),
            USER,
            Some(json!({"status":"disabled"})),
        );
        check_logs(addr, 7);
        server.abort();
    }

    #[tokio::test]
    async fn webhook_operations_select_the_requested_environment_and_never_log_issued_credentials()
    {
        let (addr, server, requests) = mock_server_with_requests(vec![
            ok_response(json!({"token_value":WEBHOOK_TOKEN,"token":"fallback"})),
            ok_response(json!({"token_value":"","token":WEBHOOK_TOKEN})),
            ok_response(json!({"token_enabled":false,"token_value":WEBHOOK_TOKEN})),
            ok_response(
                json!({"preview_url":PREVIEW_URL,"runtime_url":RUNTIME_URL,"url":"fallback"}),
            ),
            ok_response(json!({"preview_url":PREVIEW_URL,"runtime_url":RUNTIME_URL})),
            ok_response(json!({"url":RUNTIME_URL})),
        ])
        .await;
        let sdk = client(addr, 2);
        let automation = sdk.spark().automation;
        let opt = user_option();
        for issued in [
            automation
                .enable_webhook_token(APP, NAME, &opt)
                .await
                .unwrap(),
            automation
                .reset_webhook_token(APP, NAME, &opt)
                .await
                .unwrap(),
        ] {
            assert_eq!(issued.token(), WEBHOOK_TOKEN);
            check_no_credentials(&format!("{issued:?} {}", json!(issued)));
        }
        automation
            .disable_webhook_token(APP, NAME, &opt)
            .await
            .unwrap();
        for (env, url) in [
            (Environment::Preview, PREVIEW_URL),
            (Environment::Runtime, RUNTIME_URL),
            (Environment::Runtime, RUNTIME_URL),
        ] {
            let issued = automation
                .reset_webhook_url(APP, NAME, env, &opt)
                .await
                .unwrap();
            assert_eq!(issued.environment, env);
            assert_eq!(issued.url(), url);
            check_no_credentials(&format!("{issued:?} {}", json!(issued)));
        }
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 6);
        let status = format!("PATCH {ITEM}/webhook/token/status");
        check(
            &requests[0],
            &status,
            USER,
            Some(json!({"token_type":"bearerToken","status":"enabled"})),
        );
        check(
            &requests[1],
            &format!("POST {ITEM}/webhook/token/reset"),
            USER,
            Some(json!({"token_type":"bearerToken"})),
        );
        check(
            &requests[2],
            &status,
            USER,
            Some(json!({"token_type":"bearerToken","status":"disabled"})),
        );
        for (req, env) in requests[3..].iter().zip(["preview", "runtime", "runtime"]) {
            check(
                req,
                &format!("POST {ITEM}/webhook/url/reset"),
                USER,
                Some(json!({"app_env":env})),
            );
        }
        check_logs(addr, 6);
        let bytes = logs().0.lock().unwrap();
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("/triggers/:name/webhook/url/reset"));
        assert!(!text.contains("private-app") && !text.contains("private-hook"));
        server.abort();
    }

    #[test]
    fn invalid_schedules_networks_and_event_status_combinations_are_rejected() {
        for minute in [
            "*", "0/10", "1-59/10", "5,10", "0,31", "1,1", "0,30,59", "*/45", "*/29", "60",
        ] {
            assert!(Condition::cron(&format!("{minute} * * * *"), "UTC").is_err());
        }
        for minute in ["0", "59", "*/30", "0,30", "59,29"] {
            assert!(Condition::cron(&format!("{minute} 9 * * *"), "UTC").is_ok());
        }
        assert!(Condition::cron("0 9 * *", "UTC").is_err());
        assert!(Condition::cron("0 9 * * *", " ").is_err());
        for bad in [
            " ",
            "x",
            "10.0.0.256",
            "192.0.2.1/33",
            "192.0.2.1/",
            "::/129",
            "::/+1",
        ] {
            assert!(Condition::webhook(&[bad]).is_err());
        }
        assert!(Condition::record_change(" ", Record::Update, &[]).is_err());
        assert!(Condition::record_change("table", Record::Update, &[" "]).is_err());
        for (event, statuses) in [
            (Approval::Instance, &["DONE"][..]),
            (Approval::Task, &["DELETED"]),
            (Approval::Task, &["APPROVED", "CANCELED"]),
            (Approval::Instance, &[]),
        ] {
            assert!(Condition::feishu_approval(event, statuses, None).is_err());
        }
        assert!(Condition::feishu_approval(Approval::Task, &["TRANSFERRED"], Some(" ")).is_err());
        assert!(
            Condition::feishu_approval(Approval::Task, &["TRANSFERRED", "ROLLBACK"], None).is_ok()
        );
    }

    #[tokio::test]
    async fn writes_validate_user_identity_and_the_entire_request_before_io() {
        let (addr, server, requests) =
            mock_server_with_requests(vec![ok_response(json!({}))]).await;
        let sdk = client(addr, 2);
        let mut headers = http::HeaderMap::new();
        headers.insert("Authorization", "Bearer override".parse().unwrap());
        let overridden = LarkClient::builder("app", "secret")
            .base_url(format!("http://{addr}"))
            .default_headers(headers.clone())
            .build()
            .unwrap();
        let create = Create::new(APP, NAME, Condition::webhook(&[]).unwrap());
        let update = Update::new(APP, NAME).description("changed");
        for (sdk, opt) in [
            (&sdk, RequestOption::default()),
            (
                &sdk,
                RequestOption {
                    tenant_access_token: Some("tenant".into()),
                    ..Default::default()
                },
            ),
            (
                &sdk,
                RequestOption {
                    user_access_token: Some(" ".into()),
                    ..user_option()
                },
            ),
            (
                &sdk,
                RequestOption {
                    headers: Some(headers),
                    ..user_option()
                },
            ),
            (
                &sdk,
                RequestOption {
                    file_download: true,
                    ..user_option()
                },
            ),
            (&overridden, user_option()),
        ] {
            let api = sdk.spark().automation;
            for error in [
                api.list(&ListAutomationTriggersQuery::new(APP), &opt)
                    .await
                    .unwrap_err(),
                api.get(APP, NAME, &opt).await.unwrap_err(),
                api.create(&create, &opt).await.unwrap_err(),
                api.update(&update, &opt).await.unwrap_err(),
                api.enable(APP, NAME, &opt).await.unwrap_err(),
                api.disable(APP, NAME, &opt).await.unwrap_err(),
                api.enable_webhook_token(APP, NAME, &opt).await.unwrap_err(),
                api.disable_webhook_token(APP, NAME, &opt)
                    .await
                    .unwrap_err(),
                api.reset_webhook_token(APP, NAME, &opt).await.unwrap_err(),
                api.reset_webhook_url(APP, NAME, Environment::Preview, &opt)
                    .await
                    .unwrap_err(),
            ] {
                assert!(matches!(error, LarkError::IllegalParam(_)));
            }
        }
        let api = sdk.spark().automation;
        let opt = user_option();
        for id in [" ", ".", ".."] {
            assert!(api.reset_webhook_token(id, NAME, &opt).await.is_err());
            assert!(
                api.reset_webhook_url(APP, id, Environment::Runtime, &opt)
                    .await
                    .is_err()
            );
            assert!(api.enable(APP, id, &opt).await.is_err());
        }
        let long_name = "名".repeat(101);
        let long_desc = "文".repeat(51);
        assert!(
            api.create(
                &Create::new(APP, &long_name, Condition::webhook(&[]).unwrap()),
                &opt
            )
            .await
            .is_err()
        );
        for update in [
            Update::new(APP, NAME),
            Update::new(APP, NAME).description(&long_desc),
            Update::new(APP, NAME).description(" "),
        ] {
            assert!(matches!(
                api.update(&update, &opt).await,
                Err(LarkError::IllegalParam(_))
            ));
        }
        assert!(requests.lock().unwrap().is_empty());
        server.abort();
    }

    #[tokio::test]
    async fn missing_or_contradictory_results_never_yield_an_unusable_credential() {
        let (addr, server, requests) = mock_server_with_requests(vec![
            ok_response(json!({"token_value":"  "})),
            ok_response(json!({"token_value":{"secret":WEBHOOK_TOKEN}})),
            ok_response(json!({"token_enabled":true})),
            ok_response(json!({"runtime_url":RUNTIME_URL})),
            ok_response(json!({"trigger":{"name":" "}})),
            ok_response(json!({})),
        ])
        .await;
        let sdk = client(addr, 2);
        let api = sdk.spark().automation;
        let opt = user_option();
        for error in [
            api.enable_webhook_token(APP, NAME, &opt).await.unwrap_err(),
            api.reset_webhook_token(APP, NAME, &opt).await.unwrap_err(),
            api.disable_webhook_token(APP, NAME, &opt)
                .await
                .unwrap_err(),
            api.reset_webhook_url(APP, NAME, Environment::Preview, &opt)
                .await
                .unwrap_err(),
            api.update(&Update::new(APP, NAME).description("changed"), &opt)
                .await
                .unwrap_err(),
            api.enable(APP, NAME, &opt).await.unwrap_err(),
        ] {
            assert!(matches!(
                error,
                LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::InvalidResponse { .. })
                    | LarkError::MissingResponseField { .. }
                    | LarkError::InvalidResponseField { .. }
            ));
            check_no_credentials(&format!("{error:?} {error}"));
        }
        assert_eq!(requests.lock().unwrap().len(), 6);
        check_logs(addr, 6);
        server.abort();
    }

    #[tokio::test]
    async fn trigger_and_credential_writes_never_replay_or_follow_redirects() {
        let failures = [
            http_response_with_headers(
                504,
                "X-Request-Id: safe-timeout\r\n",
                &json!({"code":50401,"msg":WEBHOOK_TOKEN}).to_string(),
            ),
            http_response_with_headers(307, "Location: /redirected\r\n", ""),
            http_response(
                200,
                &json!({"code":99991663,"msg":RUNTIME_URL,"error":{"log_id":"safe-id"}})
                    .to_string(),
            ),
        ];
        let (addr, server, requests) =
            mock_server_with_requests(failures.into_iter().cycle().take(24).collect()).await;
        let sdk = client(addr, 2);
        let api = sdk.spark().automation;
        let opt = user_option();
        let create = Create::new(APP, NAME, Condition::webhook(&[]).unwrap());
        let update = Update::new(APP, NAME).description("new");
        for operation in 0..8 {
            for failure in 0..3 {
                let error = match operation {
                    0 => api.create(&create, &opt).await.unwrap_err(),
                    1 => api.update(&update, &opt).await.unwrap_err(),
                    2 => api.enable(APP, NAME, &opt).await.unwrap_err(),
                    3 => api.disable(APP, NAME, &opt).await.unwrap_err(),
                    4 => api.enable_webhook_token(APP, NAME, &opt).await.unwrap_err(),
                    5 => api
                        .disable_webhook_token(APP, NAME, &opt)
                        .await
                        .unwrap_err(),
                    6 => api.reset_webhook_token(APP, NAME, &opt).await.unwrap_err(),
                    _ => api
                        .reset_webhook_url(APP, NAME, Environment::Runtime, &opt)
                        .await
                        .unwrap_err(),
                };
                assert_eq!(requests.lock().unwrap().len(), operation * 3 + failure + 1);
                check_no_credentials(&format!("{error:?} {error}"));
                match failure {
                    0 => assert!(
                        error.status() == Some(504)
                            && error.api_code() == Some(50401)
                            && error.log_id() == Some("safe-timeout")
                    ),
                    1 => assert!(matches!(
                        error,
                        LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status {
                            status: 307,
                            ..
                        })
                    )),
                    _ => {
                        let LarkError::Api(e) = error else {
                            panic!("expected token rejection")
                        };
                        assert_eq!(e.code, 99991663);
                        assert_eq!(e.error.unwrap().log_id.as_deref(), Some("safe-id"));
                    }
                }
            }
        }
        server.abort();
    }

    #[tokio::test]
    async fn raw_trigger_diagnostics_redact_dot_segments_and_preserve_neighboring_routes() {
        let rejection = http_response(
            200,
            &json!({"code":40301,"msg":WEBHOOK_TOKEN,"error":{"log_id":"safe-id"}}).to_string(),
        );
        let mut responses = vec![rejection; 4];
        responses.push(http_response(200, r#"{"code":42,"msg":"ordinary error"}"#));
        let (addr, server, requests) = mock_server_with_requests(responses).await;
        let sdk = client(addr, 2);
        for (method, route) in [
            (http::Method::POST, "private-app/./triggers"),
            (http::Method::PUT, "private-app/triggers/private-hook"),
            (
                http::Method::PATCH,
                "private-app/triggers/private-hook/webhook/token/status",
            ),
            (
                http::Method::POST,
                "private-app/triggers/open-apis/extra/%2e%2e/webhook/token/reset",
            ),
        ] {
            let mut raw = ApiReq::new(method, format!("/open-apis/spark/v1/apps/{route}"));
            raw.body = Some(ReqBody::json(&json!({"description":"private-description"})).unwrap());
            let error = sdk
                .raw_request_typed_with_token::<serde_json::Value>(
                    raw,
                    AccessTokenType::User,
                    &user_option(),
                )
                .await
                .unwrap_err();
            check_no_credentials(&format!("{error:?} {error}"));
            let LarkError::Api(e) = error else {
                panic!("expected rejection")
            };
            assert_eq!(e.code, 40301);
            assert_eq!(e.error.unwrap().log_id.as_deref(), Some("safe-id"));
        }
        let neighbor = ApiReq::new(
            http::Method::POST,
            "/open-apis/spark/v1/apps/neighbor/triggers-history",
        );
        let error = sdk
            .raw_request_typed_with_token::<serde_json::Value>(
                neighbor,
                AccessTokenType::User,
                &user_option(),
            )
            .await
            .unwrap_err();
        assert!(matches!(error,LarkError::Api(e) if e.msg == "ordinary error"));
        assert_eq!(requests.lock().unwrap().len(), 5);
        let bytes = logs().0.lock().unwrap();
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("/neighbor/triggers-history"));
        assert!(text.contains("/triggers/:name/webhook/token/reset"));
        assert!(
            !text.contains("private-app")
                && !text.contains("private-hook")
                && !text.contains("private-description")
        );
        check_no_credentials(&text);
        server.abort();
    }
}
