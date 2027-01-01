use std::sync::{Arc, Mutex, Once};

use larksuite_oapi_sdk_rs::{AccessTokenType, ApiReq, ReqBody};
use tracing_subscriber::fmt::MakeWriter;

use super::{
    AppendTaskStepsReqBody, CreateNodesReqBody, LarkClient, LarkError, MindnoteElement,
    MindnoteImage, MindnoteNode, RequestOption, TaskStep, check, client_for, http_response,
    http_response_with_headers, json, mock_server_with_requests, success, tenant, user,
};

async fn rejected_writes(client: &LarkClient, option: &RequestOption) -> [LarkError; 4] {
    let mut child = MindnoteNode::child("private-parent");
    child.texts = Some(vec![MindnoteElement::text("private-text")]);
    let edits = [child];
    let edit = CreateNodesReqBody::new(&edits).client_token("private-edit-key");
    let steps = [TaskStep::new("private-content").quote("private-quote")];
    let batch = AppendTaskStepsReqBody::new("private-task", &steps).idempotent_key("private-key");
    let agent = client.task_v2().agent();
    [
        client
            .mindnote()
            .node
            .create("private-doc", &edit, None, option)
            .await
            .unwrap_err(),
        agent.register(option).await.unwrap_err(),
        agent
            .update_profile("private-profile", option)
            .await
            .unwrap_err(),
        agent.append_task_steps(&batch, option).await.unwrap_err(),
    ]
}

#[tokio::test]
async fn writes_never_replay_redirect_or_refresh_a_rejected_tenant_token() {
    for (status, headers, body) in [
        (504, "", ""),
        (429, "", ""),
        (307, "Location: /replayed\r\n", ""),
        (
            200,
            "Content-Type: application/json\r\nX-Tt-Logid: safe-id\r\n",
            r#"{"code":99991663,"msg":"private-echo","data":"invalid"}"#,
        ),
    ] {
        let (addr, server, requests) = mock_server_with_requests(vec![
            http_response(
                200,
                r#"{"code":0,"tenant_access_token":"managed","expire":7200}"#,
            ),
            http_response_with_headers(status, headers, body),
        ])
        .await;
        let client = client_for(addr);
        for err in rejected_writes(&client, &RequestOption::default()).await {
            assert!(!format!("{err:?}").contains("private-"));
            match status {
                504 => assert!(matches!(
                    err,
                    LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status {
                        status: 504,
                        ..
                    })
                )),
                429 => assert!(matches!(
                    err,
                    LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status {
                        status: 429,
                        ..
                    })
                )),
                307 => assert!(matches!(
                    err,
                    LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status {
                        status: 307,
                        ..
                    })
                )),
                _ => {
                    let LarkError::Api(error) = err else {
                        panic!("expected an API error")
                    };
                    assert_eq!(error.code, 99991663);
                    assert_eq!(error.error.unwrap().log_id.as_deref(), Some("safe-id"));
                }
            }
        }
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 5);
        assert!(requests[0].starts_with("POST /open-apis/auth/v3/tenant_access_token/internal "));
        for (request, path) in requests[1..].iter().zip([
            "mindnote/v1/mindnotes/private-doc/nodes",
            "task/v2/agent/register_agent",
            "task/v2/agent/update_agent_profile",
            "task/v2/agent_task_step_info/append_task_steps",
        ]) {
            assert!(request.starts_with(&format!("POST /open-apis/{path} ")));
            assert!(request.contains("authorization: Bearer managed\r\n"));
        }
        server.abort();
    }
}

fn capture_logs(logs: &'static Mutex<Vec<u8>>) -> tracing::subscriber::DefaultGuard {
    // A parallel test can register shared callsites before this thread emits
    // anything. Keep them enabled globally and record only this thread's events.
    static INIT: Once = Once::new();
    INIT.call_once(|| {
        tracing::subscriber::set_global_default(tracing_subscriber::registry()).unwrap();
    });
    tracing::subscriber::set_default(
        tracing_subscriber::fmt()
            .with_ansi(false)
            .with_max_level(tracing::Level::DEBUG)
            .with_writer(move || logs.make_writer())
            .finish(),
    )
}

fn assert_redacted_rejection(err: LarkError) {
    assert!(!format!("{err:?}").contains("private-"));
    let LarkError::Api(error) = err else {
        panic!("expected an API error");
    };
    assert_eq!(error.code, 123);
    assert_eq!(error.error.unwrap().log_id.as_deref(), Some("safe-id"));
}

#[tokio::test]
async fn typed_and_raw_diagnostics_keep_private_values_out_of_tracing_and_errors() {
    static LOGS: Mutex<Vec<u8>> = Mutex::new(Vec::new());
    let _guard = capture_logs(&LOGS);
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"nodes":[{"node_id":"private-result"}]})),
        http_response_with_headers(
            200,
            "Content-Type: application/json\r\nX-Request-Id: safe-id\r\n",
            r#"{"code":123,"msg":"private-error","error":{"message":"private-echo"}}"#,
        ),
    ])
    .await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .log_req_at_debug()
        .build()
        .unwrap();
    let nodes = client
        .mindnote()
        .node
        .list("private-doc", None, &user())
        .await
        .unwrap()
        .data
        .unwrap()
        .nodes
        .unwrap();
    assert_eq!(nodes[0].node_id.as_deref(), Some("private-result"));
    for err in rejected_writes(&client, &tenant()).await {
        assert_redacted_rejection(err);
    }
    let raw = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}/open-apis"))
        .log_req_at_debug()
        .build()
        .unwrap();
    let req = ApiReq::new(
        http::Method::GET,
        "/mindnote/v1/mindnotes/private-raw/nodes?user_id_type=open_id",
    );
    let err = raw
        .raw_request_typed_with_token::<serde_json::Value>(req, AccessTokenType::User, &user())
        .await
        .unwrap_err();
    assert_redacted_rejection(err);
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 6);
    for (index, marker) in [
        (1, "private-text"),
        (1, "private-edit-key"),
        (3, "private-profile"),
        (4, "private-key"),
        (4, "private-content"),
        (5, "private-raw"),
    ] {
        assert!(requests[index].contains(marker));
    }
    let captured = LOGS.lock().unwrap();
    let logs = String::from_utf8_lossy(&captured);
    assert_eq!(logs.matches("lark.request method=").count(), 6);
    assert_eq!(logs.matches("lark.response status=").count(), 6);
    assert!(logs.contains("/mindnote/v1/mindnotes/:mindnote_id/nodes"));
    assert!(!logs.contains("private-"));
    server.abort();
}

#[tokio::test]
async fn raw_diagnostics_protect_routes_normalized_by_the_resolver() {
    static LOGS: Mutex<Vec<u8>> = Mutex::new(Vec::new());
    let _guard = capture_logs(&LOGS);
    let (addr, server, requests) = mock_server_with_requests(vec![http_response_with_headers(
        200,
        "Content-Type: application/json\r\nX-Request-Id: safe-id\r\n",
        r#"{"code":123,"msg":"private-echo"}"#,
    )])
    .await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .platform_url_resolver(Arc::new(|url: &str| Ok(url.to_owned())))
        .log_req_at_debug()
        .build()
        .unwrap();
    let nodes = json!({"nodes":[{"parent_id":"private-parent"}]});
    let profile = json!({"profile_content":"private-profile"});
    let cases = [
        (
            "/open-apis/mindnote/v1/mindnotes/private-doc/./nodes",
            "POST /open-apis/mindnote/v1/mindnotes/private-doc/nodes",
            &nodes,
        ),
        (
            "/open-apis/mindnote/v1/mindnotes/private-doc/extra/%2e%2e/nodes",
            "POST /open-apis/mindnote/v1/mindnotes/private-doc/nodes",
            &nodes,
        ),
        (
            "/open-apis/task/v2/agent/./update_agent_profile",
            "POST /open-apis/task/v2/agent/update_agent_profile",
            &profile,
        ),
    ];
    for (index, (path, target, body)) in cases.into_iter().enumerate() {
        let mut req = ApiReq::new(http::Method::POST, path);
        req.body = Some(ReqBody::json(body).unwrap());
        let err = client
            .raw_request_typed_with_token::<serde_json::Value>(
                req,
                AccessTokenType::Tenant,
                &tenant(),
            )
            .await
            .unwrap_err();
        check(
            &requests.lock().unwrap()[index],
            target,
            "tenant",
            Some(body.clone()),
        );
        assert_redacted_rejection(err);
    }
    assert_eq!(requests.lock().unwrap().len(), cases.len());
    let captured = LOGS.lock().unwrap();
    let logs = String::from_utf8_lossy(&captured);
    assert_eq!(logs.matches("lark.request method=").count(), cases.len());
    assert_eq!(logs.matches("lark.response status=").count(), cases.len());
    assert!(logs.contains("path=/open-apis/mindnote/v1/mindnotes/:mindnote_id/nodes"));
    assert!(!logs.contains("private-"));
    server.abort();
}

#[tokio::test]
async fn invalid_credentials_or_json_options_are_rejected_before_sending() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .disable_token_cache()
        .build()
        .unwrap();
    let mut headers = http::HeaderMap::new();
    headers.insert(
        http::header::AUTHORIZATION,
        "Bearer override".parse().unwrap(),
    );
    for option in [
        RequestOption::default(),
        RequestOption {
            app_access_token: Some("app".into()),
            ..Default::default()
        },
        RequestOption {
            tenant_access_token: Some(" ".into()),
            ..Default::default()
        },
        RequestOption {
            file_download: true,
            ..tenant()
        },
        RequestOption {
            headers: Some(headers.clone()),
            ..tenant()
        },
    ] {
        for err in rejected_writes(&client, &option).await {
            assert!(matches!(err, LarkError::IllegalParam(_)));
        }
        assert!(matches!(
            client.mindnote().node.list("doc", None, &option).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    let managed = client_for(addr);
    let agent = managed.task_v2().agent();
    let steps = [TaskStep::new("entry")];
    let body = AppendTaskStepsReqBody::new("task", &steps);
    for option in [
        user(),
        RequestOption {
            user_access_token: Some("user".into()),
            ..tenant()
        },
    ] {
        for err in [
            agent.register(&option).await.unwrap_err(),
            agent.update_profile("profile", &option).await.unwrap_err(),
            agent.append_task_steps(&body, &option).await.unwrap_err(),
        ] {
            assert!(matches!(err, LarkError::IllegalParam(_)));
        }
    }
    let overridden = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .default_headers(headers)
        .build()
        .unwrap();
    for err in rejected_writes(&overridden, &tenant()).await {
        assert!(matches!(err, LarkError::IllegalParam(_)));
    }
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

#[tokio::test]
async fn invalid_edits_and_task_steps_do_not_even_request_a_managed_token() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = client_for(addr);
    let option = RequestOption::default();
    let node = client.mindnote().node;
    let valid = [MindnoteNode::child("parent")];
    let body = CreateNodesReqBody::new(&valid);
    for err in [
        node.list("..", None, &option).await.unwrap_err(),
        node.list("doc", Some("other"), &option).await.unwrap_err(),
        node.create(" ", &body, None, &option).await.unwrap_err(),
        node.create("doc", &CreateNodesReqBody::new(&[]), None, &option)
            .await
            .unwrap_err(),
        node.create("doc", &body.client_token(" "), None, &option)
            .await
            .unwrap_err(),
    ] {
        assert!(matches!(err, LarkError::IllegalParam(_)));
    }
    let mut image = MindnoteNode::child("parent");
    image.images = Some(vec![MindnoteImage::new(" ")]);
    let mut link = MindnoteNode::update("id");
    link.notes = Some(vec![MindnoteElement::link(json!("string").into())]);
    let mut unknown = MindnoteNode::child("parent");
    unknown.texts = Some(vec![
        serde_json::from_value(json!({"element_type":"future"})).unwrap(),
    ]);
    let mut invalid_style = MindnoteNode::child("parent");
    let mut text = MindnoteElement::text("text");
    text.style = Some(json!("string").into());
    invalid_style.texts = Some(vec![text]);
    let mut color = MindnoteNode::child("parent");
    color.highlight = Some("unknown".into());
    for edit in [
        MindnoteNode::default(),
        MindnoteNode::child(" "),
        MindnoteNode::update(""),
        image,
        link,
        unknown,
        invalid_style,
        color,
    ] {
        let edits = [valid[0].clone(), edit];
        assert!(matches!(
            node.create("doc", &CreateNodesReqBody::new(&edits), None, &option)
                .await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    let agent = client.task_v2().agent();
    let good = [TaskStep::new("entry")];
    for invalid in [
        AppendTaskStepsReqBody::new("", &good),
        AppendTaskStepsReqBody::new("guid", &[]),
        AppendTaskStepsReqBody::new("guid", &good).idempotent_key(" "),
    ] {
        assert!(matches!(
            agent.append_task_steps(&invalid, &option).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    for step in [
        TaskStep::new(" "),
        TaskStep::new("bad").timestamp(0),
        TaskStep::new("bad").timestamp(9_776_254_798_779_001),
    ] {
        let entries = [good[0], step];
        let body = AppendTaskStepsReqBody::new("guid", &entries);
        assert!(matches!(
            agent.append_task_steps(&body, &option).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}
