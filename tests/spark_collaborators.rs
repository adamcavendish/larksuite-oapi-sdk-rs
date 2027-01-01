mod common;

use std::collections::BTreeMap;
use std::io::{self, Write};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use common::{http_response, http_response_with_headers, mock_server_with_requests, read_request};
use larksuite_oapi_sdk_rs::service::spark::v1::{
    CollaboratorCommentBy, CollaboratorExternalAccess, CollaboratorIdentity, CollaboratorManageBy,
    CollaboratorRole, CollaboratorSettingField, CollaboratorSettingsPatch, CollaboratorType,
    ListCollaboratorsQuery,
};
use larksuite_oapi_sdk_rs::{
    AccessTokenType, ApiReq, LarkClient, LarkError, ReqBody, RequestOption,
};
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
        .max_attempts(1)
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
    for missing in [true, true, false, false, false] {
        let error = spark.collaborator.list(&query, &option).await.unwrap_err();
        if missing {
            assert!(matches!(
                error,
                LarkError::MissingResponseField {
                    field: "data.items",
                    ..
                }
            ));
        } else {
            assert!(matches!(
                error,
                LarkError::InvalidResponseField {
                    field: "data.member",
                    ..
                }
            ));
        }
    }
    let policy = spark
        .collaborator
        .get_settings("app_x", &option)
        .await
        .unwrap();
    assert_eq!(policy.external_invite.as_deref(), Some("disabled"));
    assert_eq!(policy.comment_by, None);
    for missing in [true, false] {
        let error = spark
            .collaborator
            .get_settings("app_x", &option)
            .await
            .unwrap_err();
        if missing {
            assert!(matches!(
                error,
                LarkError::MissingResponseField {
                    field: "data.settings",
                    ..
                }
            ));
        } else {
            assert!(matches!(
                error,
                LarkError::InvalidResponseField {
                    field: "data.settings",
                    ..
                }
            ));
        }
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
    assert!(errors[3].status() == Some(429) && errors[3].api_code() == Some(42901));
    assert!(errors[4].status() == Some(504) && errors[4].api_code() == Some(50401));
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

#[tokio::test]
async fn writes_match_cli_requests_and_return_typed_results() {
    let user = json!({"member_type": "user", "user_open_id": "ou_user", "role": "view", "meta_token": META_TOKEN});
    let chat = json!({"member_type": "chat", "chat_id": "oc_chat", "role": "edit"});
    let department = json!({"member_type": "department", "department_id": "od-dept", "role": "full_access", "meta_token": META_TOKEN});
    let (addr, server, requests) = mock_server_with_requests(vec![
        ok_response(json!({"member": user, "changed": true})),
        ok_response(json!({"member": user, "changed": false})),
        ok_response(json!({"member": chat, "before_role": "view", "after_role": "edit", "changed": true})),
        ok_response(json!({"member": department, "changed": true, "app": {"meta_token": META_TOKEN}})),
        ok_response(json!({
            "changed": true,
            "settings": {"external_access": "enabled", "external_invite": "enabled", "comment_by": "editor", "copy_download_by": "viewer", "meta_token": META_TOKEN},
            "changes": [
                {"field": "external_invite", "before": "disabled", "after": "enabled", "meta_token": META_TOKEN},
                {"field": "comment_by", "after": "editor"}
            ]
        })),
    ])
    .await;
    let client = client(addr);
    let spark = client.spark();
    let resource = &spark.collaborator;
    let option = user_option();
    let app = "app_报告";
    let user = CollaboratorIdentity::User("ou_user".into());
    let chat = CollaboratorIdentity::Chat("oc_chat".into());
    let department = CollaboratorIdentity::Department("od-dept".into());

    let added = resource
        .add(app, &user, CollaboratorRole::View, Some(false), &option)
        .await
        .unwrap();
    assert_eq!(added.member.identity, user);
    assert!(added.changed);
    let repeated = resource
        .add(app, &user, CollaboratorRole::View, None, &option)
        .await
        .unwrap();
    assert!(!repeated.changed);
    let updated = resource
        .update(app, &chat, CollaboratorRole::Edit, &option)
        .await
        .unwrap();
    assert_eq!(updated.member.identity, chat);
    assert_eq!(updated.before_role, CollaboratorRole::View);
    assert_eq!(updated.after_role, CollaboratorRole::Edit);
    assert!(updated.changed);
    let removed = resource.remove(app, &department, &option).await.unwrap();
    assert_eq!(removed.member.identity, department);
    assert_eq!(removed.member.role, CollaboratorRole::FullAccess);
    assert!(removed.changed);

    let mut patch = CollaboratorSettingsPatch::default();
    patch.external_access = Some(CollaboratorExternalAccess::Enabled);
    patch.manage_collaborators_by = Some(CollaboratorManageBy::SameTenant);
    patch.comment_by = Some(CollaboratorCommentBy::Editor);
    let policy = resource
        .update_settings(app, &patch, &option)
        .await
        .unwrap();
    assert!(policy.changed);
    assert_eq!(policy.settings.external_invite.as_deref(), Some("enabled"));
    assert_eq!(policy.settings.copy_download_by.as_deref(), Some("viewer"));
    assert_eq!(
        policy.changes[0].field,
        CollaboratorSettingField::ExternalInvite
    );
    assert_eq!(policy.changes[0].before.as_deref(), Some("disabled"));
    assert_eq!(policy.changes[1].before, None);
    assert_eq!(policy.changes[1].after.as_deref(), Some("editor"));
    let results = json!([added, repeated, updated, removed, policy]).to_string();
    assert!(!results.contains(META_TOKEN) && !results.contains("meta_token"));
    check_logs(addr, 5);

    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 5);
    for (request, (method, suffix, body)) in requests.iter().zip([
        ("POST", "members", json!({"user_open_id": "ou_user", "role": "view", "need_notification": false})),
        ("POST", "members", json!({"user_open_id": "ou_user", "role": "view"})),
        ("PATCH", "members", json!({"chat_id": "oc_chat", "role": "edit"})),
        ("POST", "members/remove", json!({"department_id": "od-dept"})),
        ("PATCH", "member-settings", json!({"external_access": "enabled", "manage_collaborators_by": "same-tenant", "comment_by": "editor"})),
    ]) {
        let (headers, request_body) = request.split_once("\r\n\r\n").unwrap();
        assert!(headers.starts_with(&format!("{method} /gateway/open-apis/spark/v1/apps/app_%E6%8A%A5%E5%91%8A/{suffix} ")));
        assert!(headers.to_ascii_lowercase().contains("authorization: bearer spark-user"));
        assert_eq!(serde_json::from_str::<Value>(request_body).unwrap(), body);
    }
    server.abort();
}

#[tokio::test]
async fn writes_reject_invalid_credentials_and_payloads_before_sending() {
    let (addr, server, requests) = mock_server_with_requests(vec![http_response(200, "{}")]).await;
    let client = client(addr);
    let spark = client.spark();
    let resource = &spark.collaborator;
    let tenant = RequestOption {
        tenant_access_token: Some("tenant".into()),
        ..Default::default()
    };
    let user = user_option();
    let member = CollaboratorIdentity::User("ou_user".into());
    let mut patch = CollaboratorSettingsPatch::default();
    patch.comment_by = Some(CollaboratorCommentBy::Editor);
    for (app_id, option) in [
        ("app_x", &tenant),
        ("cli_app", &user),
        ("app_", &user),
        ("app_x/other", &user),
    ] {
        assert!(matches!(
            resource
                .add(app_id, &member, CollaboratorRole::View, None, option)
                .await,
            Err(LarkError::IllegalParam(_))
        ));
        assert!(matches!(
            resource
                .update(app_id, &member, CollaboratorRole::View, option)
                .await,
            Err(LarkError::IllegalParam(_))
        ));
        assert!(matches!(
            resource.remove(app_id, &member, option).await,
            Err(LarkError::IllegalParam(_))
        ));
        assert!(matches!(
            resource.update_settings(app_id, &patch, option).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    for identity in [
        CollaboratorIdentity::User("oc_chat".into()),
        CollaboratorIdentity::Department("12345".into()),
        CollaboratorIdentity::Chat("oc_".into()),
        CollaboratorIdentity::User("ou_user/other".into()),
    ] {
        assert!(matches!(
            resource.remove("app_x", &identity, &user).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    assert!(matches!(
        resource
            .update_settings("app_x", &CollaboratorSettingsPatch::default(), &user)
            .await,
        Err(LarkError::IllegalParam(_))
    ));
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

#[tokio::test]
async fn write_errors_keep_diagnostics_without_replays_or_response_bodies() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response_with_headers(401, "X-Tt-Logid: expired-id\r\n", &json!({"code": 99991671, "msg": META_TOKEN, "data": [META_TOKEN]}).to_string()),
        http_response_with_headers(502, "X-Request-Id: plain-id\r\n", META_TOKEN),
        http_response_with_headers(429, "X-Request-Id: rate-id\r\n", &json!({"code": 42901, "msg": META_TOKEN}).to_string()),
        http_response_with_headers(504, "X-Tt-Logid: timeout-id\r\n", &json!({"code": 50401, "msg": META_TOKEN}).to_string()),
        http_response_with_headers(307, "Location: /redirected\r\nX-Request-Id: redirect-id\r\n", META_TOKEN),
        http_response_with_headers(200, "X-Request-Id: invalid-data-id\r\n", &json!({"code": 0, "data": {"member": {"member_type": "user", "user_open_id": "oc_wrong", "role": "view", "meta_token": META_TOKEN}}}).to_string()),
    ])
    .await;
    logs();
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}/gateway"))
        .max_attempts(3)
        .log_req_at_debug()
        .build()
        .unwrap();
    let spark = client.spark();
    let member = CollaboratorIdentity::User("ou_user".into());
    let option = user_option();
    for (index, (status, diagnostic)) in [
        ("401", "expired-id"),
        ("502", "plain-id"),
        ("429", "rate-id"),
        ("504", "timeout-id"),
        ("307", "redirect-id"),
        ("200", "invalid-data-id"),
    ]
    .into_iter()
    .enumerate()
    {
        let error = spark
            .collaborator
            .remove("app_x", &member, &option)
            .await
            .unwrap_err();
        match index {
            0 => assert!(matches!(&error, LarkError::Api(error) if error.code == 99991671)),
            2 => assert!(error.status() == Some(429) && error.api_code() == Some(42901)),
            3 => assert!(error.status() == Some(504) && error.api_code() == Some(50401)),
            _ => {}
        }
        let display = error.to_string();
        assert!(
            display.contains(status) && display.contains(diagnostic),
            "{error}"
        );
        assert!(!format!("{error:?} {error}").contains(META_TOKEN));
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), index + 1);
        assert!(
            requests[index]
                .starts_with("POST /gateway/open-apis/spark/v1/apps/app_x/members/remove ")
        );
    }
    check_logs(addr, 4);
    server.abort();
}

#[tokio::test]
async fn interrupted_write_responses_keep_status_and_request_id() {
    let cases = [
        (502, "upstream-id"),
        (307, "redirect-id"),
        (200, "accepted-id"),
    ];
    let responses = cases.map(|(status, request_id)| {
        format!(
            "HTTP/1.1 {status} Mock\r\nX-Request-Id: {request_id}\r\nLocation: /redirected\r\nContent-Length: 1024\r\nConnection: close\r\n\r\n{META_TOKEN}"
        )
    });
    let (addr, server, requests) = mock_server_with_requests(responses.into()).await;
    let client = client(addr);
    let spark = client.spark();
    let member = CollaboratorIdentity::User("ou_user".into());
    let option = user_option();
    for (index, (status, request_id)) in cases.into_iter().enumerate() {
        let error = spark
            .collaborator
            .remove("app_x", &member, &option)
            .await
            .unwrap_err();
        let display = error.to_string();
        assert!(display.contains(&format!("HTTP {status}")), "{error}");
        assert!(display.contains(request_id), "{error}");
        assert!(!format!("{error:?} {error}").contains(META_TOKEN));

        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), index + 1);
        assert!(
            requests[index]
                .starts_with("POST /gateway/open-apis/spark/v1/apps/app_x/members/remove ")
        );
    }
    check_logs(addr, 0);
    server.abort();
}

#[tokio::test]
async fn blank_diagnostic_headers_fall_back_to_available_ids() {
    let (addr, server, _) = mock_server_with_requests(vec![
        http_response_with_headers(
            403,
            "X-Tt-Logid: \r\nX-Request-Id: request-id\r\n",
            &json!({"code": 3340005, "msg": META_TOKEN}).to_string(),
        ),
        http_response_with_headers(
            403,
            "X-Tt-Logid: \r\nX-Request-Id: \t\r\nRequest-Id: fallback-id\r\n",
            &json!({"code": 3340005, "msg": META_TOKEN}).to_string(),
        ),
        http_response_with_headers(
            403,
            "X-Tt-Logid: \r\nX-Request-Id: \r\n",
            &json!({"code": 3340005, "msg": META_TOKEN, "error": {"log_id": "body-log-id"}})
                .to_string(),
        ),
    ])
    .await;
    let client = client(addr);
    let spark = client.spark();
    let member = CollaboratorIdentity::User("ou_user".into());
    let option = user_option();
    for id in ["request-id", "fallback-id", "body-log-id"] {
        let error = spark
            .collaborator
            .remove("app_x", &member, &option)
            .await
            .unwrap_err();
        assert!(
            matches!(&error, LarkError::Api(code) if code.code == 3340005 && code.error.as_ref().and_then(|info| info.log_id.as_deref()) == Some(id)),
            "{error}"
        );
        assert!(!format!("{error:?} {error}").contains(META_TOKEN));
    }
    check_logs(addr, 3);
    server.abort();
}

#[tokio::test]
async fn write_timeout_sends_only_one_request() {
    logs();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .max_attempts(3)
        .timeout(Duration::from_millis(200))
        .build()
        .unwrap();
    let server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let mut stream = tokio::io::BufReader::new(stream);
        let request = read_request(&mut stream).await.unwrap();
        assert!(request.starts_with("POST /open-apis/spark/v1/apps/app_x/members/remove "));
        // Hold the original connection open without responding while checking
        // whether a retry opens a second connection.
        assert!(
            tokio::time::timeout(Duration::from_millis(500), listener.accept())
                .await
                .is_err()
        );
    });
    let error = client
        .spark()
        .collaborator
        .remove(
            "app_x",
            &CollaboratorIdentity::User("ou_user".into()),
            &user_option(),
        )
        .await
        .unwrap_err();
    assert!(
        matches!(
            error,
            LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Timeout { .. })
        ),
        "{error}"
    );
    server.await.unwrap();
}

#[tokio::test]
async fn raw_collaborator_requests_omit_both_bodies_and_keep_gateway_diagnostics() {
    let (addr, _server, _) = mock_server_with_requests(vec![
        ok_response(json!({"private": META_TOKEN})),
        http_response_with_headers(
            504,
            "X-Request-Id: gateway-id\r\n",
            &json!({"code": 50401, "msg": META_TOKEN}).to_string(),
        ),
    ])
    .await;
    let client = client(addr);
    let mut req = ApiReq::new(
        http::Method::POST,
        format!("/open-apis/spark/v1/apps/app/members/remove/?x={META_TOKEN}"),
    );
    req.body = Some(ReqBody::json(&json!({"private": META_TOKEN})).unwrap());
    req.supported_access_token_types = vec![AccessTokenType::User];
    let response = client.raw_request(&req, &user_option()).await.unwrap();
    assert!(String::from_utf8_lossy(&response.raw_body).contains(META_TOKEN));
    let error = client.raw_request(&req, &user_option()).await.unwrap_err();
    assert!(!format!("{error:?} {error}").contains(META_TOKEN));
    assert!(
        error.status() == Some(504)
            && error.log_id() == Some("gateway-id")
            && error.api_code() == Some(50401)
    );
    check_logs(addr, 1);
    let logs = logs().0.lock().unwrap();
    assert!(
        String::from_utf8_lossy(&logs)
            .lines()
            .any(|line| line.contains(&addr.to_string())
                && line.contains("<omitted sensitive token request>"))
    );
}
