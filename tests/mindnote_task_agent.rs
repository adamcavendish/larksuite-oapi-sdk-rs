mod common;
#[path = "mindnote_task_agent/delivery.rs"]
mod delivery;

use common::{
    check, http_response, http_response_with_headers, mock_server_with_requests, success,
};
use larksuite_oapi_sdk_rs::service::mindnote::{
    CreateNodesReqBody, MindnoteContent, MindnoteElement, MindnoteImage, MindnoteNode,
};
use larksuite_oapi_sdk_rs::service::task::v2::{AppendTaskStepsReqBody, TaskStep};
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use serde_json::json;

fn client_for(addr: std::net::SocketAddr) -> LarkClient {
    LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .max_attempts(3)
        .build()
        .unwrap()
}

fn user() -> RequestOption {
    RequestOption {
        user_access_token: Some("user".into()),
        ..Default::default()
    }
}

fn tenant() -> RequestOption {
    RequestOption {
        tenant_access_token: Some("tenant".into()),
        ..Default::default()
    }
}

#[tokio::test]
async fn list_nodes_keeps_order_rich_content_and_omitted_fields() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(504, ""),
        success(json!({"nodes":[
            {"node_id":"root","texts":[{"element_type":"text","text":{"content":"Root"}}]},
            {"parent_id":"root","node_id":"child","finish":false,"highlight":"future",
             "images":[{"token":"img"}],
             "texts":[{"element_type":"link","style":{"bold":true},"link":{"url":"https://example.org"}}],
             "notes":[{"element_type":"user","mention_user":{"id":"ou"}},{"element_type":"doc","mention_doc":{"token":"file"}},{"element_type":"future","extra":{"value":1}}]}
        ]})),
        success(json!({"nodes":[]})),
        success(json!({})),
    ]).await;
    let client = client_for(addr);
    let node = client.mindnote().node;
    let data = node
        .list("doc /?#%", Some("union_id"), &user())
        .await
        .unwrap()
        .data
        .unwrap();
    let entries = data.nodes.unwrap();
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].node_id.as_deref(), Some("root"));
    assert!(entries[0].parent_id.is_none() && entries[0].finish.is_none());
    assert!(matches!(&entries[0].texts.as_ref().unwrap()[0].content,
        MindnoteContent::Text { text } if text.content == "Root"));
    let child = &entries[1];
    assert_eq!(child.parent_id.as_deref(), Some("root"));
    assert_eq!(child.finish, Some(false));
    assert_eq!(child.highlight.as_deref(), Some("future"));
    assert_eq!(child.images.as_ref().unwrap()[0].token, "img");
    let link = &child.texts.as_ref().unwrap()[0];
    assert_eq!(link.style.as_ref().unwrap()["bold"], true);
    assert!(matches!(&link.content,
        MindnoteContent::Link { link } if link["url"] == "https://example.org"));
    let notes = child.notes.as_ref().unwrap();
    assert!(matches!(&notes[0].content,
        MindnoteContent::User { mention_user } if mention_user["id"] == "ou"));
    assert!(matches!(&notes[1].content,
        MindnoteContent::Doc { mention_doc } if mention_doc["token"] == "file"));
    assert!(
        matches!(&notes[2].content, MindnoteContent::Unknown { element_type, fields }
        if element_type == "future" && fields["extra"]["value"] == 1)
    );
    let empty = node.list("doc", None, &tenant()).await.unwrap();
    assert!(empty.data.unwrap().nodes.unwrap().is_empty());
    let missing = node.list("doc", None, &tenant()).await.unwrap();
    assert!(missing.data.unwrap().nodes.is_none());
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 4);
    for request in &requests[..2] {
        check(
            request,
            "GET /open-apis/mindnote/v1/mindnotes/doc%20%2F%3F%23%25/nodes?user_id_type=union_id",
            "user",
            None,
        );
    }
    check(
        &requests[2],
        "GET /open-apis/mindnote/v1/mindnotes/doc/nodes",
        "tenant",
        None,
    );
    server.abort();
}

#[tokio::test]
async fn create_and_update_nodes_preserves_false_empty_arrays_and_the_client_token() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"client_token":"same edit","ids":["one",{"node_id":"two"}]})),
        success(json!({})),
    ])
    .await;
    let client = client_for(addr);
    let node = client.mindnote().node;
    let mut child = MindnoteNode::child("parent");
    let mut text = MindnoteElement::text(" 你好 ");
    text.style = Some(json!({"bold":true}).into());
    child.texts = Some(vec![
        text,
        MindnoteElement::link(json!({"url":"https://example.org"}).into()),
    ]);
    child.notes = Some(vec![
        MindnoteElement::mention_user(json!({"id":"ou"}).into()),
        MindnoteElement::mention_doc(json!({"token":"doc"}).into()),
    ]);
    child.images = Some(vec![MindnoteImage::new("img")]);
    child.finish = Some(false);
    child.highlight = Some("yellow".into());
    let mut update = MindnoteNode::update("existing");
    update.notes = Some(vec![]);
    update.finish = Some(true);
    let edits = [child, update];
    let body = CreateNodesReqBody::new(&edits).client_token("same edit");
    let created = node
        .create("doc/one", &body, Some("open_id"), &tenant())
        .await
        .unwrap();
    assert!(created.success());
    let data = created.data.unwrap();
    assert_eq!(data.client_token.as_deref(), Some("same edit"));
    let ids = data.ids.unwrap();
    assert_eq!(ids[0].as_str(), Some("one"));
    assert_eq!(ids[1]["node_id"], "two");
    let updated = node
        .create("doc", &CreateNodesReqBody::new(&edits[1..]), None, &user())
        .await
        .unwrap();
    assert!(updated.data.unwrap().ids.is_none());
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    check(
        &requests[0],
        "POST /open-apis/mindnote/v1/mindnotes/doc%2Fone/nodes?user_id_type=open_id",
        "tenant",
        Some(json!({
            "client_token":"same edit","nodes":[
              {"parent_id":"parent","texts":[{"element_type":"text","text":{"content":" 你好 "},"style":{"bold":true}},
              {"element_type":"link","link":{"url":"https://example.org"}}],
              "notes":[{"element_type":"user","mention_user":{"id":"ou"}},{"element_type":"doc","mention_doc":{"token":"doc"}}],
              "images":[{"token":"img"}],"finish":false,"highlight":"yellow"},
              {"node_id":"existing","notes":[],"finish":true}
            ]
        })),
    );
    check(
        &requests[1],
        "POST /open-apis/mindnote/v1/mindnotes/doc/nodes",
        "user",
        Some(json!({
            "nodes":[{"node_id":"existing","notes":[],"finish":true}]
        })),
    );
    server.abort();
}

#[tokio::test]
async fn agent_registration_has_no_body_and_writes_preserve_step_order_and_integer_precision() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"agent":{"app_id":"app","app_name":"任务助手"}})),
        http_response(200, r#"{"code":0}"#),
        success(json!({})),
        success(json!({})),
        http_response(200, r#"{"code":0}"#),
    ])
    .await;
    let client = client_for(addr);
    let agent = client.task_v2().agent();
    let option = tenant();
    let registration = agent.register(&option).await.unwrap();
    assert!(registration.success());
    let data = registration.data.unwrap().agent.unwrap();
    assert_eq!(data.app_id.as_deref(), Some("app"));
    assert_eq!(data.app_name.as_deref(), Some("任务助手"));
    for profile in [" 任务汇总\n", ""] {
        assert!(
            agent
                .update_profile(profile, &option)
                .await
                .unwrap()
                .success()
        );
    }
    let steps = [
        TaskStep::new("first").timestamp(1),
        TaskStep::new("second")
            .quote("first")
            .timestamp(9_776_254_798_779_000),
        TaskStep::new("third"),
    ];
    let body = AppendTaskStepsReqBody::new("task", &steps).idempotent_key("same batch");
    assert!(
        agent
            .append_task_steps(&body, &option)
            .await
            .unwrap()
            .success()
    );
    let minimal = AppendTaskStepsReqBody::new("task", &steps[2..]);
    assert!(
        agent
            .append_task_steps(&minimal, &option)
            .await
            .unwrap()
            .success()
    );
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 5);
    check(
        &requests[0],
        "POST /open-apis/task/v2/agent/register_agent",
        "tenant",
        None,
    );
    for (request, profile) in requests[1..3].iter().zip([" 任务汇总\n", ""]) {
        check(
            request,
            "POST /open-apis/task/v2/agent/update_agent_profile",
            "tenant",
            Some(json!({"profile_content":profile})),
        );
    }
    let route = "POST /open-apis/task/v2/agent_task_step_info/append_task_steps";
    check(
        &requests[3],
        route,
        "tenant",
        Some(json!({
            "task_guid":"task","idempotent_key":"same batch","task_steps":[
               {"content":"first","timestamp":1},
               {"content":"second","quote":"first","timestamp":9_776_254_798_779_000_i64},
               {"content":"third"}
            ]
        })),
    );
    check(
        &requests[4],
        route,
        "tenant",
        Some(json!({"task_guid":"task","task_steps":[{"content":"third"}]})),
    );
    server.abort();
}
