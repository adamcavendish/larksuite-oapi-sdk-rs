use std::sync::Mutex;

use larksuite_oapi_sdk_rs::service::go_compatibility::GoCompatibilityEndpoint;
use larksuite_oapi_sdk_rs::service::task::v2::{
    ListRelatedTaskV2Query, SearchTaskV2Query, SearchTasklistV2Query,
};
use larksuite_oapi_sdk_rs::{AccessTokenType, ApiReq, LarkClient, LarkError, ReqBody};
use serde_json::json;
use tracing_subscriber::fmt::MakeWriter;

use super::prelude::*;
use crate::common::{check, success};

// Task v2 task smoke tests

#[tokio::test]
async fn task_v2_get_by_query_smoke() {
    let body = r#"{"code":0,"msg":"ok","data":{"task":{"guid":"task-guid-1","summary":"Fix bug","due":{"timestamp":"1700000000000","is_all_day":false},"members":[{"id":"ou-1","type":"user"}],"attachments":[{"guid":"att-1","resource":{"type":"task","id":"task-guid-1"}}],"origin":{"platform_i18n_name":{"en_us":"Import"},"href":{"url":"https://example.com"}},"custom_fields":[{"guid":"field-1","member_value":[{"id":"ou-1"}]}],"dependencies":[{"type":"finish_to_start","task_guid":"task-0"}]}}}"#;
    let (addr, _handle, requests) = mock_server_with_requests(vec![http_response(200, body)]).await;

    let client = client_for(addr);
    let query = GetTaskV2Query::new("task-guid-1").user_id_type("open_id");
    let resp = client
        .task_v2()
        .task
        .get_by_query(&query, &RequestOption::default())
        .await
        .unwrap();

    assert!(resp.success());
    let task = resp.data.unwrap().task.unwrap();
    assert_eq!(task.guid.as_deref(), Some("task-guid-1"));
    assert_eq!(task.summary.as_deref(), Some("Fix bug"));
    assert_eq!(
        task.due.unwrap().timestamp.as_deref(),
        Some("1700000000000")
    );
    assert_eq!(task.members.unwrap()[0].type_.as_deref(), Some("user"));
    assert_eq!(
        task.attachments.unwrap()[0]
            .resource
            .as_ref()
            .unwrap()
            .id
            .as_deref(),
        Some("task-guid-1")
    );
    assert_eq!(
        task.origin
            .unwrap()
            .platform_i18n_name
            .unwrap()
            .en_us
            .as_deref(),
        Some("Import")
    );
    assert_eq!(
        task.custom_fields.unwrap()[0]
            .member_value
            .as_ref()
            .unwrap()[0]
            .id
            .as_deref(),
        Some("ou-1")
    );
    assert_eq!(
        task.dependencies.unwrap()[0].task_guid.as_deref(),
        Some("task-0")
    );
    let request = requests.lock().unwrap().join("\n");
    assert!(request.contains("GET /open-apis/task/v2/tasks/task-guid-1?"));
    assert!(request.contains("user_id_type=open_id"));
}

#[tokio::test]
async fn task_v2_list_positional_adapter_smoke() {
    let body =
        r#"{"code":0,"msg":"ok","data":{"items":[{"guid":"task-guid-1"}],"has_more":false}}"#;
    let (addr, _handle, requests) = mock_server_with_requests(vec![http_response(200, body)]).await;

    let client = client_for(addr);
    let resp = client
        .task_v2()
        .task
        .list(
            Some(20),
            Some("next-page"),
            Some("open_id"),
            &RequestOption::default(),
        )
        .await
        .unwrap();

    assert!(resp.success());
    let request = requests.lock().unwrap().join("\n");
    assert!(request.contains("GET /open-apis/task/v2/tasks?"));
    assert!(request.contains("page_size=20"));
    assert!(request.contains("page_token=next-page"));
    assert!(request.contains("user_id_type=open_id"));
}

#[tokio::test]
async fn task_v2_list_by_query_smoke() {
    let body =
        r#"{"code":0,"msg":"ok","data":{"items":[{"guid":"task-guid-1"}],"has_more":false}}"#;
    let (addr, _handle, requests) = mock_server_with_requests(vec![http_response(200, body)]).await;

    let client = client_for(addr);
    let query = ListTaskV2Query::new()
        .page(PageQuery::new().page_size(20).page_token("next-page"))
        .completed(false)
        .task_type("my_tasks")
        .agent_task_status(1)
        .user_id_type("open_id");
    let resp = client
        .task_v2()
        .task
        .list_by_query(&query, &RequestOption::default())
        .await
        .unwrap();

    assert!(resp.success());
    let data = resp.data.unwrap();
    assert_eq!(data.items.len(), 1);
    assert_eq!(data.items[0].guid.as_deref(), Some("task-guid-1"));
    let request = requests.lock().unwrap().join("\n");
    assert!(request.contains("GET /open-apis/task/v2/tasks?"));
    assert!(request.contains("page_size=20"));
    assert!(request.contains("page_token=next-page"));
    assert!(request.contains("completed=false"));
    assert!(request.contains("type=my_tasks"));
    assert!(request.contains("agent_task_status=1"));
    assert!(request.contains("user_id_type=open_id"));
}

#[tokio::test]
async fn task_v2_task_write_by_query_smoke() {
    let task_body =
        r#"{"code":0,"msg":"ok","data":{"task":{"guid":"task-guid-1","summary":"Fix bug"}}}"#;
    let list_body =
        r#"{"code":0,"msg":"ok","data":{"items":[{"guid":"task-guid-1"}],"has_more":false}}"#;
    let tasklist_body =
        r#"{"code":0,"msg":"ok","data":{"items":[{"guid":"tasklist-guid-1"}],"has_more":false}}"#;
    let (addr, _handle, requests) = mock_server_with_requests(vec![
        http_response(200, task_body),
        http_response(200, task_body),
        http_response(200, task_body),
        http_response(200, tasklist_body),
        http_response(200, task_body),
        http_response(200, list_body),
    ])
    .await;

    let client = client_for(addr);
    let create_body = TaskV2InputTask::default();
    let patch_body = PatchTaskV2ReqBody::default();
    let members_body = AddMembersTaskV2ReqBody::default();
    let subtask_body = TaskV2InputTask::default();

    client
        .task_v2()
        .task
        .create_by_query(
            &CreateTaskV2Query::new(&create_body).user_id_type("open_id"),
            &RequestOption::default(),
        )
        .await
        .unwrap();
    client
        .task_v2()
        .task
        .patch_by_query(
            &PatchTaskV2Query::new("task-guid-1", &patch_body).user_id_type("open_id"),
            &RequestOption::default(),
        )
        .await
        .unwrap();
    client
        .task_v2()
        .task
        .add_members_by_query(
            &AddMembersTaskV2Query::new("task-guid-1", &members_body),
            &RequestOption::default(),
        )
        .await
        .unwrap();
    client
        .task_v2()
        .task
        .tasklists_by_query(
            &TasklistsTaskV2Query::new("task-guid-1").user_id_type("open_id"),
            &RequestOption::default(),
        )
        .await
        .unwrap();
    client
        .task_v2()
        .task
        .create_subtask_by_query(
            &CreateTaskSubtaskV2Query::new("task-guid-1", &subtask_body).user_id_type("open_id"),
            &RequestOption::default(),
        )
        .await
        .unwrap();
    client
        .task_v2()
        .task
        .list_subtasks_by_query(
            &ListTaskSubtaskV2Query::new("task-guid-1")
                .page(PageQuery::new().page_size(20).page_token("next-page"))
                .user_id_type("open_id"),
            &RequestOption::default(),
        )
        .await
        .unwrap();

    let request = requests.lock().unwrap().join("\n");
    assert!(request.contains("POST /open-apis/task/v2/tasks?"));
    assert!(request.contains("PATCH /open-apis/task/v2/tasks/task-guid-1?"));
    assert!(request.contains("POST /open-apis/task/v2/tasks/task-guid-1/add_members "));
    assert!(request.contains("GET /open-apis/task/v2/tasks/task-guid-1/tasklists?"));
    assert!(request.contains("POST /open-apis/task/v2/tasks/task-guid-1/subtasks?"));
    assert!(request.contains("GET /open-apis/task/v2/tasks/task-guid-1/subtasks?"));
    assert!(request.contains("user_id_type=open_id"));
    assert!(request.contains("page_size=20"));
    assert!(request.contains("page_token=next-page"));
}

#[tokio::test]
async fn task_v2_delete_by_query_smoke() {
    let empty_body = r#"{"code":0,"msg":"ok"}"#;
    let (addr, _handle, requests) = mock_server_with_requests(vec![
        http_response(200, empty_body),
        http_response(200, empty_body),
        http_response(200, empty_body),
        http_response(200, empty_body),
        http_response(200, empty_body),
        http_response(200, empty_body),
    ])
    .await;

    let client = client_for(addr);
    client
        .task_v2()
        .task
        .delete_by_query(&DeleteTaskV2Query::new("task-1"), &RequestOption::default())
        .await
        .unwrap();
    client
        .task_v2()
        .attachment
        .delete_by_query(
            &DeleteAttachmentV2Query::new("attachment-1"),
            &RequestOption::default(),
        )
        .await
        .unwrap();
    client
        .task_v2()
        .comment
        .delete_by_query(
            &DeleteCommentV2Query::new("comment-1"),
            &RequestOption::default(),
        )
        .await
        .unwrap();
    client
        .task_v2()
        .section
        .delete_by_query(
            &DeleteSectionV2Query::new("section-1"),
            &RequestOption::default(),
        )
        .await
        .unwrap();
    client
        .task_v2()
        .tasklist
        .delete_by_query(
            &DeleteTasklistV2Query::new("tasklist-1"),
            &RequestOption::default(),
        )
        .await
        .unwrap();
    client
        .task_v2()
        .tasklist
        .delete_activity_subscription_by_query(
            &DeleteActivitySubscriptionV2Query::new("tasklist-1", "sub-1"),
            &RequestOption::default(),
        )
        .await
        .unwrap();

    let request = requests.lock().unwrap().join("\n");
    assert!(request.contains("DELETE /open-apis/task/v2/tasks/task-1 "));
    assert!(request.contains("DELETE /open-apis/task/v2/attachments/attachment-1 "));
    assert!(request.contains("DELETE /open-apis/task/v2/comments/comment-1 "));
    assert!(request.contains("DELETE /open-apis/task/v2/sections/section-1 "));
    assert!(request.contains("DELETE /open-apis/task/v2/tasklists/tasklist-1 "));
    assert!(
        request.contains(
            "DELETE /open-apis/task/v2/tasklists/tasklist-1/activity_subscriptions/sub-1 "
        )
    );
}

fn task_user() -> RequestOption {
    RequestOption {
        user_access_token: Some("task-user".into()),
        ..Default::default()
    }
}

#[tokio::test]
async fn search_keeps_filters_and_notices_across_empty_pages() {
    let (addr, _server, requests) = mock_server_with_requests(vec![
        success(json!({"items":[], "total":1, "notice":"partial", "has_more":true, "page_token":"x+/="})),
        success(json!({"items":[{"id":"t", "display_info":"<h>hit</h>", "meta_data":{
            "app_link":"app","avatar":"pic","description":"release"
        }}], "notice":"truncated","has_more":false,"page_token":"stale"})),
    ]).await;
    let client = client_for(addr);
    let option = task_user();
    let query = SearchTaskV2Query::new()
        .creator_ids(&["a", "b"])
        .assignee_ids(&["c"])
        .follower_ids(&["d"])
        .completed(false)
        .due_start("2026-12-01T01:00:00+08:00")
        .due_end("2026-12-01T00:00:00Z")
        .user_id_type("user_id")
        .page(PageQuery::new().page_size(30).page_token("seed"));
    let mut pages = client.task_v2().task.search_pages(query, &option);
    assert_eq!(pages.next_page_token(), Some("seed"));
    assert!(requests.lock().unwrap().is_empty());
    let first = pages.next().await.unwrap().unwrap().data.unwrap();
    assert!(first.items.as_ref().unwrap().is_empty());
    assert_eq!(first.total, Some(1));
    assert_eq!(first.notice.as_deref(), Some("partial"));
    assert_eq!(first.next_page_token(), Some("x+/="));
    assert_eq!(pages.next_page_token(), Some("x+/="));
    let second = pages.next().await.unwrap().unwrap().data.unwrap();
    assert_eq!(second.next_page_token(), None);
    assert_eq!(second.notice.as_deref(), Some("truncated"));
    let items = second.items.unwrap();
    assert_eq!(items[0].id.as_deref(), Some("t"));
    assert_eq!(items[0].display_info.as_deref(), Some("<h>hit</h>"));
    let meta = items[0].meta_data.as_ref().unwrap();
    assert_eq!(meta.app_link.as_deref(), Some("app"));
    assert_eq!(meta.avatar.as_deref(), Some("pic"));
    assert_eq!(meta.description.as_deref(), Some("release"));
    assert!(pages.next().await.unwrap().is_none());
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    for (request, token) in requests.iter().zip(["seed", "x%2B%2F%3D"]) {
        check(
            request,
            &format!(
                "POST /open-apis/task/v2/tasks/search?page_size=30&page_token={token}&user_id_type=user_id"
            ),
            "task-user",
            Some(json!({"query":"","filter":{
                "creator_ids":["a","b"],"assignee_ids":["c"],"follower_ids":["d"],
                "is_completed":false,"due_time":{"start_time":"2026-12-01T01:00:00+08:00","end_time":"2026-12-01T00:00:00Z"}
            }})),
        );
    }
}

#[tokio::test]
async fn related_tasks_send_get_filters_and_preserve_full_tasks() {
    let (addr, _server, requests) = mock_server_with_requests(vec![
        success(json!({"items":[{"guid":"a","updated_at":"1775555156000",
            "summary":"release","members":[{"id":"u1"}]}],"has_more":true,"page_token":"next"})),
        success(json!({"items":[],"has_more":false})),
        success(json!({})),
        success(json!({})),
    ])
    .await;
    let client = client_for(addr);
    let task = client.task_v2().task;
    let option = task_user();
    let query = ListRelatedTaskV2Query::new()
        .completed(false)
        .task_updated_time("1775555156000")
        .user_id_type("union_id")
        .page(PageQuery::new().page_size(50).page_token("initial"));
    let mut pages = task.list_related_pages(query, &option);
    let page = pages.next().await.unwrap().unwrap().data.unwrap();
    assert_eq!(page.items[0].guid.as_deref(), Some("a"));
    assert_eq!(page.items[0].updated_at.as_deref(), Some("1775555156000"));
    assert_eq!(
        page.items[0].members.as_ref().unwrap()[0].id.as_deref(),
        Some("u1")
    );
    assert_eq!(pages.next_page_token(), Some("next"));
    assert!(
        pages
            .next()
            .await
            .unwrap()
            .unwrap()
            .data
            .unwrap()
            .items
            .is_empty()
    );
    assert!(pages.next().await.unwrap().is_none());
    let all = ListRelatedTaskV2Query::new();
    task.list_related(&all, &option).await.unwrap();
    task.list_related(&all.completed(true), &option)
        .await
        .unwrap();
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 4);
    let target = "GET /open-apis/task/v2/task_v2/list_related_task";
    for (request, token) in requests.iter().zip(["initial", "next"]) {
        check(
            request,
            &format!(
                "{target}?completed=false&page_size=50&page_token={token}&task_updated_time=1775555156000&user_id_type=union_id"
            ),
            "task-user",
            None,
        );
    }
    check(&requests[2], target, "task-user", None);
    check(
        &requests[3],
        &format!("{target}?completed=true"),
        "task-user",
        None,
    );
}

#[tokio::test]
async fn search_retries_failed_page_and_stops_on_invalid_continuations() {
    let (addr, _server, requests) = mock_server_with_requests(vec![
        http_response(504, ""),
        http_response(403, r#"{"code":123,"msg":"private-echo"}"#),
        success(json!({"items":[],"has_more":true,"page_token":"b"})),
        success(json!({"items":[],"has_more":true,"page_token":"a"})),
        success(json!({"has_more":true,"page_token":""})),
    ])
    .await;
    let client = client_for(addr);
    let option = task_user();
    let query = SearchTaskV2Query::new()
        .query("work")
        .page(PageQuery::new().page_token("a"));
    let mut pages = client.task_v2().task.search_pages(query, &option);
    assert!(matches!(pages.next().await, Err(LarkError::Api(e)) if e.code == 123));
    assert_eq!(pages.next_page_token(), Some("a"));
    assert!(pages.next().await.unwrap().is_some());
    assert_eq!(pages.next_page_token(), Some("b"));
    assert!(matches!(
        pages.next().await,
        Err(LarkError::RepeatedPageToken)
    ));
    assert!(pages.next().await.unwrap().is_none());
    let mut related = client
        .task_v2()
        .task
        .list_related_pages(ListRelatedTaskV2Query::new(), &option);
    assert!(matches!(
        related.next().await,
        Err(LarkError::MissingPageToken)
    ));
    assert!(related.next().await.unwrap().is_none());
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 5);
    for (request, token) in requests.iter().zip(["a", "a", "a", "b"]) {
        check(
            request,
            &format!("POST /open-apis/task/v2/tasks/search?page_token={token}"),
            "task-user",
            Some(json!({"query":"work"})),
        );
    }
}

#[tokio::test]
async fn tenant_searches_keep_related_tasks_user_only() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({})); 2]).await;
    let client = client_for(addr);
    let api = client.task_v2();
    let tenant = RequestOption {
        tenant_access_token: Some("tenant".into()),
        ..Default::default()
    };
    assert!(matches!(
        api.task
            .list_related(&ListRelatedTaskV2Query::new(), &tenant)
            .await,
        Err(LarkError::IllegalParam(_))
    ));
    api.task
        .search(&SearchTaskV2Query::new().query("work"), &tenant)
        .await
        .unwrap();
    api.tasklist
        .search(&SearchTasklistV2Query::new().query("work"), &tenant)
        .await
        .unwrap();
    server.abort();
    let sent = requests.lock().unwrap();
    assert_eq!(sent.len(), 2);
    for (req, resource) in sent.iter().zip(["tasks", "tasklists"]) {
        check(
            req,
            &format!("POST /open-apis/task/v2/{resource}/search"),
            "tenant",
            Some(json!({"query":"work"})),
        );
    }
}

#[tokio::test]
async fn task_searches_share_a_managed_tenant_token() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(
            200,
            r#"{"code":0,"tenant_access_token":"managed","expire":7200}"#,
        ),
        success(json!({})),
        success(json!({})),
    ])
    .await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .build()
        .unwrap();
    let api = client.task_v2();
    let option = RequestOption::default();
    api.task
        .search(&SearchTaskV2Query::new().query("work"), &option)
        .await
        .unwrap();
    api.tasklist
        .search(&SearchTasklistV2Query::new().query("work"), &option)
        .await
        .unwrap();
    server.abort();
    let sent = requests.lock().unwrap();
    assert_eq!(sent.len(), 3);
    assert!(sent[0].starts_with("POST /open-apis/auth/v3/tenant_access_token/internal "));
    for (req, resource) in sent[1..].iter().zip(["tasks", "tasklists"]) {
        check(
            req,
            &format!("POST /open-apis/task/v2/{resource}/search"),
            "managed",
            Some(json!({"query":"work"})),
        );
    }
}

#[tokio::test]
async fn task_reads_reject_invalid_requests_before_io() {
    let (addr, _server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .build()
        .unwrap();
    let mut headers = http::HeaderMap::new();
    headers.insert(
        http::header::AUTHORIZATION,
        http::HeaderValue::from_static("override"),
    );
    let overridden = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .default_headers(headers.clone())
        .build()
        .unwrap();
    let task = SearchTaskV2Query::new().completed(true);
    let list = SearchTasklistV2Query::new().query("work");
    let related = ListRelatedTaskV2Query::new();
    for (client, option) in [
        (&client_for(addr), RequestOption::default()),
        (
            &client,
            RequestOption {
                user_access_token: Some(" ".into()),
                ..Default::default()
            },
        ),
        (
            &client,
            RequestOption {
                tenant_access_token: Some(" ".into()),
                ..Default::default()
            },
        ),
        (
            &client,
            RequestOption {
                file_download: true,
                ..task_user()
            },
        ),
        (
            &client,
            RequestOption {
                headers: Some(headers),
                ..task_user()
            },
        ),
        (&overridden, task_user()),
    ] {
        let service = client.task_v2();
        for err in [
            service.task.search(&task, &option).await.unwrap_err(),
            service.tasklist.search(&list, &option).await.unwrap_err(),
            service
                .task
                .list_related(&related, &option)
                .await
                .unwrap_err(),
        ] {
            assert!(matches!(err, LarkError::IllegalParam(_)));
        }
    }
    let service = client.task_v2();
    for invalid in [
        SearchTaskV2Query::new(),
        SearchTaskV2Query::new().query(" "),
        task.creator_ids(&[]),
        task.follower_ids(&[""]),
        task.assignee_ids(&["a b"]),
        task.page(PageQuery::new().page_size(31)),
        task.page(PageQuery::new().page_token("")),
        task.user_id_type(" "),
        task.due_start("bad"),
        task.due_start("2026-01-01T01:00:00+01:00")
            .due_end("2026-01-01T00:00:00Z"),
    ] {
        assert!(matches!(
            service.task.search(&invalid, &task_user()).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    for invalid in [
        related.page(PageQuery::new().page_size(0)),
        related.task_updated_time(""),
        related.task_updated_time("-1"),
        related.user_id_type(""),
    ] {
        assert!(matches!(
            service.task.list_related(&invalid, &task_user()).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    assert!(requests.lock().unwrap().is_empty());
}

#[tokio::test]
async fn task_reads_redact_typed_raw_and_bridge_diagnostics() {
    static LOGS: Mutex<Vec<u8>> = Mutex::new(Vec::new());
    let _guard = tracing::subscriber::set_default(
        tracing_subscriber::fmt()
            .with_ansi(false)
            .with_max_level(tracing::Level::DEBUG)
            .with_writer(|| LOGS.make_writer())
            .finish(),
    );
    let rejected = http_response_with_headers(
        403,
        "X-Request-Id: safe-id\r\nContent-Type: application/json\r\n",
        r#"{"code":9499,"msg":"private-echo","data":"private-bad"}"#,
    );
    let mut replies = vec![rejected; 9];
    replies.push(success(json!({"items":[{"id":"private-result"}]})));
    let (addr, _server, requests) = mock_server_with_requests(replies).await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .log_req_at_debug()
        .build()
        .unwrap();
    let option = task_user();
    let service = client.task_v2();
    let query = SearchTaskV2Query::new().query("private-search");
    let list = SearchTasklistV2Query::new().creator_ids(&["private-creator"]);
    let related = ListRelatedTaskV2Query::new().page(PageQuery::new().page_token("private-token"));
    for (endpoint, method, path, typed) in [
        (
            GoCompatibilityEndpoint::PostTaskV2TasksSearch,
            http::Method::POST,
            "tasks/search",
            service.task.search(&query, &option).await.unwrap_err(),
        ),
        (
            GoCompatibilityEndpoint::PostTaskV2TasklistsSearch,
            http::Method::POST,
            "tasklists/search",
            service.tasklist.search(&list, &option).await.unwrap_err(),
        ),
        (
            GoCompatibilityEndpoint::GetTaskV2TaskV2ListRelatedTask,
            http::Method::GET,
            "task_v2/list_related_task",
            service
                .task
                .list_related(&related, &option)
                .await
                .unwrap_err(),
        ),
    ] {
        let mut req = ApiReq::new(
            method,
            format!("/gateway/open-apis/task/v2/extra/%2e%2e/{path}/"),
        );
        req.query_params.set("page_token", "private-token");
        if req.http_method == http::Method::POST {
            req.body = Some(ReqBody::Json(json!({"query":"private-search"}).into()));
        }
        let bridge = client
            .go_compatibility()
            .request(
                endpoint,
                [] as [(&str, &str); 0],
                [("page_token", "private-token")],
                req.body.clone(),
                &option,
            )
            .await
            .unwrap_err();
        let raw = client
            .raw_request_typed_with_token::<serde_json::Value>(req, AccessTokenType::User, &option)
            .await
            .unwrap_err();
        for err in [typed, bridge, raw] {
            assert!(!format!("{err:?} {err}").contains("private-"));
            let LarkError::Api(e) = err else {
                panic!("expected platform rejection")
            };
            assert_eq!(e.code, 9499);
            assert_eq!(e.error.unwrap().log_id.as_deref(), Some("safe-id"));
        }
    }
    let reply = service.task.search(&query, &option).await.unwrap();
    assert!(!format!("{reply:?}").contains("private-"));
    assert_eq!(
        reply.data.unwrap().items.unwrap()[0].id.as_deref(),
        Some("private-result")
    );
    assert_eq!(requests.lock().unwrap().len(), 10);
    let captured = LOGS.lock().unwrap();
    let logs = String::from_utf8_lossy(&captured);
    assert_eq!(logs.matches("lark.request method=").count(), 10);
    assert!(!logs.contains("private-"));
}
