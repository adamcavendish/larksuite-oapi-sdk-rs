use std::net::SocketAddr;
use std::time::Duration;

use larksuite_oapi_sdk_rs::service::common::PageQuery;
use larksuite_oapi_sdk_rs::service::im::{
    ChatJoinRequestAction, ChatJoinRequestDecision, ChatJoinRequestStatus,
    ListChatJoinRequestsQuery,
};
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use serde_json::{Value, json};

use crate::common::{
    http_response, http_response_with_headers, mock_server_with_requests, read_request,
};

fn client_for(addr: SocketAddr) -> LarkClient {
    LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .max_attempts(3)
        .build()
        .unwrap()
}

fn user_options() -> RequestOption {
    RequestOption {
        user_access_token: Some("im-user".into()),
        ..RequestOption::default()
    }
}

#[tokio::test]
async fn list_decodes_applicants_and_stops_on_a_terminal_page_with_a_token() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(
            200,
            r#"{"code":0,"data":{"items":[
                {"applicant":{"member_id":"ou_1","member_type":"user","name":"Ada"},
                 "inviter":{"member_type":"bot","app_id":"cli_1"},"reason":"Project chat",
                 "apply_source":"invitation","apply_time":1700000000},
                {"applicant":{"member_type":"user"},"inviter":null}
            ],"page_token":"opaque+/= token","has_more":true,"total":2}}"#,
        ),
        http_response(
            200,
            r#"{"code":0,"data":{"items":[],"page_token":"terminal","has_more":false}}"#,
        ),
    ])
    .await;
    let client = client_for(addr);
    let resource = client.im().chat.join_requests();
    let chat_id = "oc_ /1?".parse().unwrap();
    let query = ListChatJoinRequestsQuery::new(&chat_id).member_id_type("open_id");
    let query = query.page(PageQuery::new().page_size(5));
    let option = user_options();

    let response = resource.list(&query, &option).await.unwrap();
    assert!(response.success());
    let first = response.data.unwrap();
    assert_eq!(first.total, Some(2));
    let items = first.items.as_deref().unwrap();
    let applicant = items[0].applicant.as_ref().unwrap();
    assert_eq!(applicant.member_id.as_deref(), Some("ou_1"));
    assert_eq!(applicant.name.as_deref(), Some("Ada"));
    let inviter = items[0].inviter.as_ref().unwrap();
    assert_eq!(inviter.member_type.as_deref(), Some("bot"));
    assert_eq!(inviter.app_id.valid().map(|id| id.as_str()), Some("cli_1"));
    assert!(inviter.member_id.is_none());
    assert_eq!(items[0].reason.as_deref(), Some("Project chat"));
    assert_eq!(items[0].apply_source.as_deref(), Some("invitation"));
    assert_eq!(items[0].apply_time, Some(1_700_000_000));
    assert!(items[1].inviter.is_none());
    assert!(items[1].applicant.as_ref().unwrap().member_id.is_none());
    assert_eq!(first.next_page_token(), Some("opaque+/= token"));

    let query = query.page(query.page.page_token(first.next_page_token()));
    let last = resource.list(&query, &option).await.unwrap().data.unwrap();
    assert_eq!(last.page_token.as_deref(), Some("terminal"));
    assert_eq!(last.next_page_token(), None);

    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    for (request, cursor) in requests.iter().zip([None, first.next_page_token()]) {
        let mut request_line = request.lines().next().unwrap().split_whitespace();
        assert_eq!(request_line.next(), Some("GET"));
        let target = request_line.next().unwrap();
        let url = url::Url::parse(&format!("http://{addr}{target}")).unwrap();
        assert_eq!(
            url.path(),
            "/open-apis/im/v1/chats/oc_%20%2F1%3F/membership_applications"
        );
        let params: std::collections::HashMap<_, _> = url.query_pairs().collect();
        assert_eq!(
            params.get("member_id_type").map(|p| p.as_ref()),
            Some("open_id")
        );
        assert_eq!(params.get("page_size").map(|p| p.as_ref()), Some("5"));
        assert_eq!(params.get("page_token").map(|p| p.as_ref()), cursor);
        assert!(request.contains("authorization: Bearer im-user"));
    }
    server.abort();
}

#[tokio::test]
async fn handle_preserves_decision_order_and_partial_results() {
    let (addr, server, requests) = mock_server_with_requests(vec![http_response(
        200,
        r#"{"code":0,"data":{"results":[
            {"member_id":"ou_3","action":"approve","result":"success"},
            {"member_id":"ou_1","action":"reject","result":"failed",
             "error_code":"member_not_found","error_message":"Applicant left"},
            {"member_id":"ou_2","action":"approve","result":"already_handled"},
            {"member_id":"ou_4","action":"reject","result":"future_status"}
        ]}}"#,
    )])
    .await;
    let items = [
        ChatJoinRequestDecision::new("ou_3", ChatJoinRequestAction::Approve),
        ChatJoinRequestDecision::new("ou_1", ChatJoinRequestAction::Reject),
        ChatJoinRequestDecision::new("ou_2", ChatJoinRequestAction::Approve),
        ChatJoinRequestDecision::new("ou_4", ChatJoinRequestAction::Reject),
    ];
    let response = client_for(addr)
        .im()
        .chat
        .join_requests()
        .handle(
            &"oc_ /1?".parse().unwrap(),
            Some("open_id"),
            &items,
            &user_options(),
        )
        .await
        .unwrap();
    assert!(response.success());
    let results = response.data.unwrap().results.unwrap();
    assert_eq!(results.len(), items.len());
    for (result, item) in results.iter().zip(items) {
        assert_eq!(result.member_id.as_deref(), Some(item.member_id));
    }
    assert_eq!(results[0].result, Some(ChatJoinRequestStatus::Success));
    assert_eq!(results[1].action.as_deref(), Some("reject"));
    assert_eq!(results[1].result, Some(ChatJoinRequestStatus::Failed));
    assert_eq!(results[1].error_code.as_deref(), Some("member_not_found"));
    assert_eq!(results[1].error_message.as_deref(), Some("Applicant left"));
    assert_eq!(
        results[2].result,
        Some(ChatJoinRequestStatus::AlreadyHandled)
    );
    assert_eq!(
        results[3].result,
        Some(ChatJoinRequestStatus::Other("future_status".into()))
    );

    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    let (headers, body) = requests[0].split_once("\r\n\r\n").unwrap();
    assert!(headers.starts_with(concat!(
        "POST /open-apis/im/v1/chats/oc_%20%2F1%3F/membership_applications/handle",
        "?member_id_type=open_id HTTP/1.1\r\n"
    )));
    assert!(headers.contains("authorization: Bearer im-user"));
    assert_eq!(
        serde_json::from_str::<Value>(body).unwrap(),
        json!({"items":[
            {"member_id":"ou_3","action":"approve"},
            {"member_id":"ou_1","action":"reject"},
            {"member_id":"ou_2","action":"approve"},
            {"member_id":"ou_4","action":"reject"}
        ]})
    );
    server.abort();
}

#[tokio::test]
async fn join_requests_require_a_nonblank_user_token() {
    let (addr, server, requests) =
        mock_server_with_requests(vec![http_response(200, r#"{"code":0}"#)]).await;
    let client = client_for(addr);
    let resource = client.im().chat.join_requests();
    let chat_id = "oc_1".parse().unwrap();
    let query = ListChatJoinRequestsQuery::new(&chat_id);
    let items = [ChatJoinRequestDecision::new(
        "ou_1",
        ChatJoinRequestAction::Approve,
    )];
    for option in [
        RequestOption::default(),
        RequestOption {
            user_access_token: Some(" ".into()),
            ..RequestOption::default()
        },
        RequestOption {
            tenant_access_token: Some("im-tenant".into()),
            ..RequestOption::default()
        },
    ] {
        assert!(matches!(
            resource.list(&query, &option).await,
            Err(LarkError::IllegalParam(_))
        ));
        assert!(matches!(
            resource
                .handle(&"oc_1".parse().unwrap(), None, &items, &option)
                .await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

#[tokio::test]
async fn handle_does_not_follow_redirects_or_retry_a_gateway_timeout() {
    for (status, headers) in [(307, "Location: /unexpected-replay\r\n"), (504, "")] {
        let (addr, server, requests) = mock_server_with_requests(vec![
            http_response_with_headers(status, headers, ""),
            http_response(200, r#"{"code":0}"#),
        ])
        .await;
        let items = [ChatJoinRequestDecision::new(
            "ou_1",
            ChatJoinRequestAction::Reject,
        )];
        let error = client_for(addr)
            .im()
            .chat
            .join_requests()
            .handle(&"oc_1".parse().unwrap(), None, &items, &user_options())
            .await
            .unwrap_err();
        if status == 307 {
            assert!(matches!(
                error,
                LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status {
                    status: 307,
                    ..
                })
            ));
        } else {
            assert!(matches!(
                error,
                LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status {
                    status: 504,
                    ..
                })
            ));
        }
        assert_eq!(requests.lock().unwrap().len(), 1);
        server.abort();
    }
}

#[tokio::test]
async fn handle_sends_once_when_the_client_times_out() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{}", listener.local_addr().unwrap()))
        .max_attempts(3)
        .timeout(Duration::from_millis(200))
        .build()
        .unwrap();
    let server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let mut stream = tokio::io::BufReader::new(stream);
        let request = read_request(&mut stream).await.unwrap();
        assert_eq!(
            request.lines().next(),
            Some("POST /open-apis/im/v1/chats/oc_1/membership_applications/handle HTTP/1.1")
        );
        assert!(
            tokio::time::timeout(Duration::from_millis(500), listener.accept())
                .await
                .is_err()
        );
    });
    let items = [ChatJoinRequestDecision::new(
        "ou_1",
        ChatJoinRequestAction::Approve,
    )];
    let error = client
        .im()
        .chat
        .join_requests()
        .handle(&"oc_1".parse().unwrap(), None, &items, &user_options())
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
