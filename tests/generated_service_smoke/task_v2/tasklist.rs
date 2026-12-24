use larksuite_oapi_sdk_rs::LarkError;
use larksuite_oapi_sdk_rs::service::task::v2::SearchTasklistV2Query;
use serde_json::json;

use super::prelude::*;
use crate::common::{check, success};

// Task v2 tasklist smoke tests

#[tokio::test]
async fn task_v2_tasklist_by_query_smoke() {
    let tasklist_body =
        r#"{"code":0,"msg":"ok","data":{"tasklist":{"guid":"tasklist-1","name":"Roadmap"}}}"#;
    let tasklist_list_body =
        r#"{"code":0,"msg":"ok","data":{"items":[{"guid":"tasklist-1"}],"has_more":false}}"#;
    let (addr, _handle, requests) = mock_server_with_requests(vec![
        http_response(200, tasklist_body),
        http_response(200, tasklist_body),
        http_response(200, tasklist_body),
        http_response(200, tasklist_list_body),
    ])
    .await;

    let client = client_for(addr);
    let create_body = TaskV2InputTasklist::default();
    let patch_body = PatchTasklistV2ReqBody::default();

    client
        .task_v2()
        .tasklist
        .create_by_query(
            &CreateTasklistV2Query::new(&create_body).user_id_type("open_id"),
            &RequestOption::default(),
        )
        .await
        .unwrap();
    client
        .task_v2()
        .tasklist
        .get_by_query(
            &GetTasklistV2Query::new("tasklist-1").user_id_type("open_id"),
            &RequestOption::default(),
        )
        .await
        .unwrap();
    client
        .task_v2()
        .tasklist
        .patch_by_query(
            &PatchTasklistV2Query::new("tasklist-1", &patch_body).user_id_type("open_id"),
            &RequestOption::default(),
        )
        .await
        .unwrap();
    client
        .task_v2()
        .tasklist
        .list_by_query(
            &ListTasklistV2Query::new()
                .page(PageQuery::new().page_size(20).page_token("next-page"))
                .user_id_type("open_id"),
            &RequestOption::default(),
        )
        .await
        .unwrap();

    let request = requests.lock().unwrap().join("\n");
    assert!(request.contains("POST /open-apis/task/v2/tasklists?"));
    assert!(request.contains("GET /open-apis/task/v2/tasklists/tasklist-1?"));
    assert!(request.contains("PATCH /open-apis/task/v2/tasklists/tasklist-1?"));
    assert!(request.contains("GET /open-apis/task/v2/tasklists?"));
    assert!(request.contains("page_size=20"));
    assert!(request.contains("page_token=next-page"));
    assert!(request.contains("user_id_type=open_id"));
}

#[tokio::test]
async fn task_v2_tasklist_members_and_tasks_by_query_smoke() {
    let tasklist_body =
        r#"{"code":0,"msg":"ok","data":{"tasklist":{"guid":"tasklist-1","name":"Roadmap"}}}"#;
    let task_list_body =
        r#"{"code":0,"msg":"ok","data":{"items":[{"guid":"task-guid-1"}],"has_more":false}}"#;
    let (addr, _handle, requests) = mock_server_with_requests(vec![
        http_response(200, tasklist_body),
        http_response(200, tasklist_body),
        http_response(200, task_list_body),
    ])
    .await;

    let client = client_for(addr);
    let members_body = MembersTaskV2ReqBody::default();
    let task_params = TaskListParams::new()
        .page(PageQuery::new().page_size(20).page_token("next-page"))
        .completed(false)
        .created_from("2026-01-01")
        .created_to("2026-01-31")
        .user_id_type("open_id");

    client
        .task_v2()
        .tasklist
        .add_members_by_query(
            &AddMembersTasklistV2Query::new("tasklist-1", &members_body).user_id_type("open_id"),
            &RequestOption::default(),
        )
        .await
        .unwrap();
    client
        .task_v2()
        .tasklist
        .remove_members_by_query(
            &RemoveMembersTasklistV2Query::new("tasklist-1", &members_body).user_id_type("open_id"),
            &RequestOption::default(),
        )
        .await
        .unwrap();
    client
        .task_v2()
        .tasklist
        .tasks_by_query(
            &TasksTasklistV2Query::new("tasklist-1").params(task_params),
            &RequestOption::default(),
        )
        .await
        .unwrap();

    let request = requests.lock().unwrap().join("\n");
    assert!(request.contains("POST /open-apis/task/v2/tasklists/tasklist-1/add_members?"));
    assert!(request.contains("POST /open-apis/task/v2/tasklists/tasklist-1/remove_members?"));
    assert!(request.contains("GET /open-apis/task/v2/tasklists/tasklist-1/tasks?"));
    assert!(request.contains("page_size=20"));
    assert!(request.contains("page_token=next-page"));
    assert!(request.contains("completed=false"));
    assert!(request.contains("created_from=2026-01-01"));
    assert!(request.contains("created_to=2026-01-31"));
    assert!(request.contains("user_id_type=open_id"));
}

#[tokio::test]
async fn task_v2_tasklist_activity_subscription_by_query_smoke() {
    let activity_body = r#"{"code":0,"msg":"ok","data":{"activity_subscription":{"guid":"activity-1","name":"Changes"}}}"#;
    let activity_list_body =
        r#"{"code":0,"msg":"ok","data":{"items":[{"guid":"activity-1"}],"has_more":false}}"#;
    let (addr, _handle, requests) = mock_server_with_requests(vec![
        http_response(200, activity_body),
        http_response(200, activity_body),
        http_response(200, activity_body),
        http_response(200, activity_list_body),
    ])
    .await;

    let client = client_for(addr);
    let activity_body = TaskV2ActivitySubscriptionInput::default();
    let activity_patch_body = PatchActivitySubscriptionV2ReqBody::default();

    client
        .task_v2()
        .tasklist
        .create_activity_subscription_by_query(
            &CreateActivitySubscriptionV2Query::new("tasklist-1", &activity_body)
                .user_id_type("open_id"),
            &RequestOption::default(),
        )
        .await
        .unwrap();
    client
        .task_v2()
        .tasklist
        .get_activity_subscription_by_query(
            &GetActivitySubscriptionV2Query::new("tasklist-1", "activity-1")
                .user_id_type("open_id"),
            &RequestOption::default(),
        )
        .await
        .unwrap();
    client
        .task_v2()
        .tasklist
        .patch_activity_subscription_by_query(
            &PatchActivitySubscriptionV2Query::new(
                "tasklist-1",
                "activity-1",
                &activity_patch_body,
            )
            .user_id_type("open_id"),
            &RequestOption::default(),
        )
        .await
        .unwrap();
    client
        .task_v2()
        .tasklist
        .list_activity_subscriptions_by_query(
            &ListActivitySubscriptionV2Query::new("tasklist-1")
                .limit(50)
                .user_id_type("open_id"),
            &RequestOption::default(),
        )
        .await
        .unwrap();

    let request = requests.lock().unwrap().join("\n");
    assert!(
        request.contains("POST /open-apis/task/v2/tasklists/tasklist-1/activity_subscriptions?")
    );
    assert!(request.contains(
        "GET /open-apis/task/v2/tasklists/tasklist-1/activity_subscriptions/activity-1?"
    ));
    assert!(request.contains(
        "PATCH /open-apis/task/v2/tasklists/tasklist-1/activity_subscriptions/activity-1?"
    ));
    assert!(
        request.contains("GET /open-apis/task/v2/tasklists/tasklist-1/activity_subscriptions?")
    );
    assert!(request.contains("limit=50"));
    assert!(request.contains("user_id_type=open_id"));
}

#[tokio::test]
async fn tasklist_search_uses_user_id_array_and_creation_time_across_pages() {
    let (addr, _server, requests) = mock_server_with_requests(vec![
        success(json!({"items":[],"has_more":true,"page_token":"next","notice":"partial"})),
        success(json!({"items":[{"id":"list","meta_data":{"app_link":"link"}}],"total":1})),
        success(json!({"has_more":true})),
    ])
    .await;
    let client = client_for(addr);
    let option = RequestOption {
        user_access_token: Some("user".into()),
        ..Default::default()
    };
    let query = SearchTasklistV2Query::new()
        .creator_ids(&["a", "b"])
        .created_after("2026-01-01T00:00:00Z")
        .user_id_type("union_id")
        .page(PageQuery::new().page_token("seed").page_size(1));
    let lists = client.task_v2().tasklist;
    let mut pages = lists.search_pages(query, &option);
    let first = pages.next().await.unwrap().unwrap().data.unwrap();
    assert_eq!(first.notice.as_deref(), Some("partial"));
    assert_eq!(pages.next_page_token(), Some("next"));
    let last = pages.next().await.unwrap().unwrap().data.unwrap();
    assert!(last.notice.is_none());
    assert_eq!(last.total, Some(1));
    let items = last.items.unwrap();
    assert_eq!(items[0].id.as_deref(), Some("list"));
    assert_eq!(
        items[0].meta_data.as_ref().unwrap().app_link.as_deref(),
        Some("link")
    );
    assert!(pages.next().await.unwrap().is_none());
    let keyword = "清".repeat(50);
    let mut missing = lists.search_pages(SearchTasklistV2Query::new().query(&keyword), &option);
    assert!(matches!(
        missing.next().await,
        Err(LarkError::MissingPageToken)
    ));
    assert!(missing.next().await.unwrap().is_none());
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    let target = "POST /open-apis/task/v2/tasklists/search";
    for (request, token) in requests.iter().zip(["seed", "next"]) {
        check(
            request,
            &format!("{target}?page_size=1&page_token={token}&user_id_type=union_id"),
            "user",
            Some(
                json!({"query":"","filter":{"user_id":["a","b"],"create_time":{"start_time":"2026-01-01T00:00:00Z"}}}),
            ),
        );
    }
    check(&requests[2], target, "user", Some(json!({"query":keyword})));
}

#[tokio::test]
async fn tasklist_search_rejects_invalid_filters_before_io() {
    let (addr, _server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = client_for(addr);
    let option = RequestOption {
        user_access_token: Some("user".into()),
        ..Default::default()
    };
    let query = SearchTasklistV2Query::new();
    let long = "清".repeat(51);
    for invalid in [
        query,
        query.query(&long),
        query.creator_ids(&[]),
        query.creator_ids(&[" "]),
        query.created_before("2026-12-01"),
        query
            .created_after("2026-01-02T00:00:00Z")
            .created_before("2026-01-01T00:00:00Z"),
        query.query("work").page(PageQuery::new().page_size(0)),
    ] {
        assert!(matches!(
            client.task_v2().tasklist.search(&invalid, &option).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    assert!(requests.lock().unwrap().is_empty());
}
