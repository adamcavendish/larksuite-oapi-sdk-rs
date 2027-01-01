mod common;
#[path = "calendar_contact_drive/diagnostics.rs"]
mod diagnostics;
#[path = "calendar_contact_drive/freebusy.rs"]
mod freebusy;
#[path = "calendar_contact_drive/reads.rs"]
mod reads;
#[path = "calendar_contact_drive/user_search.rs"]
mod user_search;
#[path = "calendar_contact_drive/writes.rs"]
mod writes;

use std::net::SocketAddr;

use common::{
    check, http_response, http_response_with_headers, mock_server_with_requests, success,
};
use larksuite_oapi_sdk_rs::service::calendar::{CalendarEventSearchQuery, SearchEventReqBody};
use larksuite_oapi_sdk_rs::service::common::PageQuery;
use larksuite_oapi_sdk_rs::service::contact::{SearchUserQuery, UserProfilesQuery};
use larksuite_oapi_sdk_rs::service::drive::v2::ListSecureLabelsQuery;
use larksuite_oapi_sdk_rs::service::drive::{
    ApplyPermissionMemberReqBody, CommentAnchor, CommentElement, CreateFileCommentV2ReqBody,
    FileComment, FileHistoryQuery, RequestedPermission,
};
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use serde_json::json;

fn client_for(addr: SocketAddr) -> LarkClient {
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

const TEXT: &[CommentElement<'_>] = &[CommentElement::Text { text: "Review" }];

#[tokio::test]
async fn legacy_event_search_comments_and_deletion_keep_their_contracts() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"items":[{"event_id":"evt"}]})),
        success(json!({"comment_id":"old"})),
        http_response(200, r#"{"code":123,"msg":"legacy delete error"}"#),
    ])
    .await;
    let client = client_for(addr);
    let search = SearchEventReqBody {
        query: Some("meeting".into()),
        ..Default::default()
    };
    let page = client
        .calendar()
        .event
        .search("cal", &search, None, None, None, &tenant())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(page.items[0].event_id.as_deref(), Some("evt"));
    let mut body = FileComment::default();
    body.is_whole = Some(true);
    let comment = client
        .drive()
        .file_comment
        .create("doc", "docx", None, &body, &tenant())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(comment.comment_id.as_deref(), Some("old"));
    let error = client
        .drive()
        .file
        .delete("doc", "docx", &tenant())
        .await
        .unwrap_err();
    assert!(matches!(error, LarkError::Api(e) if e.msg == "legacy delete error"));
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    check(
        &requests[2],
        "DELETE /open-apis/drive/v1/files/doc?type=docx",
        "tenant",
        None,
    );
    check(
        &requests[0],
        "POST /open-apis/calendar/v4/calendars/cal/events/search",
        "tenant",
        Some(json!({"query":"meeting"})),
    );
    check(
        &requests[1],
        "POST /open-apis/drive/v1/files/doc/comments?file_type=docx",
        "tenant",
        Some(json!({"is_whole":true})),
    );
    server.abort();
}

#[tokio::test]
async fn invalid_inputs_and_credentials_never_reach_the_network() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .disable_token_cache()
        .build()
        .unwrap();
    let events = client.calendar().event;
    let drive = client.drive();
    let quota = client.drive_v2().quota_details();
    let labels = client.drive_v2().secure_labels();
    let users = client.contact().user;
    let profiles = UserProfilesQuery::new(&["ou"]);
    let contacts = SearchUserQuery::new().query("Alice");
    let search = CalendarEventSearchQuery::new("cal", "q");
    let comment = CreateFileCommentV2ReqBody::new("docx", TEXT);
    let access = ApplyPermissionMemberReqBody::new(RequestedPermission::View);
    let mut headers = http::HeaderMap::new();
    headers.insert("authorization", "Bearer override".parse().unwrap());
    for option in [
        RequestOption::default(),
        RequestOption {
            user_access_token: Some(" ".into()),
            ..tenant()
        },
        RequestOption {
            app_access_token: Some("app".into()),
            ..Default::default()
        },
        RequestOption {
            headers: Some(headers),
            ..user()
        },
        RequestOption {
            file_download: true,
            ..user()
        },
    ] {
        if !option.file_download {
            assert!(matches!(
                drive.file.download_version("doc", "7", &option).await,
                Err(LarkError::IllegalParam(_))
            ));
        }
        for err in [
            users.search(&contacts, &option).await.unwrap_err(),
            users
                .batch_query_profiles(&profiles, &option)
                .await
                .unwrap_err(),
            quota.get("me", &option).await.unwrap_err(),
            drive
                .permission_member
                .apply("doc", "docx", &access, &option)
                .await
                .unwrap_err(),
            labels
                .list(&ListSecureLabelsQuery::new(), &option)
                .await
                .unwrap_err(),
            labels
                .update("doc", "docx", "7", &option)
                .await
                .unwrap_err(),
            drive
                .media
                .preview_result("doc", None, &option)
                .await
                .unwrap_err(),
            drive
                .file
                .history(&FileHistoryQuery::new("doc"), &option)
                .await
                .unwrap_err(),
            drive
                .file
                .revert_version("doc", "7", &option)
                .await
                .unwrap_err(),
            drive
                .file
                .delete_version("doc", "7", &option)
                .await
                .unwrap_err(),
            events.search_event(&search, &option).await.unwrap_err(),
            events.share_info("cal", "evt", &option).await.unwrap_err(),
            drive
                .file
                .update_title("doc", "docx", "title", &option)
                .await
                .unwrap_err(),
            drive
                .file_comment
                .create_v2("doc", &comment, &option)
                .await
                .unwrap_err(),
        ] {
            assert!(matches!(err, LarkError::IllegalParam(_)));
        }
    }
    let managed = client_for(addr);
    for option in [RequestOption::default(), tenant()] {
        assert!(matches!(
            managed.contact().user.search(&contacts, &option).await,
            Err(LarkError::IllegalParam(_))
        ));
        assert!(matches!(
            managed
                .contact()
                .user
                .batch_query_profiles(&profiles, &option)
                .await,
            Err(LarkError::IllegalParam(_))
        ));
        assert!(matches!(
            managed.drive_v2().quota_details().get("me", &option).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    let option = user();
    for err in [
        events.share_info("cal", "..", &option).await.unwrap_err(),
        events
            .search_event(&CalendarEventSearchQuery::new(" ", ""), &option)
            .await
            .unwrap_err(),
        events
            .search_event(&search.page(PageQuery::new().page_size(31)), &option)
            .await
            .unwrap_err(),
        users
            .batch_query_profiles(&UserProfilesQuery::new(&[]), &option)
            .await
            .unwrap_err(),
        users
            .batch_query_profiles(&UserProfilesQuery::new(&["ou", " "]), &option)
            .await
            .unwrap_err(),
        quota.get(".", &option).await.unwrap_err(),
        drive
            .file
            .update_title("doc", "docx", "  ", &option)
            .await
            .unwrap_err(),
        drive
            .file
            .update_title("doc", "", "new", &option)
            .await
            .unwrap_err(),
        drive
            .file_comment
            .create_v2("..", &comment, &option)
            .await
            .unwrap_err(),
        drive
            .file_comment
            .create_v2("doc", &comment.anchor(CommentAnchor::new(" ")), &option)
            .await
            .unwrap_err(),
        drive
            .file_comment
            .create_v2(
                "doc",
                &comment.anchor(CommentAnchor::sheet_cell("sh", 0, 100_001)),
                &option,
            )
            .await
            .unwrap_err(),
    ] {
        assert!(matches!(err, LarkError::IllegalParam(_)));
    }
    let long = "文".repeat(10_000);
    for elements in [
        &[][..],
        &[CommentElement::Text { text: " " }],
        &[CommentElement::MentionUser { mention_user: "" }],
        &[CommentElement::Link {
            link: "file:///tmp/test",
        }],
        &[
            CommentElement::Text { text: &long },
            CommentElement::Text { text: "a" },
        ],
    ] {
        let body = CreateFileCommentV2ReqBody::new("docx", elements);
        assert!(matches!(
            drive.file_comment.create_v2("doc", &body, &option).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}
