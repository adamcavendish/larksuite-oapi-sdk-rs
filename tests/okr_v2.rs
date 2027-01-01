mod common;

use std::sync::Mutex;

use serde_json::json;
use tracing_subscriber::fmt::MakeWriter;

use common::{
    check, http_response, http_response_with_headers, mock_server_with_requests, success,
};
use larksuite_oapi_sdk_rs::req::RequestOption;
use larksuite_oapi_sdk_rs::service::common::PageQuery;
use larksuite_oapi_sdk_rs::service::okr::v2::{
    CommentAnchor, CommentContent, CommentTarget, CommentUserIdType,
    CreateObjectiveAlignmentReqBody, CreateObjectiveKeyResultReqBody, CreateObjectiveReqBody,
    KeyResultWeight, KeyResultsPositionReqBody, KeyResultsWeightReqBody, ObjectiveWeight,
    ObjectivesPositionReqBody, ObjectivesWeightReqBody, OkrPageQuery, PatchIndicatorReqBody,
    PatchKeyResultReqBody, PatchObjectiveReqBody,
};
use larksuite_oapi_sdk_rs::{AccessTokenType, ApiReq, JsonValue, LarkClient, LarkError, ReqBody};

fn client_for(addr: std::net::SocketAddr) -> LarkClient {
    LarkClient::builder("app_id", "secret")
        .base_url(format!("http://{addr}"))
        .disable_token_cache()
        .build()
        .unwrap()
}

fn tenant_option() -> RequestOption {
    RequestOption {
        tenant_access_token: Some("tenant-token".into()),
        ..Default::default()
    }
}

#[tokio::test]
async fn okr_v2_exposes_every_go_resource_route() {
    let ok = http_response(200, r#"{"code":0,"msg":"ok","data":{}}"#);
    let (addr, _handle, requests) = mock_server_with_requests(vec![ok; 25]).await;
    let client = client_for(addr);
    let okr = client.okr_v2();
    let option = tenant_option();
    let page = OkrPageQuery::new()
        .page_size(Some(20))
        .user_id_type(Some("open_id"));
    let create_objective = CreateObjectiveReqBody {
        deadline: Some("123".into()),
        ..Default::default()
    };
    let patch_objective = PatchObjectiveReqBody {
        score: Some(0.8),
        ..Default::default()
    };
    let mut objective_weight = ObjectiveWeight::default();
    objective_weight.objective_id = Some("obj-1".into());
    objective_weight.weight = Some(1.0);
    let mut key_result_weight = KeyResultWeight::default();
    key_result_weight.key_result_id = Some("kr-1".into());
    key_result_weight.weight = Some(1.0);
    let create_key_result = CreateObjectiveKeyResultReqBody {
        deadline: Some("456".into()),
        ..Default::default()
    };

    okr.okr_alignment.delete("align-1", &option).await.unwrap();
    okr.okr_alignment.get("align-1", &option).await.unwrap();
    okr.okr_category.list(&page, &option).await.unwrap();
    okr.okr_cycle.list(&page, &option).await.unwrap();
    okr.okr_cycle
        .objectives_position(
            "cycle-1",
            &ObjectivesPositionReqBody {
                objective_ids: vec!["obj-1".into()],
            },
            &option,
        )
        .await
        .unwrap();
    okr.okr_cycle
        .objectives_weight(
            "cycle-1",
            &ObjectivesWeightReqBody {
                objective_weights: vec![objective_weight],
            },
            &option,
        )
        .await
        .unwrap();
    okr.okr_cycle_objective
        .create("cycle-1", &create_objective, &option)
        .await
        .unwrap();
    okr.okr_cycle_objective
        .list("cycle-1", &page, &option)
        .await
        .unwrap();
    okr.okr_indicator
        .patch(
            "indicator-1",
            &PatchIndicatorReqBody {
                current_value: Some(2.0),
                ..Default::default()
            },
            &option,
        )
        .await
        .unwrap();
    okr.okr_key_result.delete("kr-1", &option).await.unwrap();
    okr.okr_key_result.get("kr-1", &option).await.unwrap();
    okr.okr_key_result
        .patch(
            "kr-1",
            &PatchKeyResultReqBody {
                score: Some(0.5),
                ..Default::default()
            },
            &option,
        )
        .await
        .unwrap();
    okr.okr_key_result_indicator
        .list("kr-1", &option)
        .await
        .unwrap();
    okr.okr_key_result_progress
        .list("kr-1", &page, &option)
        .await
        .unwrap();
    okr.okr_objective.delete("obj-1", &option).await.unwrap();
    okr.okr_objective.get("obj-1", &option).await.unwrap();
    okr.okr_objective
        .key_results_position(
            "obj-1",
            &KeyResultsPositionReqBody {
                key_result_ids: vec!["kr-1".into()],
                ..Default::default()
            },
            &option,
        )
        .await
        .unwrap();
    okr.okr_objective
        .key_results_weight(
            "obj-1",
            &KeyResultsWeightReqBody {
                key_result_weights: vec![key_result_weight],
                ..Default::default()
            },
            &option,
        )
        .await
        .unwrap();
    okr.okr_objective
        .patch("obj-1", &patch_objective, &option)
        .await
        .unwrap();
    okr.okr_objective_alignment
        .create(
            "obj-1",
            &CreateObjectiveAlignmentReqBody {
                to_entity_type: Some(1),
                to_entity_id: Some("obj-2".into()),
                ..Default::default()
            },
            &option,
        )
        .await
        .unwrap();
    okr.okr_objective_alignment
        .list("obj-1", &page, &option)
        .await
        .unwrap();
    okr.okr_objective_indicator
        .list("obj-1", &option)
        .await
        .unwrap();
    okr.okr_objective_key_result
        .create("obj-1", &create_key_result, &option)
        .await
        .unwrap();
    okr.okr_objective_key_result
        .list("obj-1", &page, &option)
        .await
        .unwrap();
    okr.okr_objective_progress
        .list("obj-1", &page, &option)
        .await
        .unwrap();

    let requests = requests.lock().unwrap().join("\n");
    assert!(!requests.contains("prefer_draft"));
    for path in [
        "/open-apis/okr/v2/alignments/align-1",
        "/open-apis/okr/v2/categories",
        "/open-apis/okr/v2/cycles/cycle-1/objectives",
        "/open-apis/okr/v2/indicators/indicator-1",
        "/open-apis/okr/v2/key_results/kr-1/progresses",
        "/open-apis/okr/v2/objectives/obj-1/alignments",
        "/open-apis/okr/v2/objectives/obj-1/key_results",
        "/open-apis/okr/v2/objectives/obj-1/progresses",
    ] {
        assert!(requests.contains(path), "missing request path {path}");
    }
    assert!(requests.contains("user_id_type=open_id"));
    assert!(requests.contains(r#""objective_ids":["obj-1"]"#));
    assert!(requests.contains(r#""key_result_ids":["kr-1"]"#));
}

#[tokio::test]
async fn okr_v2_iterators_resume_from_page_token() {
    let first = r#"{"code":0,"msg":"ok","data":{"items":[{"objective_id":"obj-1"}],"page_token":"next","has_more":true}}"#;
    let second =
        r#"{"code":0,"msg":"ok","data":{"items":[{"objective_id":"obj-2"}],"has_more":false}}"#;
    let (addr, _handle, requests) =
        mock_server_with_requests(vec![http_response(200, first), http_response(200, second)])
            .await;
    let client = client_for(addr);
    let option = tenant_option();
    let okr = client.okr_v2();
    let mut iterator = okr
        .okr_cycle_objective
        .list_by_iterator("cycle-1", &OkrPageQuery::new().page_size(Some(1)))
        .limit(2);

    assert_eq!(
        iterator
            .next(&option)
            .await
            .unwrap()
            .unwrap()
            .objective_id
            .as_deref(),
        Some("obj-1")
    );
    assert_eq!(
        iterator
            .next(&option)
            .await
            .unwrap()
            .unwrap()
            .objective_id
            .as_deref(),
        Some("obj-2")
    );
    assert!(iterator.next(&option).await.unwrap().is_none());
    assert!(
        requests
            .lock()
            .unwrap()
            .join("\n")
            .contains("page_token=next")
    );
}

// The wire contract distinguishes an omitted draft choice from explicit false.
#[tokio::test]
async fn okr_draft_lists_preserve_optional_query() {
    for choice in [None, Some(false), Some(true)] {
        let ok = http_response(
            200,
            r#"{"code":0,"data":{"indicator":{"indicator_id":"i"}}}"#,
        );
        let (addr, _handle, requests) = mock_server_with_requests(vec![ok; 5]).await;
        let client = client_for(addr);
        let okr = client.okr_v2();
        let option = if choice == Some(true) {
            RequestOption {
                user_access_token: Some("user-token".into()),
                ..Default::default()
            }
        } else {
            tenant_option()
        };
        let page = OkrPageQuery::new().page_size(Some(2));
        okr.okr_cycle_objective
            .list_with_draft("c", &page, choice, &option)
            .await
            .unwrap();
        okr.okr_objective_alignment
            .list_with_draft("o", &page, choice, &option)
            .await
            .unwrap();
        okr.okr_objective_key_result
            .list_with_draft("o", &page, choice, &option)
            .await
            .unwrap();
        assert!(
            okr.okr_key_result_indicator
                .list_with_draft("k", choice, &option)
                .await
                .unwrap()
                .data
                .unwrap()
                .indicator
                .is_some()
        );
        assert!(
            okr.okr_objective_indicator
                .list_with_draft("o", choice, &option)
                .await
                .unwrap()
                .data
                .unwrap()
                .indicator
                .is_some()
        );
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 5);
        for (request, path) in requests.iter().zip([
            "/cycles/c/objectives",
            "/objectives/o/alignments",
            "/objectives/o/key_results",
            "/key_results/k/indicators",
            "/objectives/o/indicators",
        ]) {
            let line = request.lines().next().unwrap();
            assert!(line.starts_with("GET "));
            assert!(line.contains(path));
            match choice {
                None => assert!(!line.contains("prefer_draft")),
                Some(value) => assert!(line.contains(&format!("prefer_draft={value}"))),
            }
            assert!(
                request
                    .to_ascii_lowercase()
                    .contains(if choice == Some(true) {
                        "authorization: bearer user-token"
                    } else {
                        "authorization: bearer tenant-token"
                    })
            );
        }
    }
}

#[tokio::test]
async fn cycle_objective_draft_iterator_keeps_choice_across_pages() {
    for choice in [None, Some(false), Some(true)] {
        let first = http_response(
            200,
            r#"{"code":0,"data":{"items":[{"objective_id":"one"}],"page_token":"next","has_more":true}}"#,
        );
        let second = http_response(
            200,
            r#"{"code":0,"data":{"items":[{"objective_id":"two"}],"has_more":false}}"#,
        );
        let (addr, _handle, requests) = mock_server_with_requests(vec![first, second]).await;
        let client = client_for(addr);
        let okr = client.okr_v2();
        let page = OkrPageQuery::new()
            .page_size(Some(1))
            .page_token(Some("start"))
            .user_id(Some("user"))
            .user_id_type(Some("open_id"));
        let mut iterator = match choice {
            None => okr.okr_cycle_objective.list_by_iterator("c", &page),
            _ => okr
                .okr_cycle_objective
                .list_by_iterator_with_draft("c", &page, choice),
        };
        let option = tenant_option();
        assert_eq!(
            iterator
                .next(&option)
                .await
                .unwrap()
                .unwrap()
                .objective_id
                .as_deref(),
            Some("one")
        );
        assert_eq!(
            iterator
                .next(&option)
                .await
                .unwrap()
                .unwrap()
                .objective_id
                .as_deref(),
            Some("two")
        );
        assert!(iterator.next(&option).await.unwrap().is_none());
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 2);
        for (request, token) in requests.iter().zip(["start", "next"]) {
            let line = request.lines().next().unwrap();
            for value in ["page_size=1", "user_id=user", "user_id_type=open_id"] {
                assert!(line.contains(value));
            }
            assert!(line.contains(&format!("page_token={token}")));
            match choice {
                None => assert!(!line.contains("prefer_draft")),
                Some(value) => assert!(line.contains(&format!("prefer_draft={value}"))),
            }
        }
    }
}

#[tokio::test]
async fn objective_alignment_draft_iterator_keeps_choice_across_pages() {
    for choice in [None, Some(false), Some(true)] {
        let first = http_response(
            200,
            r#"{"code":0,"data":{"items":[{"alignment_id":"one"}],"page_token":"next","has_more":true}}"#,
        );
        let second = http_response(
            200,
            r#"{"code":0,"data":{"items":[{"alignment_id":"two"}],"has_more":false}}"#,
        );
        let (addr, _handle, requests) = mock_server_with_requests(vec![first, second]).await;
        let client = client_for(addr);
        let okr = client.okr_v2();
        let page = OkrPageQuery::new()
            .page_size(Some(1))
            .page_token(Some("start"))
            .user_id(Some("user"))
            .user_id_type(Some("open_id"));
        let mut iterator = match choice {
            None => okr.okr_objective_alignment.list_by_iterator("o", &page),
            _ => okr
                .okr_objective_alignment
                .list_by_iterator_with_draft("o", &page, choice),
        };
        let option = tenant_option();
        assert_eq!(
            iterator
                .next(&option)
                .await
                .unwrap()
                .unwrap()
                .alignment_id
                .as_deref(),
            Some("one")
        );
        assert_eq!(
            iterator
                .next(&option)
                .await
                .unwrap()
                .unwrap()
                .alignment_id
                .as_deref(),
            Some("two")
        );
        assert!(iterator.next(&option).await.unwrap().is_none());
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 2);
        for (request, token) in requests.iter().zip(["start", "next"]) {
            let line = request.lines().next().unwrap();
            for value in ["page_size=1", "user_id=user", "user_id_type=open_id"] {
                assert!(line.contains(value));
            }
            assert!(line.contains(&format!("page_token={token}")));
            match choice {
                None => assert!(!line.contains("prefer_draft")),
                Some(value) => assert!(line.contains(&format!("prefer_draft={value}"))),
            }
        }
    }
}

#[tokio::test]
async fn objective_key_result_draft_iterator_keeps_choice_across_pages() {
    for choice in [None, Some(false), Some(true)] {
        let first = http_response(
            200,
            r#"{"code":0,"data":{"items":[{"key_result_id":"one"}],"page_token":"next","has_more":true}}"#,
        );
        let second = http_response(
            200,
            r#"{"code":0,"data":{"items":[{"key_result_id":"two"}],"has_more":false}}"#,
        );
        let (addr, _handle, requests) = mock_server_with_requests(vec![first, second]).await;
        let client = client_for(addr);
        let okr = client.okr_v2();
        let page = OkrPageQuery::new()
            .page_size(Some(1))
            .page_token(Some("start"))
            .user_id(Some("user"))
            .user_id_type(Some("open_id"));
        let mut iterator = match choice {
            None => okr.okr_objective_key_result.list_by_iterator("o", &page),
            _ => okr
                .okr_objective_key_result
                .list_by_iterator_with_draft("o", &page, choice),
        };
        let option = tenant_option();
        assert_eq!(
            iterator
                .next(&option)
                .await
                .unwrap()
                .unwrap()
                .key_result_id
                .as_deref(),
            Some("one")
        );
        assert_eq!(
            iterator
                .next(&option)
                .await
                .unwrap()
                .unwrap()
                .key_result_id
                .as_deref(),
            Some("two")
        );
        assert!(iterator.next(&option).await.unwrap().is_none());
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 2);
        for (request, token) in requests.iter().zip(["start", "next"]) {
            let line = request.lines().next().unwrap();
            for value in ["page_size=1", "user_id=user", "user_id_type=open_id"] {
                assert!(line.contains(value));
            }
            assert!(line.contains(&format!("page_token={token}")));
            match choice {
                None => assert!(!line.contains("prefer_draft")),
                Some(value) => assert!(line.contains(&format!("prefer_draft={value}"))),
            }
        }
    }
}

#[tokio::test]
async fn okr_draft_list_preserves_service_errors() {
    let (addr, _handle, _) = mock_server_with_requests(vec![http_response(
        200,
        r#"{"code":99991672,"msg":"draft access denied"}"#,
    )])
    .await;
    let client = client_for(addr);
    let error = client
        .okr_v2()
        .okr_objective_indicator
        .list_with_draft("o", Some(true), &tenant_option())
        .await
        .unwrap_err();
    assert!(error.to_string().contains("draft access denied"));
}

fn user_option() -> RequestOption {
    RequestOption {
        user_access_token: Some("user-token".into()),
        ..Default::default()
    }
}

#[tokio::test]
async fn comment_reads_preserve_server_order_rich_content_and_thread_metadata() {
    let rich = json!({"blocks":[{"block_element_type":"future","payload":{"data":[1,2]}}]});
    let item = json!({"id":"9223372036854775807","target":{"target_type":"objective","target_id":"42"},
        "commentator_id":"author","status":"future","create_time":"100","update_time":"120",
        "solver_id":"solver","solved_time":"110","selection":{"id":"s1","selected_text":"目标"},
        "content":rich});
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"items":[item,{"id":"1","ref_comment_id":"9"}],"has_more":true,"page_token":"a+/= #"})),
        success(json!({"items":[],"has_more":false,"page_token":"stale"})),
        success(json!({"comment":item})),
    ]).await;
    let client = client_for(addr);
    let comments = client.okr_v2().comments();
    let target = CommentTarget::Objective("42");
    let first = comments
        .list(target, PageQuery::new(), &tenant_option())
        .await
        .unwrap()
        .data
        .unwrap();
    let entry = &first.items[0];
    assert_eq!(entry.id.as_deref(), Some("9223372036854775807"));
    assert_eq!(entry.status.as_deref(), Some("future"));
    assert_eq!(
        entry.selection.as_ref().unwrap().selected_text.as_deref(),
        Some("目标")
    );
    assert_eq!(entry.selection.as_ref().unwrap().id.as_deref(), Some("s1"));
    assert_eq!(entry.content.as_ref().unwrap().as_value(), &rich);
    assert_eq!(entry.solver_id.as_deref(), Some("solver"));
    assert_eq!(entry.solved_time.as_deref(), Some("110"));
    assert_eq!(first.items[1].ref_comment_id.as_deref(), Some("9"));
    assert!(first.items[1].selection.is_none());
    let next = PageQuery::new()
        .page_size(1)
        .page_token(first.next_page_token());
    let last = comments
        .list(target, next, &user_option())
        .await
        .unwrap()
        .data
        .unwrap();
    assert!(last.items.is_empty());
    assert_eq!(last.next_page_token(), None);
    assert_eq!(last.page_token.as_deref(), Some("stale"));
    let detail = comments
        .user_id_type(CommentUserIdType::UnionId)
        .get("9223372036854775807", &user_option())
        .await
        .unwrap()
        .data
        .unwrap()
        .comment;
    assert_eq!(detail.target.unwrap().target_id.as_deref(), Some("42"));
    assert_eq!(detail.commentator_id.as_deref(), Some("author"));
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    check(
        &requests[0],
        "GET /open-apis/okr/v2/comments?page_size=100&target_id=42&target_type=objective&user_id_type=open_id",
        "tenant-token",
        None,
    );
    check(
        &requests[1],
        "GET /open-apis/okr/v2/comments?page_size=1&page_token=a%2B%2F%3D+%23&target_id=42&target_type=objective&user_id_type=open_id",
        "user-token",
        None,
    );
    check(
        &requests[2],
        "GET /open-apis/okr/v2/comments/9223372036854775807?user_id_type=union_id",
        "user-token",
        None,
    );
    server.abort();
}

#[tokio::test]
async fn comment_reads_share_the_managed_tenant_token() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(
            200,
            r#"{"code":0,"tenant_access_token":"managed","expire":7200}"#,
        ),
        success(json!({"items":[{"id":"10"}]})),
        success(json!({"comment":{"id":"10"}})),
    ])
    .await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .build()
        .unwrap();
    let comments = client.okr_v2().comments();
    let option = RequestOption::default();
    comments
        .list(CommentTarget::Cycle("5"), PageQuery::new(), &option)
        .await
        .unwrap();
    comments.get("10", &option).await.unwrap();
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    assert!(requests[0].starts_with("POST /open-apis/auth/v3/tenant_access_token/internal "));
    check(
        &requests[1],
        "GET /open-apis/okr/v2/comments?page_size=100&target_id=5&target_type=cycle&user_id_type=open_id",
        "managed",
        None,
    );
    check(
        &requests[2],
        "GET /open-apis/okr/v2/comments/10?user_id_type=open_id",
        "managed",
        None,
    );
    server.abort();
}

#[tokio::test]
async fn comment_creation_distinguishes_entities_selections_and_replies() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"comment_id":"10","selection_id":"s1"})),
        success(json!({"comment_id":"11"})),
    ])
    .await;
    let client = client_for(addr);
    let comments = client
        .okr_v2()
        .comments()
        .user_id_type(CommentUserIdType::UserKey);
    let option = user_option();
    let text = CommentContent::Text("改进🌱");
    let paragraph = json!({"blocks":[{"block_element_type":"paragraph","paragraph":{"elements":[
        {"paragraph_element_type":"textRun","text_run":{"text":"改进🌱"}}
    ]}}]});
    let created = comments
        .create(
            CommentTarget::Objective("12"),
            CommentAnchor::SelectedText("现状"),
            text,
            &option,
        )
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(created.comment_id.as_deref(), Some("10"));
    assert_eq!(created.selection_id.as_deref(), Some("s1"));
    let reply = comments
        .create(
            CommentTarget::Objective("12"),
            CommentAnchor::ReplyTo("10"),
            text,
            &option,
        )
        .await
        .unwrap()
        .data
        .unwrap();
    assert!(reply.selection_id.is_none());
    comments
        .create(
            CommentTarget::Cycle("13"),
            CommentAnchor::Entity,
            text,
            &option,
        )
        .await
        .unwrap();
    comments
        .create(
            CommentTarget::Progress("14"),
            CommentAnchor::ReplyTo("11"),
            text,
            &option,
        )
        .await
        .unwrap();
    comments
        .create(
            CommentTarget::KeyResult("15"),
            CommentAnchor::SelectAll,
            text,
            &option,
        )
        .await
        .unwrap();
    let rich: JsonValue =
        json!({"blocks":[{"block_element_type":"paragraph","paragraph":{"elements":[
            {"paragraph_element_type":"textRun","text_run":{"text":"好","style":{"bold":true}}},
            {"paragraph_element_type":"mention","mention":{"user_id":"u1"}}
        ]}}]})
        .into();
    comments
        .create(
            CommentTarget::Objective("16"),
            CommentAnchor::SelectAll,
            CommentContent::RichText(&rich),
            &option,
        )
        .await
        .unwrap();
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 6);
    let expected = [
        json!({"target":{"target_type":"objective","target_id":"12"},"content":paragraph,"selected_text":"现状"}),
        json!({"target":{"target_type":"objective","target_id":"12"},"content":paragraph,"ref_comment_id":"10"}),
        json!({"target":{"target_type":"cycle","target_id":"13"},"content":paragraph}),
        json!({"target":{"target_type":"progress","target_id":"14"},"content":paragraph,"ref_comment_id":"11"}),
        json!({"target":{"target_type":"key_result","target_id":"15"},"content":paragraph,"selected_text":"***"}),
        json!({"target":{"target_type":"objective","target_id":"16"},"content":rich,"selected_text":"********"}),
    ];
    for (request, body) in requests.iter().zip(expected) {
        check(
            request,
            "POST /open-apis/okr/v2/comments?user_id_type=user_key",
            "user-token",
            Some(body),
        );
    }
    server.abort();
}

#[tokio::test]
async fn comment_patch_only_edits_content_and_thread_actions_return_all_changes() {
    let rich: JsonValue =
        json!({"blocks":[{"block_element_type":"paragraph","paragraph":{"elements":[
            {"paragraph_element_type":"textRun","text_run":{"text":"edit","style":{"bold":true}}}
        ]}}]})
        .into();
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"comment":{"id":"10","content":rich,"ref_comment_id":"2"}})),
        success(json!({"affected_comments":[{"id":"10","status":"solved"},{"id":"11","status":"solved"}]})),
        success(json!({"affected_comments":[]})),
        success(json!({})),
    ]).await;
    let client = client_for(addr);
    let comments = client
        .okr_v2()
        .comments()
        .user_id_type(CommentUserIdType::UserId);
    let option = user_option();
    let updated = comments
        .patch("10", CommentContent::RichText(&rich), &option)
        .await
        .unwrap()
        .data
        .unwrap()
        .comment;
    assert_eq!(updated.content.as_ref(), Some(&rich));
    assert_eq!(updated.ref_comment_id.as_deref(), Some("2"));
    let solved = comments
        .solve("10", &option)
        .await
        .unwrap()
        .data
        .unwrap()
        .affected_comments
        .unwrap();
    assert_eq!(solved.len(), 2);
    assert_eq!(solved[1].id.as_deref(), Some("11"));
    assert_eq!(solved[1].status.as_deref(), Some("solved"));
    let reopened = comments.reopen("10", &option).await.unwrap().data.unwrap();
    assert!(reopened.affected_comments.unwrap().is_empty());
    assert!(comments.delete("10", &option).await.unwrap().success());
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 4);
    check(
        &requests[0],
        "PATCH /open-apis/okr/v2/comments/10?user_id_type=user_id",
        "user-token",
        Some(json!({"content":rich})),
    );
    check(
        &requests[1],
        "POST /open-apis/okr/v2/comments/10/solve?user_id_type=user_id",
        "user-token",
        None,
    );
    check(
        &requests[2],
        "POST /open-apis/okr/v2/comments/10/reopen?user_id_type=user_id",
        "user-token",
        None,
    );
    check(
        &requests[3],
        "DELETE /open-apis/okr/v2/comments/10",
        "user-token",
        None,
    );
    server.abort();
}

async fn comment_write_errors(client: &LarkClient, option: &RequestOption) -> [LarkError; 5] {
    let comments = client.okr_v2().comments();
    let text = CommentContent::Text("private-content");
    [
        comments
            .create(
                CommentTarget::Objective("811123"),
                CommentAnchor::SelectedText("private-selection"),
                text,
                option,
            )
            .await
            .unwrap_err(),
        comments.patch("811124", text, option).await.unwrap_err(),
        comments.solve("811124", option).await.unwrap_err(),
        comments.reopen("811124", option).await.unwrap_err(),
        comments.delete("811124", option).await.unwrap_err(),
    ]
}

#[tokio::test]
async fn comment_writes_require_a_user_and_never_replay() {
    for (status, headers, body) in [
        (504, "", ""),
        (429, "", ""),
        (307, "Location: /unexpected-replay\r\n", ""),
        (
            200,
            "Content-Type: application/json\r\nX-Request-Id: safe-id\r\n",
            r#"{"code":99991663,"msg":"private-echo","data":false}"#,
        ),
    ] {
        let (addr, server, requests) =
            mock_server_with_requests(vec![http_response_with_headers(status, headers, body)])
                .await;
        let client = LarkClient::builder("app", "secret")
            .base_url(format!("http://{addr}"))
            .max_attempts(3)
            .build()
            .unwrap();
        for option in [RequestOption::default(), tenant_option()] {
            for error in comment_write_errors(&client, &option).await {
                assert!(matches!(error, LarkError::IllegalParam(_)));
            }
        }
        assert!(requests.lock().unwrap().is_empty());
        for error in comment_write_errors(&client, &user_option()).await {
            assert!(!format!("{error} {error:?}").contains("private-"));
            match status {
                504 => assert!(matches!(
                    error,
                    LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status {
                        status: 504,
                        ..
                    })
                )),
                429 => assert!(matches!(
                    error,
                    LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status {
                        status: 429,
                        ..
                    })
                )),
                307 => assert!(matches!(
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
        assert_eq!(requests.lock().unwrap().len(), 5);
        server.abort();
    }
}

#[tokio::test]
async fn invalid_comment_inputs_and_credentials_never_send_requests() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = client_for(addr);
    let comments = client.okr_v2().comments();
    let mut headers = http::HeaderMap::new();
    headers.insert("Authorization", "Bearer other".parse().unwrap());
    let overridden = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .default_headers(headers.clone())
        .build()
        .unwrap();
    let target = CommentTarget::Cycle("1");
    for (client, option) in [
        (&client, RequestOption::default()),
        (
            &client,
            RequestOption {
                user_access_token: Some(" ".into()),
                ..tenant_option()
            },
        ),
        (
            &client,
            RequestOption {
                headers: Some(headers),
                ..user_option()
            },
        ),
        (
            &client,
            RequestOption {
                file_download: true,
                ..user_option()
            },
        ),
        (
            &client,
            RequestOption {
                app_access_token: Some("app".into()),
                ..Default::default()
            },
        ),
        (&overridden, user_option()),
    ] {
        let reads = client.okr_v2().comments();
        for error in comment_write_errors(client, &option)
            .await
            .into_iter()
            .chain([
                reads
                    .list(target, PageQuery::new(), &option)
                    .await
                    .unwrap_err(),
                reads.get("1", &option).await.unwrap_err(),
            ])
        {
            assert!(matches!(error, LarkError::IllegalParam(_)));
        }
    }
    let option = user_option();
    let text = CommentContent::Text("x");
    for id in ["", "0", "-1", "1/2", "9223372036854775808"] {
        for error in [
            comments.get(id, &option).await.unwrap_err(),
            comments
                .list(CommentTarget::Progress(id), PageQuery::new(), &option)
                .await
                .unwrap_err(),
            comments
                .create(target, CommentAnchor::ReplyTo(id), text, &option)
                .await
                .unwrap_err(),
            comments.patch(id, text, &option).await.unwrap_err(),
            comments.solve(id, &option).await.unwrap_err(),
            comments.reopen(id, &option).await.unwrap_err(),
            comments.delete(id, &option).await.unwrap_err(),
        ] {
            assert!(matches!(error, LarkError::IllegalParam(_)));
        }
    }
    for size in [0, 101] {
        assert!(matches!(
            comments
                .list(target, PageQuery::new().page_size(size), &option)
                .await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    let objective = CommentTarget::Objective("1");
    for (target, anchor) in [
        (target, CommentAnchor::SelectAll),
        (
            CommentTarget::Progress("1"),
            CommentAnchor::SelectedText("x"),
        ),
        (objective, CommentAnchor::Entity),
        (
            CommentTarget::KeyResult("1"),
            CommentAnchor::SelectedText(""),
        ),
    ] {
        assert!(matches!(
            comments.create(target, anchor, text, &option).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    let gallery = json!({"blocks":[{"gallery":{"images":[{"src":"img"}]}}]}).into();
    assert!(matches!(
        comments
            .create(
                objective,
                CommentAnchor::SelectAll,
                CommentContent::RichText(&gallery),
                &option,
            )
            .await,
        Err(LarkError::IllegalParam(_))
    ));
    let empty = json!({"blocks":[]}).into();
    for invalid in [CommentContent::Text("  "), CommentContent::RichText(&empty)] {
        assert!(matches!(
            comments.patch("1", invalid, &option).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

#[tokio::test]
async fn comment_diagnostics_protect_typed_and_raw_identifiers_and_content() {
    static LOGS: Mutex<Vec<u8>> = Mutex::new(Vec::new());
    let _guard = tracing::subscriber::set_default(
        tracing_subscriber::fmt()
            .with_ansi(false)
            .with_max_level(tracing::Level::DEBUG)
            .with_writer(|| LOGS.make_writer())
            .finish(),
    );
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"items":[{"commentator_id":"private-author","content":{"blocks":["private-text"]}}]})),
        success(json!({"comment":"private-invalid"})),
        http_response_with_headers(403, "Content-Type: application/json\r\nX-Request-Id: safe-id\r\n",
            r#"{"code":123,"msg":"private-echo","data":"bad"}"#),
    ]).await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .log_req_at_debug()
        .build()
        .unwrap();
    let comments = client.okr_v2().comments();
    let option = user_option();
    comments
        .list(
            CommentTarget::Cycle("811123"),
            PageQuery::new().page_token("private-cursor"),
            &option,
        )
        .await
        .unwrap();
    let error = comments.get("811124", &option).await.unwrap_err();
    assert!(matches!(error, LarkError::Transport(_)));
    assert!(!format!("{error:?} {error}").contains("private-"));
    for error in comment_write_errors(&client, &option).await {
        assert!(!format!("{error:?} {error}").contains("private-"));
        let LarkError::Api(e) = error else {
            panic!("expected API error")
        };
        assert_eq!(e.code, 123);
        assert_eq!(e.error.unwrap().log_id.as_deref(), Some("safe-id"));
    }
    for path in [
        "/gateway/open-apis/okr/v2/./comments/811124/solve",
        "/gateway/open-apis/okr/v2/comments/811124/extra/%2e%2e/reopen/",
    ] {
        let mut raw = ApiReq::new(http::Method::POST, path);
        raw.body = Some(ReqBody::json(&json!({"content":"private-raw"})).unwrap());
        let error = client
            .raw_request_typed_with_token::<JsonValue>(raw, AccessTokenType::User, &option)
            .await
            .unwrap_err();
        assert!(!format!("{error:?} {error}").contains("private-"));
    }
    assert_eq!(requests.lock().unwrap().len(), 9);
    let captured = LOGS.lock().unwrap();
    let logs = String::from_utf8_lossy(&captured);
    assert!(logs.contains("/comments/:comment_id/solve"));
    assert!(logs.contains("/comments/:comment_id/reopen"));
    assert_eq!(logs.matches("lark.request method=").count(), 9);
    assert!(!logs.contains("private-"));
    assert!(!logs.contains("811123") && !logs.contains("811124"));
    server.abort();
}

#[tokio::test]
async fn unrelated_okr_routes_keep_their_error_details() {
    let (addr, server, _) = mock_server_with_requests(vec![http_response(
        200,
        r#"{"code":123,"msg":"original error"}"#,
    )])
    .await;
    let client = client_for(addr);
    let option = user_option();
    let unrelated = ApiReq::new(http::Method::GET, "/open-apis/okr/v2/comments/1/other");
    let error = client
        .raw_request_typed_with_token::<JsonValue>(unrelated, AccessTokenType::User, &option)
        .await
        .unwrap_err();
    assert!(matches!(error, LarkError::Api(e) if e.msg == "original error"));
    server.abort();
}
