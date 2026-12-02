mod common;

use std::collections::BTreeMap;
use std::io::{self, Write};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex, OnceLock};

use common::{http_response, http_response_with_headers, mock_server_with_requests};
use larksuite_oapi_sdk_rs::service::spark::v1::{
    CollaboratorIdentity, CollaboratorRole, CollaboratorType, ListCollaboratorsQuery,
};
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use serde_json::{Value, json};

const META_TOKEN: &str = "synthetic-private-meta-token";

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

fn client(addr: SocketAddr) -> LarkClient {
    logs();
    LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}/gateway"))
        .max_retries(1)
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
    assert!(!text.contains(META_TOKEN), "{text}");
}

fn ok_response(data: Value) -> String {
    http_response(200, &json!({"code": 0, "data": data}).to_string())
}

#[tokio::test]
async fn reads_use_user_auth_filters_and_typed_results() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        ok_response(json!({"items": [
            {"member_type": "chat", "chat_id": "oc_chat", "name": "Team", "role": "full_access", "meta_token": META_TOKEN}
        ], "app": {"meta_token": META_TOKEN}})),
        ok_response(json!({"items": [
            {"member_type": "user", "user_open_id": "ou_user", "role": "view"},
            {"member_type": "department", "department_id": "od-dept", "role": "edit"},
            {"member_type": "chat", "chat_id": "oc_chat", "role": "full_access"}
        ]})),
        ok_response(json!({"settings": {
            "external_access": "enabled", "external_invite": "enabled", "link_share": "tenant-readable",
            "manage_collaborators_by": "full-access", "comment_by": "viewer",
            "copy_download_by": "editor", "meta_token": META_TOKEN
        }})),
    ])
    .await;
    let client = client(addr);
    let spark = client.spark();
    let option = user_option();
    let app_id = "app_/报告";
    let list = spark
        .collaborator
        .list(
            &ListCollaboratorsQuery::new(app_id)
                .role(CollaboratorRole::FullAccess)
                .member_type(CollaboratorType::Chat),
            &option,
        )
        .await
        .unwrap();
    assert_eq!(
        serde_json::to_value(list).unwrap(),
        json!([{"member_type": "chat", "member_id": "oc_chat", "name": "Team", "role": "full_access"}])
    );
    let list = spark
        .collaborator
        .list(&ListCollaboratorsQuery::new(app_id), &option)
        .await
        .unwrap();
    assert_eq!(
        list.into_iter()
            .map(|item| item.identity)
            .collect::<Vec<_>>(),
        vec![
            CollaboratorIdentity::User("ou_user".into()),
            CollaboratorIdentity::Department("od-dept".into()),
            CollaboratorIdentity::Chat("oc_chat".into()),
        ]
    );
    let policy = spark
        .collaborator
        .get_settings(app_id, &option)
        .await
        .unwrap();
    assert_eq!(
        serde_json::to_value(policy).unwrap(),
        json!({
            "external_access": "enabled", "external_invite": "enabled", "link_share": "tenant-readable",
            "manage_collaborators_by": "full-access", "comment_by": "viewer", "copy_download_by": "editor"
        })
    );
    check_logs(addr, 3);

    let requests = requests.lock().unwrap();
    let base = "/gateway/open-apis/spark/v1/apps/app_%2F%E6%8A%A5%E5%91%8A";
    let filtered = requests[0].split_whitespace().nth(1).unwrap();
    let url = url::Url::parse(&format!("http://localhost{filtered}")).unwrap();
    assert_eq!(url.path(), format!("{base}/members"));
    assert_eq!(
        url.query_pairs().into_owned().collect::<BTreeMap<_, _>>(),
        BTreeMap::from([
            ("member_type".into(), "chat".into()),
            ("role".into(), "full_access".into())
        ])
    );
    assert!(requests[1].starts_with(&format!("GET {base}/members ")));
    assert!(requests[2].starts_with(&format!("GET {base}/member-settings ")));
    assert_eq!(requests.len(), 3);
    for request in requests.iter() {
        assert!(request.starts_with("GET "));
        assert!(
            request
                .to_ascii_lowercase()
                .contains("authorization: bearer spark-user\r\n")
        );
        assert_eq!(request.split_once("\r\n\r\n").unwrap().1, "");
    }
    server.abort();
}

#[tokio::test]
async fn requires_user_token_and_valid_app_segment_before_sending() {
    let (addr, server, requests) = mock_server_with_requests(vec![http_response(200, "{}")]).await;
    let client = client(addr);
    let spark = client.spark();
    let tenant = RequestOption {
        tenant_access_token: Some("tenant".into()),
        ..Default::default()
    };
    let user = user_option();
    for (app_id, option) in [("app_x", &tenant), (" ", &user), ("..", &user)] {
        assert!(matches!(
            spark
                .collaborator
                .list(&ListCollaboratorsQuery::new(app_id), option)
                .await,
            Err(LarkError::IllegalParam(_))
        ));
        assert!(matches!(
            spark.collaborator.get_settings(app_id, option).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

#[tokio::test]
async fn distinguishes_empty_results_from_invalid_payloads() {
    let (addr, server, _) = mock_server_with_requests(vec![
        ok_response(json!({"items": []})),
        ok_response(json!({})),
        ok_response(json!({"items": null})),
        ok_response(json!({"items": [{"member_type": "user", "chat_id": "oc_wrong", "role": "view"}]})),
        ok_response(json!({"items": [{"member_type": "user", "user_open_id": "ou_ok", "chat_id": "oc_extra", "role": "view"}]})),
        ok_response(json!({"items": [{"member_type": "department", "department_id": "1234", "role": "edit"}]})),
        ok_response(json!({"settings": {"external_invite": "disabled"}})),
        ok_response(json!({})),
        ok_response(json!({"settings": {"link_share": META_TOKEN}})),
    ])
    .await;
    let client = client(addr);
    let spark = client.spark();
    let option = user_option();
    let query = ListCollaboratorsQuery::new("app_x");
    assert!(
        spark
            .collaborator
            .list(&query, &option)
            .await
            .unwrap()
            .is_empty()
    );
    for expected in [
        "missing data.items",
        "missing data.items",
        "invalid collaborator identity",
        "invalid collaborator identity",
        "invalid collaborator identity",
    ] {
        let error = spark.collaborator.list(&query, &option).await.unwrap_err();
        assert!(error.to_string().contains(expected), "{error}");
    }
    let policy = spark
        .collaborator
        .get_settings("app_x", &option)
        .await
        .unwrap();
    assert_eq!(policy.external_invite.as_deref(), Some("disabled"));
    assert_eq!(policy.comment_by, None);
    for expected in ["missing data.settings", "invalid collaborator policy"] {
        let error = spark
            .collaborator
            .get_settings("app_x", &option)
            .await
            .unwrap_err();
        assert!(error.to_string().contains(expected), "{error}");
        assert!(!format!("{error:?} {error}").contains(META_TOKEN));
    }
    check_logs(addr, 9);
    server.abort();
}

#[tokio::test]
async fn errors_retain_diagnostics_without_exposing_bodies() {
    let (addr, server, _) = mock_server_with_requests(vec![
        http_response_with_headers(
            403,
            "Content-Type: application/json\r\nX-Request-Id: rejected-id\r\n",
            &json!({"code": 3340005, "msg": META_TOKEN, "error": {"message": META_TOKEN}})
                .to_string(),
        ),
        http_response_with_headers(
            401,
            "Content-Type: application/json\r\nX-Tt-Logid: expired-id\r\n",
            &json!({"code": 99991671, "msg": META_TOKEN, "error": {"message": META_TOKEN}})
                .to_string(),
        ),
        http_response_with_headers(
            502,
            "Content-Type: text/plain\r\nX-Request-Id: plain-id\r\n",
            META_TOKEN,
        ),
        http_response_with_headers(
            429,
            "Content-Type: application/json\r\nX-Request-Id: rate-id\r\n",
            &json!({"code": 42901, "msg": META_TOKEN}).to_string(),
        ),
        http_response_with_headers(
            504,
            "Content-Type: application/json\r\nX-Tt-Logid: timeout-id\r\n",
            &json!({"code": 50401, "msg": META_TOKEN}).to_string(),
        ),
    ])
    .await;
    let client = client(addr);
    let spark = client.spark();
    let option = user_option();
    let mut errors = Vec::new();
    for _ in 0..5 {
        errors.push(
            spark
                .collaborator
                .get_settings("app_x", &option)
                .await
                .unwrap_err(),
        );
    }
    assert!(matches!(&errors[0], LarkError::Api(error) if error.code == 3340005));
    assert!(matches!(&errors[1], LarkError::Api(error) if error.code == 99991671));
    assert!(matches!(&errors[3], LarkError::RateLimited(message) if message.contains("42901")));
    assert!(matches!(&errors[4], LarkError::ServerTimeout(message) if message.contains("50401")));
    for (error, (status, id)) in errors.iter().zip([
        ("403", "rejected-id"),
        ("401", "expired-id"),
        ("502", "plain-id"),
        ("429", "rate-id"),
        ("504", "timeout-id"),
    ]) {
        let display = error.to_string();
        assert!(display.contains(status) && display.contains(id), "{error}");
        assert!(!format!("{error:?} {error}").contains(META_TOKEN));
    }
    check_logs(addr, 3);
    server.abort();
}
