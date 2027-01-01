use larksuite_oapi_sdk_rs::service::calendar::{
    AttendeeIdentity, CheckInTime, CreateAttendeeQuery, CreateAttendeeReqBody, CreateEventQuery,
    CreateEventReqBody, DeleteAttendeeQuery, DeleteAttendeeReqBody, DeleteEventOutcome,
    DeleteEventQuery, EventAttachmentChange, EventAttendee, EventCheckIn, EventWriteOptions,
    Instance, PatchEventQuery, PatchEventReqBody, ReplyEventReqBody, RsvpStatus,
};
use larksuite_oapi_sdk_rs::service::drive::CommentCreationTime;
use larksuite_oapi_sdk_rs::service::wiki::{
    DeleteChildren, DeleteNodeQuery, DriveDestination, MoveDocsToWikiReqBody, Node, WikiMoveOutcome,
};

use super::{
    ApplyPermissionMemberReqBody, CommentAnchor, CommentElement, CreateFileCommentV2ReqBody,
    LarkClient, LarkError, ListSecureLabelsQuery, PageQuery, RequestOption, RequestedPermission,
    TEXT, client_for, json, tenant, user,
};
use crate::common::{
    check, http_response, http_response_with_headers, mock_server_with_requests, success,
};

#[tokio::test]
async fn drive_writes_separate_title_query_from_comment_body_and_preserve_timestamps() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(200, r#"{"code":0}"#),
        success(
            json!({"comment_id":"comment","created_at":"2026-05-20T14:30:00.123Z",
            "reply_id":"7620742045199518919","idempotency_key":"key"}),
        ),
        success(json!({"comment_id":"sheet","created_at":1700000000,"create_time":"other"})),
        success(json!({"comment_id":"base","created_at":null,"create_time":"1710000000"})),
    ])
    .await;
    let client = client_for(addr);
    let drive = client.drive();
    let token = "f /?#%";
    assert!(
        drive
            .file
            .update_title(token, "file", "新标题.txt", &user())
            .await
            .unwrap()
            .success()
    );
    let elements = [
        CommentElement::Text {
            text: " 你好 <world> ",
        },
        CommentElement::MentionUser {
            mention_user: "ou_a",
        },
        CommentElement::Link {
            link: "https://example.org/?a=b&c=d",
        },
    ];
    let extra = r#"{"refer_reply_id":17785864760900000}"#;
    let whole = CreateFileCommentV2ReqBody::new("docx", &elements).extra(extra);
    let created = drive
        .file_comment
        .create_v2(token, &whole, &tenant())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(created.comment_id.as_deref(), Some("comment"));
    assert_eq!(created.reply_id.as_deref(), Some("7620742045199518919"));
    assert_eq!(created.idempotency_key.as_deref(), Some("key"));
    assert!(
        matches!(created.creation_time(), Some(CommentCreationTime::String(s)) if s == "2026-05-20T14:30:00.123Z")
    );
    let sheet = CreateFileCommentV2ReqBody::new("sheet", TEXT)
        .anchor(CommentAnchor::sheet_cell("sh", 0, 0));
    let cell = drive
        .file_comment
        .create_v2("sheet", &sheet, &user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert!(matches!(
        cell.creation_time(),
        Some(CommentCreationTime::Integer(1700000000))
    ));
    let base = CreateFileCommentV2ReqBody::new("bitable", TEXT)
        .anchor(CommentAnchor::base_record("tbl", "rec", "vew"));
    let record = drive
        .file_comment
        .create_v2("base", &base, &user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert!(
        matches!(record.creation_time(), Some(CommentCreationTime::String(s)) if s == "1710000000")
    );
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 4);
    check(
        &requests[0],
        "PATCH /open-apis/drive/v1/files/f%20%2F%3F%23%25?type=file",
        "user",
        Some(json!({"new_title":"新标题.txt"})),
    );
    check(
        &requests[1],
        "POST /open-apis/drive/v1/files/f%20%2F%3F%23%25/new_comments",
        "tenant",
        Some(json!({
            "file_type":"docx","extra":extra,"reply_elements":[
                {"type":"text","text":" 你好 <world> "},{"type":"mention_user","mention_user":"ou_a"},
                {"type":"link","link":"https://example.org/?a=b&c=d"}]
        })),
    );
    for (index, file, kind, anchor) in [
        (
            2,
            "sheet",
            "sheet",
            json!({"block_id":"sh","sheet_row":0,"sheet_col":0}),
        ),
        (
            3,
            "base",
            "bitable",
            json!({"block_id":"tbl","base_record_id":"rec","base_view_id":"vew"}),
        ),
    ] {
        check(
            &requests[index],
            &format!("POST /open-apis/drive/v1/files/{file}/new_comments"),
            "user",
            Some(json!({
                "file_type":kind, "anchor":anchor, "reply_elements":[{"type":"text","text":"Review"}]
            })),
        );
    }
    server.abort();
}

#[tokio::test]
async fn block_comments_count_unicode_characters_across_text_elements() {
    let (addr, server, requests) =
        mock_server_with_requests(vec![success(json!({"comment_id":"block"}))]).await;
    let client = client_for(addr);
    let half = "文".repeat(5_000);
    let elements = [CommentElement::Text { text: &half }; 2];
    let body = CreateFileCommentV2ReqBody::new("docx", &elements).anchor(CommentAnchor::new("blk"));
    client
        .drive()
        .file_comment
        .create_v2("doc", &body, &user())
        .await
        .unwrap();
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    check(
        &requests[0],
        "POST /open-apis/drive/v1/files/doc/new_comments",
        "user",
        Some(json!({
            "file_type":"docx", "anchor":{"block_id":"blk"},
            "reply_elements":[{"type":"text","text":half},{"type":"text","text":half}]
        })),
    );
    server.abort();
}

#[tokio::test]
async fn drive_writes_do_not_retry_redirect_or_refresh_a_rejected_credential() {
    for (status, headers, body) in [
        (504, "", ""),
        (429, "", ""),
        (307, "Location: /unexpected-replay\r\n", ""),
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
        let drive = client.drive();
        let wiki = client.wiki_v2();
        let option = RequestOption::default();
        for error in [
            drive
                .file
                .update_title("doc", "docx", "new", &option)
                .await
                .unwrap_err(),
            drive
                .file_comment
                .create_v2(
                    "doc",
                    &CreateFileCommentV2ReqBody::new("docx", TEXT),
                    &option,
                )
                .await
                .unwrap_err(),
            drive
                .file
                .revert_version("doc", "001", &option)
                .await
                .unwrap_err(),
            drive
                .file
                .delete_version("doc", "002", &option)
                .await
                .unwrap_err(),
            client
                .drive_v2()
                .secure_labels()
                .update("doc", "docx", "007", &user())
                .await
                .unwrap_err(),
            drive
                .permission_member
                .apply(
                    "doc",
                    "docx",
                    &ApplyPermissionMemberReqBody::new(RequestedPermission::View),
                    &user(),
                )
                .await
                .unwrap_err(),
            client
                .wiki_v2()
                .node
                .move_to_drive("node", DriveDestination::Root, &option)
                .await
                .unwrap_err(),
            wiki.node.delete("space", "old", &option).await.unwrap_err(),
            wiki.node
                .delete_with_options(
                    &DeleteNodeQuery::new("space", "node", DeleteChildren::Promote),
                    &option,
                )
                .await
                .unwrap_err(),
            wiki.space.delete("space", &option).await.unwrap_err(),
            wiki.node
                .move_docs_to_wiki("space", &move_body(), &option)
                .await
                .unwrap_err(),
        ] {
            assert!(!format!("{error:?}").contains("private-echo"));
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
                    let LarkError::Api(err) = error else {
                        panic!("missing API error")
                    };
                    assert_eq!(err.code, 99991663);
                    assert_eq!(err.error.unwrap().log_id.as_deref(), Some("safe-id"));
                }
            }
        }
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 12);
        assert!(requests[0].starts_with("POST /open-apis/auth/v3/tenant_access_token/internal "));
        assert!(requests[1].starts_with("PATCH /open-apis/drive/v1/files/doc?type=docx "));
        assert!(requests[2].starts_with("POST /open-apis/drive/v1/files/doc/new_comments "));
        check(
            &requests[3],
            "POST /open-apis/drive/v1/files/doc/revert",
            "managed",
            Some(json!({"version":"001"})),
        );
        check(
            &requests[4],
            "POST /open-apis/drive/v1/files/doc/version_del",
            "managed",
            Some(json!({"version":"002"})),
        );
        check(
            &requests[5],
            "PATCH /open-apis/drive/v2/files/doc/secure_label?type=docx",
            "user",
            Some(json!({"id":"007"})),
        );
        check(
            &requests[6],
            "POST /open-apis/drive/v1/permissions/doc/members/apply?type=docx",
            "user",
            Some(json!({"perm":"view"})),
        );
        check(
            &requests[7],
            "POST /open-apis/wiki/v2/nodes/node/move_wiki_to_docs",
            "managed",
            Some(json!({})),
        );
        check(
            &requests[8],
            "DELETE /open-apis/wiki/v2/spaces/space/nodes/old",
            "managed",
            None,
        );
        check(
            &requests[9],
            "DELETE /open-apis/wiki/v2/spaces/space/nodes/node",
            "managed",
            Some(json!({"obj_type":"wiki","include_children":false})),
        );
        check(
            &requests[10],
            "DELETE /open-apis/wiki/v2/spaces/space",
            "managed",
            None,
        );
        check(
            &requests[11],
            "POST /open-apis/wiki/v2/spaces/space/nodes/move_docs_to_wiki",
            "managed",
            Some(json!({"obj_type":"docx","obj_token":"obj","apply":false})),
        );
        server.abort();
    }
}

#[tokio::test]
async fn comment_links_limit_unicode_characters_before_sending() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = client_for(addr);
    let comments = client.drive().file_comment;
    let prefix = "https://example.org/";
    let limit = format!("{prefix}{}", "文".repeat(2_000 - prefix.len()));
    let elements = [CommentElement::Link { link: &limit }];
    let body = CreateFileCommentV2ReqBody::new("docx", &elements);
    comments.create_v2("doc", &body, &user()).await.unwrap();
    let too_long = format!("{limit}a");
    let elements = [CommentElement::Link { link: &too_long }];
    let body = CreateFileCommentV2ReqBody::new("docx", &elements);
    assert!(matches!(
        comments.create_v2("doc", &body, &user()).await,
        Err(LarkError::IllegalParam(_))
    ));
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    assert!(requests[0].contains(&limit));
    server.abort();
}

#[tokio::test]
async fn version_writes_send_exact_snapshot_ids_and_leave_document_versions_alone() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({})),
        http_response(200, r#"{"code":0}"#),
        success(json!({})),
    ])
    .await;
    let client = client_for(addr);
    let drive = client.drive();
    let file = "文/%?#";
    assert!(
        drive
            .file
            .revert_version(file, "7633658129540910621", &user())
            .await
            .unwrap()
            .success()
    );
    assert!(
        drive
            .file
            .delete_version(file, "0000000000000000012", &tenant())
            .await
            .unwrap()
            .success()
    );
    drive
        .file_version
        .delete("doc", "v7", "docx", None, &tenant())
        .await
        .unwrap();
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    check(
        &requests[0],
        "POST /open-apis/drive/v1/files/%E6%96%87%2F%25%3F%23/revert",
        "user",
        Some(json!({"version":"7633658129540910621"})),
    );
    check(
        &requests[1],
        "POST /open-apis/drive/v1/files/%E6%96%87%2F%25%3F%23/version_del",
        "tenant",
        Some(json!({"version":"0000000000000000012"})),
    );
    check(
        &requests[2],
        "DELETE /open-apis/drive/v1/files/doc/versions/v7?obj_type=docx",
        "tenant",
        None,
    );
    server.abort();
}

#[tokio::test]
async fn secure_label_updates_use_explicit_targets_without_a_list_request() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(200, r#"{"code":0}"#),
        success(json!({})),
    ])
    .await;
    let client = client_for(addr);
    let labels = client.drive_v2().secure_labels();
    let kinds = [
        "docx", "wiki", "doc", "sheet", "file", "bitable", "mindnote", "slides",
    ];
    for kind in kinds {
        assert!(
            labels
                .update("文", kind, " 7217780879644737539 ", &user())
                .await
                .unwrap()
                .success()
        );
    }
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), kinds.len());
    for (request, kind) in requests.iter().zip(kinds) {
        check(
            request,
            &format!("PATCH /open-apis/drive/v2/files/%E6%96%87/secure_label?type={kind}"),
            "user",
            Some(json!({"id":"7217780879644737539"})),
        );
    }
    server.abort();
}

#[tokio::test]
async fn secure_labels_and_permission_requests_reject_invalid_inputs_before_io() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = client_for(addr);
    let labels = client.drive_v2().secure_labels();
    let mut headers = http::HeaderMap::new();
    headers.insert("authorization", "Bearer override".parse().unwrap());
    let overridden = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .default_headers(headers)
        .build()
        .unwrap();
    let query = ListSecureLabelsQuery::new();
    let access = ApplyPermissionMemberReqBody::new(RequestedPermission::Edit);
    for (client, option) in [
        (&client, RequestOption::default()),
        (&client, tenant()),
        (
            &client,
            RequestOption {
                tenant_access_token: Some("tenant".into()),
                ..user()
            },
        ),
        (
            &client,
            RequestOption {
                app_access_token: Some("app".into()),
                ..user()
            },
        ),
        (&overridden, user()),
    ] {
        assert!(matches!(
            client
                .drive()
                .permission_member
                .apply("doc", "docx", &access, &option)
                .await,
            Err(LarkError::IllegalParam(_))
        ));
        let resource = client.drive_v2().secure_labels();
        assert!(matches!(
            resource.list(&query, &option).await,
            Err(LarkError::IllegalParam(_))
        ));
        assert!(matches!(
            resource.update("doc", "docx", "7", &option).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    for invalid in [
        query.page(PageQuery::new().page_size(0)),
        query.page(PageQuery::new().page_size(11)),
        query.lang("fr"),
    ] {
        assert!(matches!(
            labels.list(&invalid, &user()).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    for token in [
        "",
        " ",
        ".",
        "..",
        "a/b",
        "a\\b",
        "a%2Fb",
        "a?b",
        "a#b",
        "https://example.org/docx/file",
        "a\u{202e}b",
    ] {
        assert!(matches!(
            client
                .drive()
                .permission_member
                .apply(token, "file", &access, &user())
                .await,
            Err(LarkError::IllegalParam(_))
        ));
        assert!(matches!(
            labels.update(token, "file", "7", &user()).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    for kind in ["", "folder", "base", "page", "docx?type=apps"] {
        assert!(matches!(
            client
                .drive()
                .permission_member
                .apply("doc", kind, &access, &user())
                .await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    for kind in ["", "apps", "folder", "base"] {
        assert!(matches!(
            labels.update("doc", kind, "7", &user()).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    for id in ["", " ", "Public(D)", "７", "-1", "1.0", "1 2"] {
        assert!(matches!(
            labels.update("doc", "docx", id, &user()).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

#[tokio::test]
async fn permission_requests_preserve_remarks_and_optional_submission_status() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"applied":true})),
        success(json!({"applied":false})),
        success(json!({})),
        http_response(200, r#"{"code":0}"#),
    ])
    .await;
    let client = client_for(addr);
    let members = client.drive().permission_member;
    let option = user();
    let note = " 请审核\n第二行 ";
    let edit = ApplyPermissionMemberReqBody::new(RequestedPermission::Edit).remark(note);
    let view = ApplyPermissionMemberReqBody::new(RequestedPermission::View);
    let kinds = [
        "apps", "docx", "wiki", "sheet", "doc", "file", "bitable", "mindnote", "slides",
    ];
    for (i, kind) in kinds.iter().enumerate() {
        let body = match i {
            0 => edit,
            1 => edit.remark(""),
            _ => view,
        };
        let response = members.apply("文", kind, &body, &option).await.unwrap();
        assert!(response.success());
        match i {
            0 => assert_eq!(response.data.unwrap().applied, Some(true)),
            1 => assert_eq!(response.data.unwrap().applied, Some(false)),
            2 => assert!(response.data.unwrap().applied.is_none()),
            _ => assert!(response.data.is_none()),
        }
    }
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), kinds.len());
    for (i, kind) in kinds.iter().enumerate() {
        let expected = match i {
            0 => json!({"perm":"edit","remark":note}),
            1 => json!({"perm":"edit"}),
            _ => json!({"perm":"view"}),
        };
        check(
            &requests[i],
            &format!("POST /open-apis/drive/v1/permissions/%E6%96%87/members/apply?type={kind}"),
            "user",
            Some(expected),
        );
    }
    server.abort();
}

#[tokio::test]
async fn wiki_moves_require_an_explicit_destination_and_leave_task_reads_to_the_caller() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"task_id":"signed/+%="})),
        success(json!({"task_id":"second"})),
    ])
    .await;
    let client = client_for(addr);
    let nodes = client.wiki_v2().node;
    // The transport gives an explicit user token precedence on dual-token endpoints.
    let both = RequestOption {
        tenant_access_token: Some("tenant".into()),
        ..user()
    };
    let response = nodes
        .move_to_drive("文", DriveDestination::Folder("fld"), &both)
        .await
        .unwrap();
    assert_eq!(response.data.unwrap().task_id, "signed/+%=");
    nodes
        .move_to_drive("node", DriveDestination::Root, &tenant())
        .await
        .unwrap();
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    check(
        &requests[0],
        "POST /open-apis/wiki/v2/nodes/%E6%96%87/move_wiki_to_docs",
        "user",
        Some(json!({"folder_token":"fld"})),
    );
    check(
        &requests[1],
        "POST /open-apis/wiki/v2/nodes/node/move_wiki_to_docs",
        "tenant",
        Some(json!({})),
    );
    server.abort();
}

#[tokio::test]
async fn wiki_move_validation_never_falls_back_to_root_or_looks_up_a_token() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = client_for(addr);
    let wiki = client.wiki_v2();
    let option = RequestOption::default();
    for token in [
        "",
        " ",
        ".",
        "..",
        "private/part",
        "private%2Ftoken",
        "private?query",
        "private\u{202e}token",
    ] {
        for err in [
            wiki.node
                .move_to_drive(token, DriveDestination::Root, &option)
                .await
                .unwrap_err(),
            wiki.node
                .move_to_drive("node", DriveDestination::Folder(token), &option)
                .await
                .unwrap_err(),
        ] {
            assert!(matches!(err, LarkError::IllegalParam(_)));
            assert!(!format!("{err} {err:?}").contains("private"));
        }
    }
    for id in ["", " ", ".", ".."] {
        assert!(matches!(
            wiki.task.get_move_to_drive(id, &option).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    let mut headers = http::HeaderMap::new();
    headers.insert("authorization", "Bearer override".parse().unwrap());
    let overridden = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .default_headers(headers.clone())
        .build()
        .unwrap();
    let manual = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .disable_token_cache()
        .build()
        .unwrap();
    for (sdk, option) in [
        (&manual, RequestOption::default()),
        (&overridden, user()),
        (
            &client,
            RequestOption {
                headers: Some(headers),
                ..tenant()
            },
        ),
        (
            &client,
            RequestOption {
                file_download: true,
                ..user()
            },
        ),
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
                app_access_token: Some("app".into()),
                ..user()
            },
        ),
    ] {
        for err in [
            sdk.drive().meta.root_folder(&option).await.unwrap_err(),
            sdk.wiki_v2()
                .space
                .delete("space", &option)
                .await
                .unwrap_err(),
            sdk.wiki_v2()
                .node
                .delete_with_options(
                    &DeleteNodeQuery::new("space", "node", DeleteChildren::Promote),
                    &option,
                )
                .await
                .unwrap_err(),
            sdk.wiki_v2()
                .node
                .move_docs_to_wiki("space", &move_body(), &option)
                .await
                .unwrap_err(),
            sdk.wiki_v2()
                .task
                .get_delete_node("task", &option)
                .await
                .unwrap_err(),
            sdk.wiki_v2()
                .node
                .move_to_drive("node", DriveDestination::Root, &option)
                .await
                .unwrap_err(),
            sdk.wiki_v2()
                .task
                .get_move_to_drive("task", &option)
                .await
                .unwrap_err(),
        ] {
            assert!(matches!(err, LarkError::IllegalParam(_)));
        }
    }
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

#[tokio::test]
async fn wiki_move_rejects_unusable_acknowledgements_without_resubmission() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(200, r#"{"code":0}"#),
        success(json!({})),
        success(json!({"task_id":" "})),
    ])
    .await;
    let client = client_for(addr);
    for _ in 0..3 {
        assert!(
            client
                .wiki_v2()
                .node
                .move_to_drive("node", DriveDestination::Root, &user())
                .await
                .is_err()
        );
    }
    assert_eq!(requests.lock().unwrap().len(), 3);
    server.abort();
}

#[tokio::test]
async fn event_creation_retries_only_with_the_original_query_key() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(504, ""),
        http_response(504, ""),
        success(json!({"event":{"event_id":"one"}})),
    ])
    .await;
    let client = client_for(addr);
    let events = client.calendar().event;
    let body = CreateEventReqBody {
        summary: Some("Review".into()),
        need_notification: Some(false),
        ..Default::default()
    };
    let err = events
        .create("cal", &body, Some("open_id"), &user())
        .await
        .unwrap_err();
    assert!(matches!(
        err,
        LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status { status: 504, .. })
    ));
    assert_eq!(requests.lock().unwrap().len(), 1);
    let query = CreateEventQuery::new("文/%", &body)
        .user_id_type("open_id")
        .idempotency_key("ID +/=?");
    let response = events.create_by_query(&query, &tenant()).await.unwrap();
    assert_eq!(
        response.data.unwrap().event.unwrap().event_id.as_deref(),
        Some("one")
    );
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    let expected = json!({"summary":"Review","need_notification":false});
    check(
        &requests[0],
        "POST /open-apis/calendar/v4/calendars/cal/events?user_id_type=open_id",
        "user",
        Some(expected.clone()),
    );
    for request in &requests[1..] {
        check(
            request,
            "POST /open-apis/calendar/v4/calendars/%E6%96%87%2F%25/events?idempotency_key=ID+%2B%2F%3D%3F&user_id_type=open_id",
            "tenant",
            Some(expected.clone()),
        );
    }
    server.abort();
}

#[tokio::test]
async fn event_creation_never_redirects_or_retries_an_explicit_token_rejection() {
    let redirect = http_response_with_headers(307, "Location: /no-key\r\n", "");
    let (addr, server, requests) = mock_server_with_requests(vec![
        redirect.clone(),
        redirect,
        http_response(200, r#"{"code":99991663,"msg":"expired"}"#),
    ])
    .await;
    let client = client_for(addr);
    let events = client.calendar().event;
    let body = CreateEventReqBody::default();
    let query = CreateEventQuery::new("cal", &body);
    let keyed = query.idempotency_key("stable");
    for create in [query, keyed] {
        let err = events.create_by_query(&create, &user()).await.unwrap_err();
        assert!(matches!(
            err,
            LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status { status: 307, .. })
        ));
    }
    let err = events.create_by_query(&keyed, &user()).await.unwrap_err();
    assert!(matches!(err,LarkError::Api(e) if e.code==99991663));
    assert_eq!(requests.lock().unwrap().len(), 3);
    server.abort();
}

#[tokio::test]
async fn invalid_event_creation_inputs_fail_before_token_lookup() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = client_for(addr);
    let body = CreateEventReqBody::default();
    let query = CreateEventQuery::new("cal", &body);
    for invalid in [
        query.idempotency_key(""),
        query.idempotency_key("  \t　"),
        CreateEventQuery::new("..", &body),
    ] {
        assert!(matches!(
            client
                .calendar()
                .event
                .create_by_query(&invalid, &RequestOption::default())
                .await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

#[tokio::test]
async fn event_writes_keep_rich_fields_in_the_body_and_reuse_them_on_keyed_retry() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(504, ""),
        success(json!({"event":{"event_id":"created"}})),
        success(json!({"event":{"description_rich":"**更新**"}})),
        success(json!({})),
    ])
    .await;
    let client = client_for(addr);
    let events = client.calendar().event;
    let mut settings = EventCheckIn::new(true);
    settings.check_in_start_time = Some(CheckInTime::new("before_event_start", 15));
    settings.check_in_end_time = Some(CheckInTime::new("after_event_start", 0));
    settings.need_notify_attendees = Some(false);
    let changes = [
        EventAttachmentChange::add("new"),
        EventAttachmentChange::remove("old"),
    ];
    let options = EventWriteOptions::new()
        .description_rich("**更新**")
        .source("schedule")
        .attachments(&changes[..1])
        .event_check_in(&settings);
    let create = CreateEventReqBody {
        summary: Some("Review".into()),
        ..Default::default()
    };
    events
        .create_by_query(
            &CreateEventQuery::new("cal", &create)
                .options(options)
                .idempotency_key("key"),
            &user(),
        )
        .await
        .unwrap();
    let patch = PatchEventReqBody {
        need_notification: Some(false),
        ..Default::default()
    };
    let disabled = EventCheckIn::new(false);
    let query = PatchEventQuery::new("a/b", "文/%", &patch)
        .user_id_type("open_id")
        .options(options.attachments(&changes).event_check_in(&disabled));
    let result = events.patch_by_query(&query, &tenant()).await.unwrap();
    assert_eq!(
        result
            .data
            .unwrap()
            .event
            .unwrap()
            .description_rich
            .as_deref(),
        Some("**更新**")
    );
    let plain = PatchEventReqBody {
        description: Some("plain".into()),
        ..Default::default()
    };
    events
        .patch("cal", "evt", &plain, None, &user())
        .await
        .unwrap();
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 4);
    for request in &requests[..2] {
        check(
            request,
            "POST /open-apis/calendar/v4/calendars/cal/events?idempotency_key=key",
            "user",
            Some(json!({
                "summary":"Review","description_rich":"**更新**","source":"schedule",
                "attachments":[{"file_token":"new"}],
                "event_check_in":{"enable_check_in":true,"need_notify_attendees":false,
                    "check_in_start_time":{"time_type":"before_event_start","duration":15},
                    "check_in_end_time":{"time_type":"after_event_start","duration":0}}
            })),
        );
    }
    check(
        &requests[2],
        "PATCH /open-apis/calendar/v4/calendars/a%2Fb/events/%E6%96%87%2F%25?user_id_type=open_id",
        "tenant",
        Some(json!({
            "need_notification":false,"description_rich":"**更新**","source":"schedule",
            "attachments":[{"file_token":"new"},{"file_token":"old","is_deleted":true}],
            "event_check_in":{"enable_check_in":false}
        })),
    );
    check(
        &requests[3],
        "PATCH /open-apis/calendar/v4/calendars/cal/events/evt",
        "user",
        Some(json!({"description":"plain"})),
    );
    server.abort();
}

#[tokio::test]
async fn event_updates_never_replay_notifications_or_follow_redirects() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(504, ""),
        http_response_with_headers(307, "Location: /another-event\r\n", ""),
        http_response(200, r#"{"code":99991663,"msg":"expired"}"#),
    ])
    .await;
    let client = client_for(addr);
    let events = client.calendar().event;
    let body = PatchEventReqBody {
        need_notification: Some(true),
        ..Default::default()
    };
    let query = PatchEventQuery::new("cal", "event", &body);
    assert!(matches!(
        events.patch("cal", "event", &body, None, &user()).await,
        Err(LarkError::Transport(
            larksuite_oapi_sdk_rs::TransportError::Status { status: 504, .. }
        ))
    ));
    let redirect = events.patch_by_query(&query, &tenant()).await.unwrap_err();
    assert!(matches!(
        redirect,
        LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status { status: 307, .. })
    ));
    let expired = events.patch_by_query(&query, &user()).await.unwrap_err();
    assert!(matches!(expired, LarkError::Api(e) if e.code == 99991663));
    assert_eq!(requests.lock().unwrap().len(), 3);
    server.abort();
}

#[tokio::test]
async fn event_write_conflicts_and_invalid_offsets_fail_before_token_lookup() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = client_for(addr);
    let events = client.calendar().event;
    let option = RequestOption::default();
    let create = CreateEventReqBody::default();
    let patch = PatchEventReqBody::default();
    let new = CreateEventQuery::new("cal", &create);
    let update = PatchEventQuery::new("cal", "evt", &patch);
    let rich = EventWriteOptions::new().description_rich("");
    let plain_create = CreateEventReqBody {
        description: Some("text".into()),
        ..Default::default()
    };
    let plain_patch = PatchEventReqBody {
        description: Some("".into()),
        ..Default::default()
    };
    let remove = [EventAttachmentChange::remove("file")];
    for invalid in [
        CreateEventQuery::new("cal", &plain_create).options(rich),
        new.options(EventWriteOptions::new().attachments(&remove)),
    ] {
        assert!(matches!(
            events.create_by_query(&invalid, &option).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    for invalid in [
        PatchEventQuery::new("cal", "evt", &plain_patch).options(rich),
        PatchEventQuery::new(".", "evt", &patch),
        PatchEventQuery::new("cal", "..", &patch),
    ] {
        assert!(matches!(
            events.patch_by_query(&invalid, &option).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    let mut settings = vec![EventCheckIn::default()];
    for (anchor, minutes) in [
        ("before_event_start", 0),
        ("after_event_end", -5),
        ("after_event_start", 10),
        ("unknown", 15),
        ("after_event_start", 15),
        ("after_event_end", 30),
    ] {
        let mut setting = EventCheckIn::new(true);
        setting.check_in_start_time = Some(CheckInTime::new(anchor, minutes));
        setting.check_in_end_time = Some(CheckInTime::new("after_event_start", 15));
        settings.push(setting);
    }
    let blank = [EventAttachmentChange::add("  ")];
    for options in settings
        .iter()
        .map(|setting| EventWriteOptions::new().event_check_in(setting))
        .chain([EventWriteOptions::new().attachments(&blank)])
    {
        assert!(matches!(
            events.create_by_query(&new.options(options), &option).await,
            Err(LarkError::IllegalParam(_))
        ));
        assert!(matches!(
            events
                .patch_by_query(&update.options(options), &option)
                .await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    let mut headers = http::HeaderMap::new();
    headers.insert("authorization", "Bearer override".parse().unwrap());
    for invalid in [
        RequestOption {
            headers: Some(headers),
            ..tenant()
        },
        RequestOption {
            file_download: true,
            ..user()
        },
        RequestOption {
            user_access_token: Some(" ".into()),
            ..Default::default()
        },
    ] {
        assert!(matches!(
            events.patch_by_query(&update, &invalid).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

#[tokio::test]
async fn attendee_creation_returns_the_invitation_ids_in_data_attendees() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(
        json!({"attendees":[{"attendee_id":"invite-1","type":"user","user_id":"u"}]}),
    )])
    .await;
    let mut invitee = EventAttendee::default();
    invitee.user_id = Some("u".into());
    let body = CreateAttendeeReqBody {
        attendees: Some(vec![invitee]),
        ..Default::default()
    };
    let client = client_for(addr);
    let response = client
        .calendar()
        .attendee
        .create("cal", "evt", &body, None, &user())
        .await
        .unwrap();
    let data = response.data.unwrap();
    assert!(data.filtered_users.is_none());
    assert_eq!(data.items.len(), 1);
    assert_eq!(data.items[0].attendee_id.as_deref(), Some("invite-1"));
    check(
        &requests.lock().unwrap()[0],
        "POST /open-apis/calendar/v4/calendars/cal/events/evt/attendees",
        "user",
        Some(json!({"attendees":[{"user_id":"u"}]})),
    );
    server.abort();
}

#[tokio::test]
async fn successful_invitations_keep_filtered_users_separate_from_attendees() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({
        "attendees":[{"attendee_id":"invite","user_id":"ou_a","webinar_role":"speaker"}],
        "filtered_users":[{"user_id":"ou_b","filter_type":"collaboration_permission"}]
    }))])
    .await;
    let client = client_for(addr);
    let mut speaker = EventAttendee::new(AttendeeIdentity::User { user_id: "ou_a" });
    speaker.webinar_role = Some("speaker".into());
    let body = CreateAttendeeReqBody {
        attendees: Some(vec![
            speaker,
            EventAttendee::new(AttendeeIdentity::User { user_id: "ou_b" }),
        ]),
        ..Default::default()
    };
    let response = client
        .calendar()
        .attendee
        .create("cal", "evt", &body, Some("open_id"), &user())
        .await
        .unwrap();
    assert!(response.success());
    let data = response.data.unwrap();
    assert_eq!(data.items.len(), 1);
    assert_eq!(data.items[0].attendee_id.as_deref(), Some("invite"));
    assert_eq!(data.items[0].webinar_role.as_deref(), Some("speaker"));
    let filtered = data.filtered_users.unwrap();
    assert_eq!(filtered.len(), 1);
    assert_eq!(filtered[0].user_id.as_deref(), Some("ou_b"));
    assert_eq!(
        filtered[0].filter_type.as_deref(),
        Some("collaboration_permission")
    );
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    check(
        &requests[0],
        "POST /open-apis/calendar/v4/calendars/cal/events/evt/attendees?user_id_type=open_id",
        "user",
        Some(
            json!({"attendees":[{"type":"user","user_id":"ou_a"},{"type":"user","user_id":"ou_b"}]}),
        ),
    );
    server.abort();
}

#[tokio::test]
async fn invitations_preserve_unknown_reasons_and_explicitly_empty_filter_results() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"filtered_users":[{"user_id":"u","filter_type":"future_rule"}]})),
        success(json!({"attendees":[{"user_id":"u"}],"filtered_users":[]})),
    ])
    .await;
    let client = client_for(addr);
    let attendees = client.calendar().attendee;
    let body = CreateAttendeeReqBody {
        attendees: Some(vec![EventAttendee::new(AttendeeIdentity::User {
            user_id: "u",
        })]),
        ..Default::default()
    };
    let invite = CreateAttendeeQuery::new("cal", "first", &body);
    let response = attendees.create_by_query(&invite, &tenant()).await.unwrap();
    assert!(response.success());
    let data = response.data.unwrap();
    assert!(data.items.is_empty());
    assert_eq!(
        data.filtered_users.unwrap()[0].filter_type.as_deref(),
        Some("future_rule")
    );
    let data = attendees
        .create("cal", "second", &body, None, &tenant())
        .await
        .unwrap()
        .data
        .unwrap();
    assert!(data.filtered_users.unwrap().is_empty());
    assert_eq!(requests.lock().unwrap().len(), 2);
    server.abort();
}

#[tokio::test]
async fn attendee_writes_separate_room_contacts_and_delete_by_mixed_identities() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"attendees":[{"type":"resource","attendee_id":"att","room_id":"r"}]})),
        success(json!({})),
        success(json!({})),
    ])
    .await;
    let client = client_for(addr);
    let attendees = client.calendar().attendee;
    let ids = [
        AttendeeIdentity::User { user_id: "u" },
        AttendeeIdentity::Chat { chat_id: "c" },
        AttendeeIdentity::Resource { room_id: "r" },
        AttendeeIdentity::ThirdParty {
            third_party_email: "guest@example.org",
        },
    ];
    let mut room = EventAttendee::new(ids[2]);
    room.operate_id = Some("operator".into());
    let invite = CreateAttendeeReqBody {
        attendees: Some(vec![room]),
        need_notification: Some(false),
        ..Default::default()
    };
    let create = CreateAttendeeQuery::new("cal/%", "会/1", &invite)
        .user_id_type("open_id")
        .add_operator_to_attendee(false);
    let data = attendees
        .create_by_query(&create, &tenant())
        .await
        .unwrap()
        .data
        .unwrap();
    let remove = DeleteAttendeeReqBody {
        attendee_ids: Some(vec![data.items[0].attendee_id.clone().unwrap()]),
        need_notification: Some(false),
        ..Default::default()
    };
    let query = DeleteAttendeeQuery::new("cal/%", "会/1", &remove)
        .user_id_type("open_id")
        .delete_ids(&ids);
    attendees.delete_by_query(&query, &user()).await.unwrap();
    attendees
        .delete("cal", "evt", &remove, None, &tenant())
        .await
        .unwrap();
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    let path = "POST /open-apis/calendar/v4/calendars/cal%2F%25/events/%E4%BC%9A%2F1/attendees";
    check(
        &requests[0],
        &format!("{path}?user_id_type=open_id"),
        "tenant",
        Some(json!({
            "attendees":[{"type":"resource","room_id":"r","operate_id":"operator"}],
            "need_notification":false, "add_operator_to_attendee":false
        })),
    );
    check(
        &requests[1],
        &format!("{path}/batch_delete?user_id_type=open_id"),
        "user",
        Some(json!({
            "attendee_ids":["att"],"need_notification":false,
            "delete_ids":[{"type":"user","user_id":"u"},{"type":"chat","chat_id":"c"},
                {"type":"resource","room_id":"r"},{"type":"third_party","third_party_email":"guest@example.org"}]
        })),
    );
    check(
        &requests[2],
        "POST /open-apis/calendar/v4/calendars/cal/events/evt/attendees/batch_delete",
        "tenant",
        Some(json!({"attendee_ids":["att"],"need_notification":false})),
    );
    server.abort();
}

#[tokio::test]
async fn attendee_writes_do_not_replay_on_timeout_redirect_or_rejected_token() {
    let responses = [
        http_response(504, ""),
        http_response_with_headers(307, "Location: /other\r\n", ""),
        http_response(200, r#"{"code":99991663,"msg":"expired"}"#),
    ];
    let (addr, server, requests) =
        mock_server_with_requests([responses.clone(), responses].concat()).await;
    let client = client_for(addr);
    let attendees = client.calendar().attendee;
    let ids = [AttendeeIdentity::User { user_id: "u" }];
    let invite = CreateAttendeeReqBody {
        attendees: Some(vec![EventAttendee::new(ids[0])]),
        ..Default::default()
    };
    let remove = DeleteAttendeeReqBody::default();
    let query = DeleteAttendeeQuery::new("cal", "evt", &remove).delete_ids(&ids);
    for create in [true, false] {
        for attempt in 0..3 {
            let error = if create {
                attendees
                    .create("cal", "evt", &invite, None, &user())
                    .await
                    .unwrap_err()
            } else {
                attendees
                    .delete_by_query(&query, &tenant())
                    .await
                    .unwrap_err()
            };
            match attempt {
                0 => assert!(matches!(
                    error,
                    LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status {
                        status: 504,
                        ..
                    })
                )),
                1 => assert!(matches!(
                    error,
                    LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status {
                        status: 307,
                        ..
                    })
                )),
                _ => assert!(matches!(error, LarkError::Api(e) if e.code == 99991663)),
            }
        }
    }
    assert_eq!(requests.lock().unwrap().len(), 6);
    server.abort();
}

#[tokio::test]
async fn attendee_writes_validate_batch_limits_and_identities_before_sending() {
    let (addr, server, requests) =
        mock_server_with_requests(vec![success(json!({"attendees":[]})), success(json!({}))]).await;
    let client = client_for(addr);
    let attendees = client.calendar().attendee;
    let id = AttendeeIdentity::User { user_id: "u" };
    let room = EventAttendee::new(AttendeeIdentity::Resource { room_id: "r" });
    let guest = EventAttendee::new(id);
    let managed = RequestOption::default();
    let mut ambiguous = room.clone();
    ambiguous.chat_id = Some("chat".into());
    let mut mismatch = guest.clone();
    mismatch.type_ = Some("chat".into());
    for invalid in [
        vec![],
        vec![ambiguous],
        vec![mismatch],
        vec![guest.clone(); 1001],
        vec![room.clone(); 101],
        vec![EventAttendee::default()],
        vec![
            guest.clone(),
            EventAttendee::new(AttendeeIdentity::Chat { chat_id: " " }),
        ],
    ] {
        let body = CreateAttendeeReqBody {
            attendees: Some(invalid),
            ..Default::default()
        };
        assert!(matches!(
            attendees.create("cal", "evt", &body, None, &managed).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    let none = DeleteAttendeeReqBody::default();
    let remove = DeleteAttendeeReqBody {
        attendee_ids: Some(vec!["att".into()]),
        ..Default::default()
    };
    let identities = [id; 500];
    let blank = [AttendeeIdentity::ThirdParty {
        third_party_email: " ",
    }];
    for query in [
        DeleteAttendeeQuery::new("cal", "evt", &none),
        DeleteAttendeeQuery::new("cal", "evt", &remove).delete_ids(&identities),
        DeleteAttendeeQuery::new("cal", "evt", &remove).delete_ids(&blank),
        DeleteAttendeeQuery::new("cal", "..", &remove),
    ] {
        assert!(matches!(
            attendees.delete_by_query(&query, &managed).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    let mut batch = vec![room; 100];
    batch.extend(vec![guest; 900]);
    let invite = CreateAttendeeReqBody {
        attendees: Some(batch),
        ..Default::default()
    };
    let mut headers = http::HeaderMap::new();
    headers.insert("authorization", "Bearer override".parse().unwrap());
    for invalid in [
        RequestOption {
            headers: Some(headers),
            ..user()
        },
        RequestOption {
            file_download: true,
            ..tenant()
        },
    ] {
        assert!(matches!(
            attendees
                .create("cal", "evt", &invite, None, &invalid)
                .await,
            Err(LarkError::IllegalParam(_))
        ));
        assert!(matches!(
            attendees
                .delete("cal", "evt", &remove, None, &invalid)
                .await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    assert!(requests.lock().unwrap().is_empty());
    attendees
        .create("cal", "evt", &invite, None, &user())
        .await
        .unwrap();
    attendees
        .delete_by_query(
            &DeleteAttendeeQuery::new("cal", "evt", &remove).delete_ids(&identities[..499]),
            &user(),
        )
        .await
        .unwrap();
    assert_eq!(requests.lock().unwrap().len(), 2);
    server.abort();
}

#[tokio::test]
async fn only_explicit_exception_cleanup_deletes_the_placeholder_without_notifications() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({})); 5]).await;
    let client = client_for(addr);
    let events = client.calendar().event;
    let mut instance = Instance::default();
    instance.event_id = Some("例/%".into());
    instance.recurring_event_id = Some("master".into());
    instance.is_exception = Some(true);
    events
        .delete("cal", "master", None, &tenant())
        .await
        .unwrap();
    events
        .delete("cal", "例/%", Some(true), &user())
        .await
        .unwrap();
    let regular = DeleteEventQuery::new("cal", "normal").need_notification(false);
    let result = events.delete_if_exists(&regular, &user()).await.unwrap();
    assert!(matches!(result, DeleteEventOutcome::Deleted(response) if response.success()));
    for status in ["confirmed", "cancelled"] {
        instance.status = Some(status.into());
        let cleanup = DeleteEventQuery::for_exception_cleanup("c/%", &instance).unwrap();
        events.delete_by_query(&cleanup, &tenant()).await.unwrap();
    }
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 5);
    check(
        &requests[0],
        "DELETE /open-apis/calendar/v4/calendars/cal/events/master",
        "tenant",
        None,
    );
    check(
        &requests[1],
        "DELETE /open-apis/calendar/v4/calendars/cal/events/%E4%BE%8B%2F%25?need_notification=true",
        "user",
        None,
    );
    check(
        &requests[2],
        "DELETE /open-apis/calendar/v4/calendars/cal/events/normal?need_notification=false",
        "user",
        None,
    );
    for request in &requests[3..] {
        check(
            request,
            "DELETE /open-apis/calendar/v4/calendars/c%2F%25/events/%E4%BE%8B%2F%25?delete_exception=true&need_notification=false",
            "tenant",
            None,
        );
    }
    server.abort();
}

#[tokio::test]
async fn only_delete_if_exists_accepts_calendar_code_193003_and_preserves_the_log_id() {
    let gone = |status| {
        http_response_with_headers(
            status,
            "X-Tt-Logid: safe-id\r\n",
            r#"{"code":193003,"msg":"private-echo"}"#,
        )
    };
    let (addr, server, requests) = mock_server_with_requests(vec![
        gone(200),
        gone(400),
        gone(200),
        gone(404),
        http_response(404, r#"{"code":193004,"msg":"event is deleted"}"#),
        gone(200),
    ])
    .await;
    let client = client_for(addr);
    let events = client.calendar().event;
    let query = DeleteEventQuery::new("cal", "evt");
    let err = events
        .delete("cal", "evt", None, &user())
        .await
        .unwrap_err();
    assert!(matches!(err, LarkError::Api(e) if e.code == 193003));
    let err = events.delete_by_query(&query, &tenant()).await.unwrap_err();
    assert!(matches!(err, LarkError::Api(e) if e.code == 193003));
    let instance: Instance =
        serde_json::from_value(json!({"event_id":"ex","is_exception":true})).unwrap();
    let cleanup = DeleteEventQuery::for_exception_cleanup("cal", &instance).unwrap();
    for request in [query, cleanup] {
        let result = events.delete_if_exists(&request, &user()).await.unwrap();
        assert!(!format!("{result:?}").contains("private-"));
        let DeleteEventOutcome::AlreadyDeleted(error) = result else {
            panic!("expected an already deleted event")
        };
        assert_eq!(error.code, 193003);
        assert_eq!(error.error.unwrap().log_id.as_deref(), Some("safe-id"));
    }
    let err = events.delete_if_exists(&query, &user()).await.unwrap_err();
    assert!(matches!(err, LarkError::Api(e) if e.code == 193004));
    let err = events
        .reply(
            "cal",
            "evt",
            &ReplyEventReqBody::new(RsvpStatus::Accept),
            &user(),
        )
        .await
        .unwrap_err();
    assert!(matches!(err, LarkError::Api(e) if e.code == 193003));
    assert_eq!(requests.lock().unwrap().len(), 6);
    server.abort();
}

#[tokio::test]
async fn calendar_reply_encodes_ids_and_sends_only_the_selected_rsvp_status() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({})); 3]).await;
    let client = client_for(addr);
    let events = client.calendar().event;
    for (body, status, option, token) in [
        (
            ReplyEventReqBody::new(RsvpStatus::Accept),
            "accept",
            user(),
            "user",
        ),
        (
            ReplyEventReqBody::new(RsvpStatus::Decline),
            "decline",
            tenant(),
            "tenant",
        ),
        (
            ReplyEventReqBody {
                rsvp_status: Some("tentative".into()),
            },
            "tentative",
            user(),
            "user",
        ),
    ] {
        let reply = events.reply("cal/%", "会/1", &body, &option).await.unwrap();
        assert!(reply.success());
        let requests = requests.lock().unwrap();
        check(
            requests.last().unwrap(),
            "POST /open-apis/calendar/v4/calendars/cal%2F%25/events/%E4%BC%9A%2F1/reply",
            token,
            Some(json!({"rsvp_status":status})),
        );
    }
    assert_eq!(requests.lock().unwrap().len(), 3);
    server.abort();
}

#[tokio::test]
async fn invalid_calendar_deletes_and_replies_fail_before_token_lookup() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = client_for(addr);
    let events = client.calendar().event;
    let managed = RequestOption::default();
    let valid = ReplyEventReqBody::new(RsvpStatus::Tentative);
    for id in ["", " ", ".", ".."] {
        for (calendar, event) in [("cal", id), (id, "evt")] {
            assert!(matches!(
                events.delete(calendar, event, None, &managed).await,
                Err(LarkError::IllegalParam(_))
            ));
            assert!(matches!(
                events.reply(calendar, event, &valid, &managed).await,
                Err(LarkError::IllegalParam(_))
            ));
        }
    }
    for status in [
        None,
        Some(""),
        Some(" accept "),
        Some("needs_action"),
        Some("private-invalid"),
    ] {
        let body = ReplyEventReqBody {
            rsvp_status: status.map(str::to_owned),
        };
        let error = events
            .reply("cal", "evt", &body, &managed)
            .await
            .unwrap_err();
        assert!(matches!(error, LarkError::IllegalParam(_)));
        assert!(!format!("{error:?}").contains("private-"));
    }
    for data in [
        json!({"event_id":"master"}),
        json!({"event_id":"master","is_exception":false}),
        json!({"event_id":"master","is_exception":true,"recurring_event_id":"master"}),
        json!({"is_exception":true}),
        json!({"event_id":"..","is_exception":true}),
    ] {
        let instance: Instance = serde_json::from_value(data).unwrap();
        assert!(matches!(
            DeleteEventQuery::for_exception_cleanup("cal", &instance),
            Err(LarkError::IllegalParam(_))
        ));
    }
    let instance: Instance =
        serde_json::from_value(json!({"is_exception":true,"event_id":"ex"})).unwrap();
    let cleanup = DeleteEventQuery::for_exception_cleanup("cal", &instance).unwrap();
    for notification in [None, Some(true)] {
        assert!(matches!(
            events
                .delete_by_query(&cleanup.need_notification(notification), &managed)
                .await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    let mut headers = http::HeaderMap::new();
    headers.insert("authorization", "Bearer override".parse().unwrap());
    let overridden = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .default_headers(headers.clone())
        .build()
        .unwrap();
    for (sdk, option) in [
        (&overridden, user()),
        (
            &client,
            RequestOption {
                headers: Some(headers),
                ..tenant()
            },
        ),
        (
            &client,
            RequestOption {
                file_download: true,
                ..user()
            },
        ),
        (
            &client,
            RequestOption {
                user_access_token: Some(" ".into()),
                ..tenant()
            },
        ),
    ] {
        let resource = sdk.calendar().event;
        assert!(matches!(
            resource.delete_if_exists(&cleanup, &option).await,
            Err(LarkError::IllegalParam(_))
        ));
        assert!(matches!(
            resource.reply("cal", "evt", &valid, &option).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

#[tokio::test]
async fn calendar_deletes_and_replies_never_replay_or_follow_redirects() {
    let failures = [
        http_response(504, ""),
        http_response_with_headers(307, "Location: /other\r\n", ""),
        http_response(200, r#"{"code":99991663,"msg":"expired"}"#),
    ];
    let (addr, server, requests) =
        mock_server_with_requests([failures.clone(), failures].concat()).await;
    let client = client_for(addr);
    let events = client.calendar().event;
    let query = DeleteEventQuery::new("cal", "evt");
    let reply = ReplyEventReqBody::new(RsvpStatus::Accept);
    for delete in [true, false] {
        for attempt in 0..3 {
            let error = if delete {
                events
                    .delete_if_exists(&query, &tenant())
                    .await
                    .unwrap_err()
            } else {
                events
                    .reply("cal", "evt", &reply, &user())
                    .await
                    .unwrap_err()
            };
            match attempt {
                0 => assert!(matches!(
                    error,
                    LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status {
                        status: 504,
                        ..
                    })
                )),
                1 => assert!(matches!(
                    error,
                    LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status {
                        status: 307,
                        ..
                    })
                )),
                _ => assert!(matches!(error, LarkError::Api(e) if e.code == 99991663)),
            }
        }
    }
    assert_eq!(requests.lock().unwrap().len(), 6);
    server.abort();
}

fn move_body() -> MoveDocsToWikiReqBody {
    MoveDocsToWikiReqBody {
        obj_type: Some("docx".into()),
        obj_token: Some("obj".into()),
        apply: Some(false),
        ..Default::default()
    }
}

#[tokio::test]
async fn wiki_deletions_preserve_the_selected_target_and_never_poll() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"node":{"space_id":"sp/文","node_type":"shortcut","node_token":"link/%","obj_token":"source","obj_type":"docx"}})),
        success(json!({"task_id":"job/part"})),
        success(json!({"task_id":""})),
        success(json!({})),
        success(json!({"task_id":"remove"})),
        http_response(200,r#"{"code":0}"#),
        success(json!({"task_id":"  "})),
    ]).await;
    let client = client_for(addr);
    let wiki = client.wiki_v2();
    let option = user();
    let mut node = wiki
        .space
        .node_by_token("link", &option)
        .await
        .unwrap()
        .data
        .unwrap()
        .node
        .unwrap();
    let children = DeleteChildren::Promote;
    assert!(DeleteNodeQuery::from_node("sp/文", &node, "docx", children).is_err());
    assert!(DeleteNodeQuery::from_node("other", &node, "wiki", children).is_err());
    let query = DeleteNodeQuery::from_node("sp/文", &node, "wiki", children).unwrap();
    let deletion = wiki
        .node
        .delete_with_options(&query, &option)
        .await
        .unwrap();
    assert_eq!(deletion.task_id(), Some("job/part"));
    assert!(!format!("{deletion:?}").contains("job/part"));
    node.node_type = Some("origin".into());
    assert!(DeleteNodeQuery::from_node("sp/文", &node, "sheet", children).is_err());
    let document =
        DeleteNodeQuery::from_node("sp/文", &node, "docx", DeleteChildren::Cascade).unwrap();
    let deletion = wiki
        .node
        .delete_with_options(&document, &tenant())
        .await
        .unwrap();
    assert!(deletion.task_id().is_none());
    let legacy = wiki.node.delete("sp/文", "node/%", &option).await.unwrap();
    assert!(legacy.success());
    assert_eq!(
        wiki.space
            .delete("sp/文", &tenant())
            .await
            .unwrap()
            .task_id(),
        Some("remove")
    );
    assert!(
        wiki.space
            .delete("empty", &option)
            .await
            .unwrap()
            .task_id()
            .is_none()
    );
    assert!(wiki.space.delete("invalid", &option).await.is_err());
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 7);
    check(
        &requests[0],
        "GET /open-apis/wiki/v2/spaces/node_by_token?token=link",
        "user",
        None,
    );
    check(
        &requests[1],
        "DELETE /open-apis/wiki/v2/spaces/sp%2F%E6%96%87/nodes/link%2F%25",
        "user",
        Some(json!({"obj_type":"wiki","include_children":false})),
    );
    check(
        &requests[2],
        "DELETE /open-apis/wiki/v2/spaces/sp%2F%E6%96%87/nodes/source",
        "tenant",
        Some(json!({"obj_type":"docx","include_children":true})),
    );
    check(
        &requests[3],
        "DELETE /open-apis/wiki/v2/spaces/sp%2F%E6%96%87/nodes/node%2F%25",
        "user",
        None,
    );
    check(
        &requests[4],
        "DELETE /open-apis/wiki/v2/spaces/sp%2F%E6%96%87",
        "tenant",
        None,
    );
    server.abort();
}

#[tokio::test]
async fn wiki_invalid_targets_and_task_ids_stop_before_token_lookup() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = client_for(addr);
    let wiki = client.wiki_v2();
    let option = RequestOption::default();
    for id in ["", " ", ".", ".."] {
        let query = DeleteNodeQuery::new("space", id, DeleteChildren::Cascade);
        for err in [
            wiki.node
                .delete_with_options(&query, &option)
                .await
                .unwrap_err(),
            wiki.space.delete(id, &option).await.unwrap_err(),
            wiki.node.delete(id, "node", &option).await.unwrap_err(),
            wiki.node
                .move_docs_to_wiki(id, &move_body(), &option)
                .await
                .unwrap_err(),
            wiki.task.get(id, "move", &option).await.unwrap_err(),
            wiki.task.get_delete_space(id, &option).await.unwrap_err(),
            wiki.task
                .get_move_docs_to_wiki(id, &option)
                .await
                .unwrap_err(),
        ] {
            assert!(matches!(err, LarkError::IllegalParam(_)));
        }
    }
    let mut node = Node::default();
    node.space_id = Some("space".into());
    assert!(DeleteNodeQuery::from_node("space", &node, "wiki", DeleteChildren::Promote).is_err());
    for body in [
        MoveDocsToWikiReqBody {
            obj_type: None,
            ..move_body()
        },
        MoveDocsToWikiReqBody {
            obj_token: None,
            ..move_body()
        },
        MoveDocsToWikiReqBody {
            parent_wiki_token: Some(" ".into()),
            ..move_body()
        },
    ] {
        assert!(matches!(
            wiki.node.move_docs_to_wiki("space", &body, &option).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    assert!(matches!(
        wiki.task.get("task", " ", &option).await,
        Err(LarkError::IllegalParam(_))
    ));
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

#[tokio::test]
async fn wiki_document_move_distinguishes_completion_approval_and_queued_work() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"wiki_token":"done","applied":false})),
        success(json!({"applied":true,"task_id":""})),
        success(json!({"task_id":"job/part"})),
        success(json!({"applied":false,"wiki_token":"","task_id":""})),
        http_response(200, r#"{"code":0}"#),
    ])
    .await;
    let client = client_for(addr);
    let nodes = client.wiki_v2().node;
    let mut body = move_body();
    body.parent_wiki_token = Some("folder".into());
    let done = nodes
        .move_docs_to_wiki("space/%", &body, &user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert!(matches!(
        done.outcome(),
        Some(WikiMoveOutcome::Completed("done"))
    ));
    body.apply = Some(true);
    let approval = nodes
        .move_docs_to_wiki("space", &body, &tenant())
        .await
        .unwrap()
        .data
        .unwrap();
    assert!(matches!(
        approval.outcome(),
        Some(WikiMoveOutcome::ApprovalRequested)
    ));
    let queued = nodes
        .move_docs_to_wiki("space", &move_body(), &user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert!(matches!(
        queued.outcome(),
        Some(WikiMoveOutcome::Queued("job/part"))
    ));
    for _ in 0..2 {
        assert!(
            nodes
                .move_docs_to_wiki("space", &body, &user())
                .await
                .is_err()
        );
    }
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 5);
    check(
        &requests[0],
        "POST /open-apis/wiki/v2/spaces/space%2F%25/nodes/move_docs_to_wiki",
        "user",
        Some(
            json!({"obj_type":"docx","obj_token":"obj","parent_wiki_token":"folder","apply":false}),
        ),
    );
    check(
        &requests[1],
        "POST /open-apis/wiki/v2/spaces/space/nodes/move_docs_to_wiki",
        "tenant",
        Some(
            json!({"obj_type":"docx","obj_token":"obj","parent_wiki_token":"folder","apply":true}),
        ),
    );
    server.abort();
}
