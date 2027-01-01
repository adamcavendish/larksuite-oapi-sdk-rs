mod common;

use std::sync::Mutex;

use common::{
    check, http_response, http_response_with_headers, mock_server_with_requests, success,
};

use larksuite_oapi_sdk_rs::card::v1::{Card, CardDocument, Config, Div, Element, Header, Text};
use larksuite_oapi_sdk_rs::card::v2::{
    Body as V2Body, Card as V2Card, CardDocument as V2CardDocument, Config as V2Config,
    Element as V2Element, Markdown as V2Markdown, ValidationError as V2ValidationError,
};
use larksuite_oapi_sdk_rs::card::{PatchableCard, SendReadyCard};
use larksuite_oapi_sdk_rs::events::im::P2MessageReceiveV1;
use larksuite_oapi_sdk_rs::id::{ChatId, MessageId, PersonId, ThreadId};
use larksuite_oapi_sdk_rs::req::{ReqBody, RequestOption};
use larksuite_oapi_sdk_rs::service::common::PageQuery;
use larksuite_oapi_sdk_rs::service::go_compatibility::GoCompatibilityEndpoint;
use larksuite_oapi_sdk_rs::service::im::v1::{
    ActorId, Attachment, BatchMessageReactionsQuery, BatchQueryChatReqBody, Destination,
    EditableContent, ForwardTarget, GetMessageResourceDownloadQuery, ListMember, ListMessageQuery,
    MentionTarget, MessageCardFormat, MessageReactionQuery, MessageSendMode, MessageType,
    MgetMessageQuery, Operator, OutboundContent, PostBody, PostElement, ReactionType, ReadUser,
    Recipient, RichPost, SearchMessageQuery, SendMessage, UrgentMessageReqBody, UserIdType,
    UserIds, V1,
};
use larksuite_oapi_sdk_rs::service::im::v2::{
    ChatSearchMode, ChatSearchSorter, ChatSearchType, SearchChatV2Query,
};
use larksuite_oapi_sdk_rs::{
    AccessTokenType, ApiReq, LarkClient, LarkError, ResponseFieldFailure, SubmissionState,
};
use serde_json::json;
use tracing_subscriber::fmt::MakeWriter;

fn chat_recipient(id: &str) -> Recipient {
    Recipient::Chat(id.parse().unwrap())
}

fn div(content: impl Into<String>) -> Element {
    Element::Div(Div::new(Text::lark_md(content)))
}

fn v1_document(title: impl Into<String>, content: impl Into<String>) -> CardDocument {
    CardDocument::new(
        Card::new()
            .config(Config::new().update_multi(true))
            .header(Header::new(title))
            .element(div(content)),
    )
    .expect("test Card JSON 1.0 document must be valid")
}

fn client_for(addr: std::net::SocketAddr) -> LarkClient {
    LarkClient::builder("test_app_id", "test_secret")
        .base_url(format!("http://{addr}"))
        .disable_token_cache()
        .build()
        .unwrap()
}

fn create_text(recipient: Recipient) -> SendMessage {
    SendMessage::new(
        Destination::Create(recipient),
        OutboundContent::text("hello"),
    )
}

fn reply_text(id: &str) -> SendMessage {
    SendMessage::new(
        Destination::reply(&id.parse().unwrap()),
        OutboundContent::text("hello"),
    )
}

fn text_write(reply: bool, uuid: Option<&str>) -> SendMessage {
    let message = if reply {
        reply_text("message")
    } else {
        create_text(chat_recipient("oc_target"))
    };
    match uuid {
        Some(key) => message.uuid(key),
        None => message,
    }
}

#[test]
fn received_message_types_preserve_unknown_names() {
    for name in [MessageType::TEXT, "future_type"] {
        let kind: MessageType = serde_json::from_value(json!(name)).unwrap();
        assert_eq!(kind.as_str(), name);
        assert_eq!(json!(kind), name);
    }
}

#[tokio::test]
async fn reply_modes_and_deduplication_keys_match_the_actual_request() {
    let (addr, server, requests) =
        mock_server_with_requests(vec![success(json!({"message_id":"om_ok"}))]).await;
    let client = client_for(addr);
    let parent: MessageId = "om/中%".parse().unwrap();
    for (dest, mode) in [
        (Destination::reply(&parent), None),
        (Destination::reply_normally(&parent), Some(false)),
        (Destination::reply_in_thread(&parent), Some(true)),
    ] {
        let request = SendMessage::new(dest, OutboundContent::text("hello")).uuid("reply-uuid");
        let receipt = client
            .im()
            .message
            .send(&request, &batch_user())
            .await
            .unwrap();
        assert_eq!(receipt.message_id().as_str(), "om_ok");
        assert!(receipt.thread_id().is_none());
        let mut expected =
            json!({"msg_type":"text","content":r#"{"text":"hello"}"#,"uuid":"reply-uuid"});
        if let Some(in_thread) = mode {
            expected["reply_in_thread"] = json!(in_thread);
        }
        let sent = requests.lock().unwrap();
        let wire = sent.last().unwrap();
        check(
            wire,
            "POST /open-apis/im/v1/messages/om%2F%E4%B8%AD%25/reply",
            "batch-user",
            Some(expected),
        );
        assert_eq!(
            request.encoded_len(None).unwrap(),
            wire.split_once("\r\n\r\n").unwrap().1.len()
        );
    }
    assert_eq!(requests.lock().unwrap().len(), 3);
    server.abort();
}

#[tokio::test]
async fn im_writes_retry_after_504_only_with_a_nonblank_uuid() {
    let option = RequestOption {
        user_access_token: Some("test-user".into()),
        ..Default::default()
    };
    for reply in [false, true] {
        for uuid in [None, Some(" "), Some("same-message")] {
            let (addr, handle, requests) = mock_server_with_requests(vec![
                http_response(504, "{}"),
                http_response(200, r#"{"code":0,"data":{"message_id":"msg"}}"#),
            ])
            .await;
            let client = client_for(addr);
            let result = client
                .im()
                .message
                .send(&text_write(reply, uuid), &option)
                .await;
            let requests = requests.lock().unwrap();
            if uuid == Some(" ") {
                assert!(matches!(
                    result,
                    Err(LarkError::IllegalParam(reason)) if reason.field == "uuid"
                ));
                assert!(requests.is_empty());
            } else if uuid == Some("same-message") {
                result.unwrap();
                assert_eq!(requests.len(), 2);
                for request in requests.iter() {
                    let (_, body) = request.split_once("\r\n\r\n").unwrap();
                    assert_eq!(
                        serde_json::from_str::<serde_json::Value>(body).unwrap()["uuid"],
                        "same-message"
                    );
                }
            } else {
                assert!(matches!(
                    result,
                    Err(LarkError::Transport(
                        larksuite_oapi_sdk_rs::TransportError::Status { status: 504, .. }
                    ))
                ));
                assert_eq!(requests.len(), 1);
            }
            handle.abort();
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Forward {
    Message,
    Merge,
    Thread,
}

impl Forward {
    const ALL: [Self; 3] = [Self::Message, Self::Merge, Self::Thread];

    async fn send(
        self,
        im: &V1<'_>,
        uuid: Option<&str>,
        option: &RequestOption,
    ) -> Result<(), LarkError> {
        self.send_to(
            im,
            ForwardTarget::Recipient(&chat_recipient("oc_target")),
            uuid,
            option,
        )
        .await
    }

    async fn send_to(
        self,
        im: &V1<'_>,
        target: ForwardTarget<'_>,
        uuid: Option<&str>,
        option: &RequestOption,
    ) -> Result<(), LarkError> {
        match self {
            Self::Message => im
                .message
                .forward(&"om/中%".parse().unwrap(), target, uuid, option)
                .await
                .map(drop),
            Self::Merge => im
                .message
                .merge_forward(
                    &["first".parse().unwrap(), "second".parse().unwrap()],
                    target,
                    uuid,
                    option,
                )
                .await
                .map(drop),
            Self::Thread => im
                .thread
                .forward(&"omt/中%".parse().unwrap(), target, uuid, option)
                .await
                .map(drop),
        }
    }

    fn response(self) -> String {
        match self {
            Self::Message | Self::Thread => success(json!({"message_id":"forwarded"})),
            Self::Merge => success(json!({"message":{"message_id":"merged"}})),
        }
    }

    fn target(self) -> &'static str {
        match self {
            Self::Message => {
                "POST /open-apis/im/v1/messages/om%2F%E4%B8%AD%25/forward?receive_id_type=chat_id"
            }
            Self::Merge => "POST /open-apis/im/v1/messages/merge_forward?receive_id_type=chat_id",
            Self::Thread => {
                "POST /open-apis/im/v1/threads/omt%2F%E4%B8%AD%25/forward?receive_id_type=chat_id"
            }
        }
    }

    fn body(self) -> serde_json::Value {
        match self {
            Self::Merge => json!({"receive_id":"oc_target","message_id_list":["first","second"]}),
            Self::Message | Self::Thread => json!({"receive_id":"oc_target"}),
        }
    }
}

#[tokio::test]
async fn a_forward_can_target_a_topic_and_must_confirm_consistent_relationships() {
    let thread: ThreadId = "omt_target".parse().unwrap();
    let target = ForwardTarget::Thread(&thread);
    for operation in Forward::ALL {
        let response = |id: &str| {
            let message = json!({"message_id": "om_sent", "thread_id": id});
            match operation {
                Forward::Merge => success(json!({"message": message})),
                Forward::Thread | Forward::Message => success(message),
            }
        };
        let (addr, server, requests) = mock_server_with_requests(vec![
            response("omt_target"),
            response("omt_elsewhere"),
            response("  "),
            response("om_unexpected"),
        ])
        .await;
        let client = client_for(addr);
        let im = client.im();
        let option = batch_user();
        operation
            .send_to(&im, target, Some("first"), &option)
            .await
            .unwrap();
        for (key, expected) in [
            ("second", ResponseFieldFailure::Conflict),
            ("third", ResponseFieldFailure::Invalid),
        ] {
            let error = operation
                .send_to(&im, target, Some(key), &option)
                .await
                .unwrap_err();
            let LarkError::InvalidResponseField { field, reason, .. } = error else {
                panic!("unexpected failure {error:?}");
            };
            assert_eq!(reason, expected);
            assert_eq!(
                field,
                match operation {
                    Forward::Merge => "data.message.thread_id",
                    Forward::Thread | Forward::Message => "data.thread_id",
                }
            );
        }
        let sent = requests.lock().unwrap();
        assert_eq!(sent.len(), 3);
        let mut body = operation.body();
        body["receive_id"] = json!("omt_target");
        for (request, key) in sent.iter().zip(["first", "second", "third"]) {
            let route = operation.target().replace("=chat_id", "=thread_id");
            check(
                request,
                &format!("{route}&uuid={key}"),
                "batch-user",
                Some(body.clone()),
            );
        }
        server.abort();
    }
}

#[tokio::test]
async fn a_merged_forward_checks_the_returned_chat_and_nested_ids() {
    for (message, expected, failure) in [
        (
            json!({"message_id":"om_sent","chat_id":"oc_wrong"}),
            "data.message.chat_id",
            ResponseFieldFailure::Conflict,
        ),
        (
            json!({"message_id":"om_sent","sync_to_chat_info":{"related_message_id":true}}),
            "data.message.sync_to_chat_info.related_message_id",
            ResponseFieldFailure::Invalid,
        ),
    ] {
        let (addr, server, requests) = mock_server_with_requests(vec![
            success(json!({"message": message, "invalid_message_id_list": ["om_err"]})),
            Forward::Merge.response(),
        ])
        .await;
        let error = Forward::Merge
            .send(&client_for(addr).im(), Some("once"), &batch_tenant())
            .await
            .unwrap_err();
        assert!(
            matches!(error, LarkError::InvalidResponseField { field, reason, .. } if field == expected && reason == failure)
        );
        assert_eq!(requests.lock().unwrap().len(), 1);
        server.abort();
    }
}

#[tokio::test]
async fn messages_still_being_sent_remain_unconfirmed() {
    for status in [200, 400] {
        for reply in [true, false] {
            let (addr, server, requests) = mock_server_with_requests(vec![
                http_response_with_headers(
                    status,
                    "Content-Type: application/json\r\nX-Tt-Logid: safe-log\r\n",
                    r#"{"code":230049,"msg":"private-pending","data":"wrong shape"}"#,
                ),
                success(json!({"message_id":"om_duplicate"})),
            ])
            .await;
            let error = client_for(addr)
                .im()
                .message
                .send(&text_write(reply, Some("pending")), &batch_tenant())
                .await
                .unwrap_err();
            assert_eq!(error.submission_state(), SubmissionState::Unconfirmed);
            assert_eq!(error.status(), Some(status));
            assert_eq!(error.api_code(), Some(230049));
            assert_eq!(error.log_id(), Some("safe-log"));
            assert!(!format!("{error:?} {error}").contains("private-"));
            assert_eq!(requests.lock().unwrap().len(), 1);
            server.abort();
        }
    }
}

#[tokio::test]
async fn forwarding_retries_only_the_same_target_with_a_nonblank_uuid() {
    for operation in Forward::ALL {
        for (option, token) in [
            (batch_user(), "batch-user"),
            (batch_tenant(), "batch-tenant"),
        ] {
            for (uuid, query) in [
                (None, ""),
                (Some(" "), "&uuid=+"),
                (Some("stable"), "&uuid=stable"),
            ] {
                let (addr, server, requests) =
                    mock_server_with_requests(vec![http_response(504, "{}"), operation.response()])
                        .await;
                let result = operation.send(&client_for(addr).im(), uuid, &option).await;
                server.abort();
                let sent = requests.lock().unwrap();
                if uuid == Some(" ") {
                    assert!(matches!(
                        result,
                        Err(LarkError::IllegalParam(reason)) if reason.field == "uuid"
                    ));
                    assert!(sent.is_empty());
                } else if uuid == Some("stable") {
                    result.unwrap();
                    assert_eq!(sent.len(), 2);
                } else {
                    assert!(
                        matches!(
                            result,
                            Err(LarkError::Transport(
                                larksuite_oapi_sdk_rs::TransportError::Status { status: 504, .. }
                            ))
                        ),
                        "{operation:?} {uuid:?}: {result:?}"
                    );
                    assert_eq!(sent.len(), 1);
                }
                for request in sent.iter() {
                    check(
                        request,
                        &format!("{}{query}", operation.target()),
                        token,
                        Some(operation.body()),
                    );
                }
            }
        }
    }
}

#[tokio::test]
async fn forwarding_never_follows_redirects_even_with_a_uuid() {
    for operation in Forward::ALL {
        for status in [307, 308] {
            for uuid in [None, Some("stable")] {
                let (addr, server, requests) = mock_server_with_requests(vec![
                    http_response_with_headers(status, "Location: /no-key\r\n", ""),
                    success(json!({})),
                ])
                .await;
                let result = operation
                    .send(&client_for(addr).im(), uuid, &batch_user())
                    .await;
                server.abort();
                assert!(
                    matches!(result, Err(LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status {status: code, ..})) if code == status)
                );
                assert_eq!(requests.lock().unwrap().len(), 1);
            }
        }
    }
}

#[tokio::test]
async fn forwarding_without_uuid_never_refreshes_and_resends_a_rejected_write() {
    for operation in Forward::ALL {
        let (addr, server, requests) = mock_server_with_requests(vec![
            http_response(
                200,
                r#"{"code":0,"tenant_access_token":"first","expire":7200}"#,
            ),
            http_response(401, r#"{"code":99991663,"msg":"invalid token"}"#),
            http_response(
                200,
                r#"{"code":0,"tenant_access_token":"replacement","expire":7200}"#,
            ),
            success(json!({})),
        ])
        .await;
        let client = LarkClient::builder("app", "secret")
            .base_url(format!("http://{addr}"))
            .build()
            .unwrap();
        let result = operation
            .send(&client.im(), None, &RequestOption::default())
            .await;
        server.abort();
        assert!(matches!(result, Err(LarkError::Api(error)) if error.code == 99991663));
        let sent = requests.lock().unwrap();
        assert_eq!(sent.len(), 2);
        check(
            &sent[1],
            operation.target(),
            "first",
            Some(operation.body()),
        );
    }
}

#[tokio::test]
async fn user_send_mode_is_scoped_to_the_handle_and_serialized_in_all_five_bodies() {
    let responses = (0..3)
        .flat_map(|_| {
            [
                success(json!({"message_id":"created"})),
                success(json!({"message_id":"reply"})),
                Forward::Message.response(),
                Forward::Merge.response(),
                Forward::Thread.response(),
            ]
        })
        .collect();
    let (addr, server, requests) = mock_server_with_requests(responses).await;
    let client = client_for(addr);
    let option = batch_user();
    let create = create_text(chat_recipient("oc_target")).uuid("create-id");
    let reply = SendMessage::new(
        Destination::reply_normally(&"om/中%".parse().unwrap()),
        OutboundContent::text("hello"),
    )
    .uuid("reply-id");
    for mode in [
        Some(MessageSendMode::Delegated),
        Some(MessageSendMode::Proactive),
        None,
    ] {
        let im = match mode {
            Some(mode) => client.im().with_send_mode(mode),
            None => client.im(),
        };
        im.message.send(&create, &option).await.unwrap();
        im.message.send(&reply, &option).await.unwrap();
        for operation in Forward::ALL {
            operation.send(&im, Some("stable"), &option).await.unwrap();
        }
    }
    server.abort();
    let sent = requests.lock().unwrap();
    assert_eq!(sent.len(), 15);
    for (group, expected) in
        sent.as_chunks::<5>()
            .0
            .iter()
            .zip([Some("delegated"), Some("proactive"), None])
    {
        let verify = |request: &str, target: &str, mut body: serde_json::Value| {
            if let Some(mode) = expected {
                body["send_mode"] = json!(mode);
            }
            check(request, target, "batch-user", Some(body));
        };
        verify(
            &group[0],
            "POST /open-apis/im/v1/messages?receive_id_type=chat_id",
            json!({
                "receive_id":"oc_target", "msg_type":"text", "content":r#"{"text":"hello"}"#, "uuid":"create-id"
            }),
        );
        verify(
            &group[1],
            "POST /open-apis/im/v1/messages/om%2F%E4%B8%AD%25/reply",
            json!({"reply_in_thread":false, "uuid":"reply-id","msg_type":"text","content":r#"{"text":"hello"}"#}),
        );
        for (request, op) in group[2..].iter().zip(Forward::ALL) {
            verify(request, &format!("{}&uuid=stable", op.target()), op.body());
        }
    }
}

#[tokio::test]
async fn user_send_mode_requires_user_json_before_io() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = client_for(addr);
    let mut headers = http::HeaderMap::new();
    headers.insert("Authorization", "Bearer override".parse().unwrap());
    let overridden = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .default_headers(headers.clone())
        .build()
        .unwrap();
    for (sdk, option) in [
        (&client, RequestOption::default()),
        (&client, batch_tenant()),
        (
            &client,
            RequestOption {
                user_access_token: Some(" ".into()),
                ..batch_tenant()
            },
        ),
        (
            &client,
            RequestOption {
                headers: Some(headers),
                ..batch_user()
            },
        ),
        (
            &client,
            RequestOption {
                file_download: true,
                ..batch_user()
            },
        ),
        (&overridden, batch_user()),
    ] {
        let im = sdk.im().with_send_mode(MessageSendMode::Delegated);
        assert!(matches!(
            im.message
                .send(&create_text(chat_recipient("oc_target")), &option)
                .await,
            Err(LarkError::IllegalParam(_))
        ));
        assert!(matches!(
            im.message.send(&reply_text("om"), &option).await,
            Err(LarkError::IllegalParam(_))
        ));
        for op in Forward::ALL {
            assert!(matches!(
                op.send(&im, None, &option).await,
                Err(LarkError::IllegalParam(_))
            ));
        }
    }
    server.abort();
    assert!(requests.lock().unwrap().is_empty());
}

#[tokio::test]
async fn im_write_ids_must_be_valid_path_segments_before_io() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = client_for(addr);
    let im = client.im();
    let option = batch_user();
    for invalid in ["", " ", ".", ".."] {
        assert!(matches!(
            invalid.parse::<MessageId>(),
            Err(LarkError::IllegalParam(_))
        ));
        assert!(matches!(
            invalid.parse::<ThreadId>(),
            Err(LarkError::IllegalParam(_))
        ));
        assert!(matches!(
            invalid.parse::<ChatId>(),
            Err(LarkError::IllegalParam(_))
        ));
        let message = create_text(Recipient::Email(invalid.to_owned()));
        assert!(matches!(
            im.message.send(&message, &option).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    server.abort();
    assert!(requests.lock().unwrap().is_empty());
}

#[tokio::test]
async fn im_uploads_do_not_replay_after_a_gateway_timeout_redirect_or_token_rejection() {
    for resource in ["files", "images"] {
        for status in [504, 307, 401] {
            let token = |value: &str| {
                http_response(
                    200,
                    &json!({"code":0,"tenant_access_token":value,"expire":7200}).to_string(),
                )
            };
            let failure = match status {
                307 => http_response_with_headers(307, "Location: /unexpected-replay\r\n", ""),
                401 => http_response(401, r#"{"code":99991663,"msg":"invalid token"}"#),
                _ => http_response(504, "{}"),
            };
            let (addr, _server, requests) = mock_server_with_requests(vec![
                token("first"),
                failure,
                token("replacement"),
                success(json!({})),
            ])
            .await;
            let mut builder =
                LarkClient::builder("app", "secret").base_url(format!("http://{addr}"));
            if status == 307 {
                builder = builder.max_attempts(1);
            }
            let client = builder.build().unwrap();
            let option = RequestOption::default();
            let data = b"upload-content".to_vec();
            let result = if resource == "files" {
                client
                    .im()
                    .file
                    .create("stream", "example.txt", None, data, &option)
                    .await
                    .map(|_| ())
            } else {
                client
                    .im()
                    .image
                    .create("message", data, &option)
                    .await
                    .map(|_| ())
            };

            let requests = requests.lock().unwrap();
            assert_eq!(requests.len(), 2, "{resource} after HTTP {status}");
            assert!(requests[0].starts_with("POST /open-apis/auth/v3/"));
            let (headers, body) = requests[1].split_once("\r\n\r\n").unwrap();
            assert_eq!(
                headers.lines().next().unwrap(),
                format!("POST /open-apis/im/v1/{resource} HTTP/1.1")
            );
            assert!(headers.contains("authorization: Bearer first"));
            assert!(body.contains("upload-content"));
            let error = result.unwrap_err();
            match status {
                307 => assert!(matches!(
                    error,
                    LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status {
                        status: 307,
                        ..
                    })
                )),
                401 => assert!(matches!(error, LarkError::Api(error) if error.code == 99991663)),
                _ => assert!(matches!(
                    error,
                    LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status {
                        status: 504,
                        ..
                    })
                )),
            }
        }
    }
}

#[tokio::test]
async fn message_writes_reject_download_mode_and_preserve_platform_errors() {
    let (addr, _server, requests) = mock_server_with_requests(vec![http_response(
        200,
        r#"{"code":230001,"msg":"invalid message"}"#,
    )])
    .await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .max_attempts(2)
        .build()
        .unwrap();
    let invalid = RequestOption {
        file_download: true,
        ..batch_user()
    };
    let body = reply_text("message");
    let im = client.im();
    let result = im.message.send(&body, &invalid).await;
    assert!(matches!(result, Err(LarkError::IllegalParam(_))));
    assert!(requests.lock().unwrap().is_empty());
    let result = im.message.send(&body, &batch_user()).await;
    assert!(matches!(result, Err(LarkError::Api(error)) if error.code == 230001));
    assert_eq!(requests.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn creates_and_replies_reject_redirects_with_or_without_a_key() {
    for uuid in [None, Some("stable")] {
        for reply in [false, true] {
            let (addr, handle, requests) = mock_server_with_requests(vec![
                http_response_with_headers(307, "Location: /unexpected-replay\r\n", ""),
                success(json!({"message_id":"wrong"})),
            ])
            .await;
            let client = client_for(addr);
            let im = client.im();
            let result = im
                .message
                .send(&text_write(reply, uuid), &batch_user())
                .await;
            assert_eq!(result.unwrap_err().status(), Some(307));
            assert_eq!(requests.lock().unwrap().len(), 1);
            handle.abort();
        }
    }
}

#[test]
fn card_document_must_validate_before_an_outbound_transport_can_use_it() {
    let error = V2CardDocument::new(V2Card::new()).unwrap_err();

    assert_eq!(error, V2ValidationError::V2RequiresSharedCard);
}

#[tokio::test]
async fn only_shared_cards_can_be_patched() {
    let (addr, server, requests) =
        mock_server_with_requests(vec![success(json!({"message_id":"sent"}))]).await;
    let client = client_for(addr);
    for update_multi in [None, Some(false)] {
        let mut draft = Card::new();
        draft.config = update_multi.map(|shared| Config::new().update_multi(shared));
        let document = CardDocument::new(draft).unwrap();
        let request = SendMessage::new(
            Destination::Create(chat_recipient("oc_group")),
            OutboundContent::card(&document).unwrap(),
        );
        let receipt = client
            .im()
            .message
            .send(&request, &batch_tenant())
            .await
            .unwrap();
        assert!(matches!(
            client.im().message.patch(receipt.message_id(),&document,&batch_tenant()).await,
            Err(LarkError::IllegalParam(reason)) if reason.field == "config.update_multi"
        ));
    }
    let sent = requests.lock().unwrap();
    assert_eq!(sent.len(), 2);
    for request in sent.iter() {
        assert!(request.starts_with("POST /open-apis/im/v1/messages?receive_id_type=chat_id "));
        let body: serde_json::Value =
            serde_json::from_str(request.split_once("\r\n\r\n").unwrap().1).unwrap();
        assert_eq!(body["receive_id"], "oc_group");
        assert_eq!(body["msg_type"], "interactive");
    }
    server.abort();
}

#[test]
fn card_json_v2_document_can_use_the_same_im_transport_seam() {
    let document = V2CardDocument::new(
        V2Card::new()
            .config(V2Config::new().update_multi())
            .body(V2Body::new().element(V2Element::Markdown(V2Markdown::new("Ready")))),
    )
    .expect("test Card JSON 2.0 document must be valid");

    let _content = OutboundContent::card(&document).unwrap();
    let content: serde_json::Value =
        serde_json::from_str(&document.encoded_content().unwrap()).unwrap();
    assert_eq!(content["schema"], "2.0");
    assert_eq!(content["body"]["elements"][0]["tag"], "markdown");
}

#[tokio::test]
async fn reply_card_then_patch_uses_typed_im_methods() {
    let reply_resp = r#"{"code":0,"msg":"ok","data":{"message_id":"om_live"}}"#;
    let patch_resp = r#"{"code":0,"msg":"ok","data":{}}"#;
    let (addr, _handle, requests) = mock_server_with_requests(vec![
        http_response(200, reply_resp),
        http_response(200, patch_resp),
    ])
    .await;

    let client = client_for(addr);
    let card = v1_document("Working", "Preparing answer");
    let body = SendMessage::new(
        Destination::reply_in_thread(&"om_root".parse().unwrap()),
        OutboundContent::card(&card).unwrap(),
    );
    let sent = client
        .im()
        .message
        .send(&body, &batch_tenant())
        .await
        .unwrap();
    assert_eq!(sent.message_id().as_str(), "om_live");
    let final_card = v1_document("Done", "Final answer");
    let patched = client
        .im()
        .message
        .patch(sent.message_id(), &final_card, &batch_tenant())
        .await
        .unwrap();
    assert!(patched.success());

    {
        let sent = requests.lock().unwrap();
        check(
            &sent[0],
            "POST /open-apis/im/v1/messages/om_root/reply",
            "batch-tenant",
            Some(json!({
                "msg_type":"interactive", "reply_in_thread":true, "content":card.encoded_content().unwrap()
            })),
        );
        check(
            &sent[1],
            "PATCH /open-apis/im/v1/messages/om_live",
            "batch-tenant",
            Some(json!({
                "content":final_card.patch_content().unwrap()
            })),
        );
    }
    let request_dump = requests.lock().unwrap().join("\n---\n");
    assert!(request_dump.contains("POST /open-apis/im/v1/messages/om_root/reply"));
    assert!(request_dump.contains("PATCH /open-apis/im/v1/messages/om_live"));
    assert!(request_dump.contains(r#""reply_in_thread":true"#));
    assert!(request_dump.contains(r#""msg_type":"interactive"#));
    assert!(request_dump.contains("Working"));
    assert!(request_dump.contains("Done"));
}

fn batch_user() -> RequestOption {
    RequestOption {
        user_access_token: Some("batch-user".into()),
        ..Default::default()
    }
}

fn batch_tenant() -> RequestOption {
    RequestOption {
        tenant_access_token: Some("batch-tenant".into()),
        ..Default::default()
    }
}

#[tokio::test]
async fn mget_repeats_ids_and_keeps_partial_results_and_sender_metadata() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"items":[
            {"message_id":"om_z", "sender":{
                "sender_type":"app", "id":"cli_bot", "open_bot_id":"ou_bot",
                "sender_name":"Helper", "sender_i18n_names":{"fr_fr":"Aide","zh_cn":"助手"}
            }, "body":{"content":"raw card"}},
            {"message_id":"om_a+/%", "sender":{"sender_type":"user","id":"ou_a"}}
        ]})),
        success(json!({"items":[]})),
    ])
    .await;
    let client = client_for(addr);
    let messages = client.im().message;
    let query = MgetMessageQuery::new(
        ["om_a+/%", "om_missing", "om_z", "om_z"].map(|id| id.parse().unwrap()),
    )
    .unwrap()
    .with_sender_name(true)
    .raw_card_content(true);
    let items = messages
        .mget(&query, &batch_user())
        .await
        .unwrap()
        .data
        .unwrap()
        .items
        .unwrap();
    assert_eq!(items.len(), 2);
    assert_eq!(
        items[0].message_id.valid().map(|id| id.as_str()),
        Some("om_z")
    );
    assert_eq!(items[0].body.as_ref().unwrap().content(), Some("raw card"));
    let bot = items[0].sender.as_ref().unwrap();
    assert_eq!(bot.id.as_ref().and_then(|id| id.as_str()), Some("cli_bot"));
    assert_eq!(
        bot.open_bot_id.valid().map(|id| id.as_str()),
        Some("ou_bot")
    );
    assert_eq!(bot.sender_name.as_deref(), Some("Helper"));
    assert_eq!(bot.sender_i18n_names.as_ref().unwrap()["fr_fr"], "Aide");
    assert!(items[1].sender.as_ref().unwrap().sender_name.is_none());
    let one = MgetMessageQuery::new(["om_one"].map(|id| id.parse().unwrap())).unwrap();
    let empty = messages
        .mget(&one, &batch_tenant())
        .await
        .unwrap()
        .data
        .unwrap();
    assert!(empty.items.unwrap().is_empty());
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    check(
        &requests[0],
        concat!(
            "GET /open-apis/im/v1/messages/mget?card_msg_content_type=raw_card_content",
            "&message_ids=om_a%2B%2F%25&message_ids=om_missing&message_ids=om_z&message_ids=om_z&with_sender_name=true"
        ),
        "batch-user",
        None,
    );
    check(
        &requests[1],
        "GET /open-apis/im/v1/messages/mget?message_ids=om_one",
        "batch-tenant",
        None,
    );
    server.abort();
}

#[tokio::test]
async fn chat_batch_preserves_input_and_response_order_and_retries_gateway_timeout() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(504, "timeout"),
        success(json!({"items":[
            {"chat_id":"oc_a","chat_mode":"group","name":"Team","owner_id":"ou_owner"},
            {"chat_id":"oc_z","chat_mode":"p2p"}
        ]})),
        success(json!({})),
    ])
    .await;
    let client = client_for(addr);
    let chat = client.im().chat;
    let body = BatchQueryChatReqBody::new(
        ["oc_z", "oc_missing", "oc_a", "oc_z"].map(|id| id.parse().unwrap()),
    )
    .unwrap();
    let items = chat
        .batch_query(&body, &batch_tenant())
        .await
        .unwrap()
        .data
        .unwrap()
        .items
        .unwrap();
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].chat_id.valid().map(|id| id.as_str()), Some("oc_a"));
    assert_eq!(items[0].name.as_deref(), Some("Team"));
    assert_eq!(
        items[0].owner_id.as_ref().and_then(|value| value.as_str()),
        Some("ou_owner")
    );
    assert_eq!(items[1].chat_mode.as_deref(), Some("p2p"));
    let one = BatchQueryChatReqBody::new(["oc_one"].map(|id| id.parse().unwrap())).unwrap();
    let empty = chat
        .batch_query(&one, &batch_user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert!(empty.items.is_none());
    let target = "POST /open-apis/im/v1/chats/batch_query?user_id_type=open_id";
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    for request in &requests[..2] {
        check(
            request,
            target,
            "batch-tenant",
            Some(json!({"chat_ids":["oc_z","oc_missing","oc_a","oc_z"]})),
        );
    }
    check(
        &requests[2],
        target,
        "batch-user",
        Some(json!({"chat_ids":["oc_one"]})),
    );
    server.abort();
}

#[tokio::test]
async fn full_batches_use_one_managed_token_and_one_request_each() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(
            200,
            r#"{"code":0,"tenant_access_token":"managed","expire":7200}"#,
        ),
        success(json!({"items":[]})),
        success(json!({"items":[]})),
    ])
    .await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .build()
        .unwrap();
    let im = client.im();
    let option = RequestOption::default();
    let query = MgetMessageQuery::new((0..50).map(|i| format!("om_{i}").parse().unwrap()))
        .unwrap()
        .with_sender_name(false);
    let body =
        BatchQueryChatReqBody::new((0..50).map(|i| format!("oc_{i}").parse().unwrap())).unwrap();
    im.message.mget(&query, &option).await.unwrap();
    im.chat.batch_query(&body, &option).await.unwrap();
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    assert!(requests[0].starts_with("POST /open-apis/auth/v3/tenant_access_token/internal "));
    assert_eq!(requests[1].matches("message_ids=").count(), 50);
    assert!(requests[1].contains("&with_sender_name=false "));
    assert!(requests[1].contains("authorization: Bearer managed"));
    let ids: Vec<_> = (0..50).map(|i| format!("oc_{i}")).collect();
    check(
        &requests[2],
        "POST /open-apis/im/v1/chats/batch_query?user_id_type=open_id",
        "managed",
        Some(json!({"chat_ids":ids})),
    );
    server.abort();
}

#[test]
fn batch_queries_validate_every_id_and_count_duplicates() {
    for ids in [
        vec![],
        vec!["om_1"; 51],
        vec!["om_1", " "],
        vec!["om_"],
        vec!["oc_wrong"],
    ] {
        assert!(matches!(
            ids.iter()
                .map(|id| id.parse())
                .collect::<Result<Vec<_>, _>>()
                .and_then(MgetMessageQuery::new),
            Err(LarkError::IllegalParam(_))
        ));
    }
    for ids in [
        vec![],
        vec!["oc_1"; 51],
        vec!["oc_1", ""],
        vec!["oc_"],
        vec!["om_wrong"],
    ] {
        assert!(matches!(
            ids.iter()
                .map(|id| id.parse())
                .collect::<Result<Vec<_>, _>>()
                .and_then(BatchQueryChatReqBody::new),
            Err(LarkError::IllegalParam(_))
        ));
    }
}

#[tokio::test]
async fn batch_reads_reject_invalid_credentials_and_download_mode_before_io() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = client_for(addr);
    let mut headers = http::HeaderMap::new();
    headers.insert("Authorization", "Bearer override".parse().unwrap());
    let overridden = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .default_headers(headers.clone())
        .build()
        .unwrap();
    let query = MgetMessageQuery::new(["om_one"].map(|id| id.parse().unwrap())).unwrap();
    let body = BatchQueryChatReqBody::new(["oc_one"].map(|id| id.parse().unwrap())).unwrap();
    let message_id = "om_one".parse().unwrap();
    let reactions =
        BatchMessageReactionsQuery::new([MessageReactionQuery::new(&message_id)]).unwrap();
    for (sdk, option) in [
        (&client, RequestOption::default()),
        (
            &client,
            RequestOption {
                user_access_token: Some(" ".into()),
                ..batch_tenant()
            },
        ),
        (
            &client,
            RequestOption {
                file_download: true,
                ..batch_user()
            },
        ),
        (
            &client,
            RequestOption {
                headers: Some(headers),
                ..batch_tenant()
            },
        ),
        (&overridden, batch_user()),
    ] {
        assert!(matches!(
            sdk.im().message.mget(&query, &option).await,
            Err(LarkError::IllegalParam(_))
        ));
        assert!(matches!(
            sdk.im().chat.batch_query(&body, &option).await,
            Err(LarkError::IllegalParam(_))
        ));
        assert!(matches!(
            sdk.im_v2()
                .chat()
                .search(&SearchChatV2Query::new().query("test"), &option)
                .await,
            Err(LarkError::IllegalParam(_))
        ));
        assert!(matches!(
            sdk.im()
                .message
                .search(&SearchMessageQuery::new("test"), &option)
                .await,
            Err(LarkError::IllegalParam(_))
        ));
        assert!(matches!(
            sdk.im()
                .message_reaction
                .batch_query(&reactions, &option)
                .await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

#[tokio::test]
async fn message_list_options_are_opt_in() {
    let (addr, server, requests) =
        mock_server_with_requests(vec![success(json!({})), success(json!({}))]).await;
    let client = client_for(addr);
    let messages = client.im().message;
    let chat_id = "oc_chat".parse().unwrap();
    let query = ListMessageQuery::chat(&chat_id);
    messages.list_by_query(&query, &batch_user()).await.unwrap();
    messages
        .list_by_query(
            &query
                .with_sender_name(true)
                .card_format(MessageCardFormat::Raw),
            &batch_user(),
        )
        .await
        .unwrap();
    let requests = requests.lock().unwrap();
    check(
        &requests[0],
        "GET /open-apis/im/v1/messages?container_id=oc_chat&container_id_type=chat",
        "batch-user",
        None,
    );
    check(
        &requests[1],
        "GET /open-apis/im/v1/messages?card_msg_content_type=raw_card_content&container_id=oc_chat&container_id_type=chat&with_sender_name=true",
        "batch-user",
        None,
    );
    server.abort();
}

#[tokio::test]
async fn batch_diagnostics_hide_ids_and_bodies_for_typed_and_raw_reads() {
    static LOGS: Mutex<Vec<u8>> = Mutex::new(Vec::new());
    let _guard = tracing::subscriber::set_default(
        tracing_subscriber::fmt()
            .with_ansi(false)
            .with_max_level(tracing::Level::DEBUG)
            .with_writer(|| LOGS.make_writer())
            .finish(),
    );
    let private =
        success(json!({"items":[{"message_id":"om_private-message","name":"private-chat"}]}));
    let rejection = http_response_with_headers(
        200,
        "Content-Type: application/json\r\nX-Request-Id: safe-id\r\n",
        r#"{"code":9499,"msg":"private-echo","data":"private-bad"}"#,
    );
    let mut responses = vec![
        rejection.clone(),
        http_response_with_headers(
            429,
            "Content-Type: application/json\r\nX-Request-Id: safe-id\r\n",
            r#"{"code":99991400,"msg":"private-limit"}"#,
        ),
        success(json!({"items":"private-invalid"})),
        private.clone(),
        private.clone(),
        private,
        success(json!({"items":[]})),
    ];
    responses.extend(vec![rejection; 9]);
    responses.push(success(json!({})));
    let (addr, server, requests) = mock_server_with_requests(responses).await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .log_req_at_debug()
        .build()
        .unwrap();
    let im = client.im();
    let query = MgetMessageQuery::new(["om_private-id"].map(|id| id.parse().unwrap())).unwrap();
    let body = BatchQueryChatReqBody::new(["oc_private-id"].map(|id| id.parse().unwrap())).unwrap();
    let rejected = im.message.mget(&query, &batch_user()).await.unwrap_err();
    let limited = im.chat.batch_query(&body, &batch_user()).await.unwrap_err();
    let malformed = im.chat.batch_query(&body, &batch_user()).await.unwrap_err();
    for error in [&rejected, &limited, &malformed] {
        assert!(!format!("{error:?} {error}").contains("private-"));
    }
    let LarkError::Api(error) = rejected else {
        panic!("expected platform error")
    };
    assert_eq!(error.code, 9499);
    assert_eq!(error.error.unwrap().log_id.as_deref(), Some("safe-id"));
    assert!(matches!(
        limited,
        LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status { status: 429, .. })
    ));
    assert!(limited.to_string().contains("99991400"));
    assert!(limited.to_string().contains("safe-id"));
    assert!(matches!(malformed, LarkError::Transport(_)));
    for (method, path) in [
        (
            http::Method::GET,
            "/gateway/open-apis/im/v1/messages/./mget?message_ids=om_private-raw",
        ),
        (
            http::Method::POST,
            "/gateway/open-apis/im/v1/chats/extra/%2e%2e/batch_query/",
        ),
    ] {
        let raw = client
            .raw_request_with_token(
                ApiReq::new(method, path),
                AccessTokenType::User,
                &batch_user(),
            )
            .await
            .unwrap();
        assert!(String::from_utf8_lossy(&raw.raw_body).contains("private-"));
    }
    im.message
        .list_by_query(
            &ListMessageQuery::chat(&"oc_private-list".parse().unwrap())
                .with_sender_name(true)
                .card_format(MessageCardFormat::Raw),
            &batch_user(),
        )
        .await
        .unwrap();
    im.message
        .get(&"private-get-id".parse().unwrap(), None, &batch_user())
        .await
        .unwrap();
    let search = SearchMessageQuery::new("private-query")
        .page(PageQuery::new().page_token("private-cursor"));
    let message_id = "om_private-id".parse().unwrap();
    let reactions =
        BatchMessageReactionsQuery::new([MessageReactionQuery::new(&message_id)]).unwrap();
    for (endpoint, path, value, typed) in [
        (
            GoCompatibilityEndpoint::PostImV2ChatsSearch,
            "/gateway/open-apis/im/v2/chats/./extra/%2e%2e/search/?x=private-param",
            json!({"query":"private-query","filter":{"member_ids":["ou_private-user"]}}),
            client
                .im_v2()
                .chat()
                .search(
                    &SearchChatV2Query::new()
                        .query("private-query")
                        .member_ids(UserIds::OpenId(&["ou_private-user".parse().unwrap()]))
                        .page_token("private-cursor"),
                    &batch_user(),
                )
                .await
                .unwrap_err(),
        ),
        (
            GoCompatibilityEndpoint::PostImV1MessagesSearch,
            "/gateway/open-apis/im/v1/messages/./search",
            json!({"query":"private-query"}),
            im.message.search(&search, &batch_user()).await.unwrap_err(),
        ),
        (
            GoCompatibilityEndpoint::PostImV1MessagesReactionsBatchQuery,
            "/gateway/open-apis/im/v1/messages/reactions/extra/%2e%2e/batch_query/",
            json!({"queries":[{"message_id":"om_private-id"}]}),
            im.message_reaction
                .batch_query(&reactions, &batch_user())
                .await
                .unwrap_err(),
        ),
    ] {
        let body = value.into();
        let mut req = ApiReq::new(http::Method::POST, path);
        req.body = Some(ReqBody::Json(body));
        let bridge = client
            .go_compatibility()
            .request(
                endpoint,
                [] as [(&str, &str); 0],
                [("page_token", "private-cursor")],
                req.body.clone(),
                &batch_user(),
            )
            .await
            .unwrap_err();
        let raw = client
            .raw_request_typed_with_token::<serde_json::Value>(
                req,
                AccessTokenType::User,
                &batch_user(),
            )
            .await
            .unwrap_err();
        for error in [typed, bridge, raw] {
            assert!(!format!("{error:?} {error}").contains("private-"));
            let LarkError::Api(api) = error else {
                panic!("expected platform error")
            };
            assert_eq!(api.code, 9499);
            assert_eq!(api.error.unwrap().log_id.as_deref(), Some("safe-id"));
        }
    }
    client
        .raw_request_with_token(
            ApiReq::new(
                http::Method::GET,
                "/open-apis/im/v1/messages/om_neighbor/extra",
            ),
            AccessTokenType::User,
            &batch_user(),
        )
        .await
        .unwrap();
    assert_eq!(requests.lock().unwrap().len(), 17);
    let captured = LOGS.lock().unwrap();
    let logs = String::from_utf8_lossy(&captured);
    assert_eq!(logs.matches("lark.request method=").count(), 17);
    assert!(logs.contains("/open-apis/im/v2/chats/search"));
    assert!(logs.contains("/open-apis/im/v1/messages/search"));
    assert!(logs.contains("/open-apis/im/v1/messages/reactions/batch_query"));
    assert!(logs.contains("/open-apis/im/v1/messages/mget"));
    assert!(logs.contains("/open-apis/im/v1/chats/batch_query"));
    assert!(logs.contains("/messages/:message_id"));
    assert!(logs.contains("/messages/om_neighbor/extra"));
    assert!(!logs.contains("private-"));
    server.abort();
}

#[tokio::test]
async fn search_preserves_filters_and_notices_across_empty_pages_and_resume() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"items":[], "has_more":true, "page_token":"", "next_page_token":"resume", "notice":"partial"})),
        success(json!({"items":[{"id":"hit","display_info":"preview","meta_data":{
            "message_id":"om_hit","chat_id":"oc_chat","type":"text","from_id":"ou_from",
            "position":0,"thread_position":2,"thread_id":"thread","is_p2p_chat":false,
            "create_time":"1700000000","update_time":"1700000001"
        }}],"total":1,"has_more":true,"page_token":"preferred","next_page_token":"unused"})),
        success(json!({"has_more":false,"page_token":"ignored","notice":"end"})),
    ]).await;
    let client = client_for(addr);
    let option = batch_user();
    let chats = ["oc_chat".parse().unwrap()];
    let senders = ["ou_from".parse().unwrap()];
    let mentions = ["ou_at".parse().unwrap()];
    let query = SearchMessageQuery::new("")
        .chat_ids(&chats)
        .from_ids(UserIds::OpenId(&senders))
        .include_attachment_types(&["image", "link"])
        .from_types(&["user"])
        .exclude_from_types(&["bot"])
        .at_chatter_ids(UserIds::OpenId(&mentions))
        .is_at_me(false)
        .chat_type("group")
        .start_time("2026-03-24T00:00:00+08:00")
        .end_time("2026-03-25T00:00:00+08:00")
        .user_id_type(UserIdType::OpenId);
    let mut pages = client.im().message.search_pages(
        query.page(PageQuery::new().page_size(50).page_token("start")),
        &option,
    );
    assert!(requests.lock().unwrap().is_empty());
    let first = pages.next().await.unwrap().unwrap().data.unwrap();
    assert!(first.items.unwrap().is_empty());
    assert_eq!(first.notice.as_deref(), Some("partial"));
    assert_eq!(pages.next_page_token(), Some("resume"));
    let second = pages.next().await.unwrap().unwrap().data.unwrap();
    assert_eq!(second.total, Some(1));
    assert_eq!(second.next_page_token.as_deref(), Some("unused"));
    assert_eq!(second.next_page_token(), Some("preferred"));
    let items = second.items.unwrap();
    assert_eq!(items[0].display_info.as_deref(), Some("preview"));
    let meta = items[0].meta_data.as_ref().unwrap();
    assert_eq!(
        meta.message_id.valid().map(|id| id.as_str()),
        Some("om_hit")
    );
    assert_eq!(meta.chat_id.valid().map(|id| id.as_str()), Some("oc_chat"));
    assert_eq!(meta.message_type.as_deref(), Some("text"));
    assert_eq!(meta.position, Some(0));
    assert_eq!(meta.thread_position, Some(2));
    assert_eq!(meta.is_p2p_chat, Some(false));
    let resume = query.page(
        PageQuery::new()
            .page_size(50)
            .page_token(pages.next_page_token()),
    );
    let mut resumed = client.im().message.search_pages(resume, &option);
    let last = resumed.next().await.unwrap().unwrap().data.unwrap();
    assert_eq!(last.notice.as_deref(), Some("end"));
    assert_eq!(last.next_page_token(), None);
    assert_eq!(resumed.next_page_token(), None);
    assert!(resumed.next().await.unwrap().is_none());
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    for (request, cursor) in requests.iter().zip(["start", "resume", "preferred"]) {
        check(
            request,
            &format!(
                "POST /open-apis/im/v1/messages/search?page_size=50&page_token={cursor}&user_id_type=open_id"
            ),
            "batch-user",
            Some(json!({
                "query":"","filter":{"chat_ids":["oc_chat"],"from_ids":["ou_from"],"include_attachment_types":["image","link"],
                "from_types":["user"],"exclude_from_types":["bot"],"at_chatter_ids":["ou_at"],"is_at_me":false,"chat_type":"group",
                "time_range":{"start_time":"2026-03-24T00:00:00+08:00","end_time":"2026-03-25T00:00:00+08:00"}}
            })),
        );
    }
    server.abort();
}

#[tokio::test]
async fn search_retries_same_cursor_after_failure_and_stops_on_missing_or_cyclic_tokens() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"items":[],"has_more":true})),
        http_response(200, r#"{"code":9499,"msg":"rejected"}"#),
        success(json!({"has_more":true,"page_token":"other"})),
        success(json!({"items":[{"id":"dup"}],"has_more":true,"page_token":"private-start"})),
    ])
    .await;
    let client = client_for(addr);
    let option = batch_tenant();
    let keyword = "搜".repeat(50);
    let query = SearchMessageQuery::new(&keyword);
    let mut pages = client.im().message.search_pages(query, &option);
    assert!(matches!(
        pages.next().await,
        Err(LarkError::MissingPageToken)
    ));
    assert!(pages.next().await.unwrap().is_none());
    let mut pages = client.im().message.search_pages(
        query.page(PageQuery::new().page_token("private-start")),
        &option,
    );
    assert!(matches!(pages.next().await, Err(LarkError::Api(_))));
    assert_eq!(pages.next_page_token(), Some("private-start"));
    assert!(pages.next().await.unwrap().is_some());
    let error = pages.next().await.unwrap_err();
    assert!(matches!(error, LarkError::RepeatedPageToken));
    assert!(!format!("{error:?} {error}").contains("private-"));
    assert!(pages.next().await.unwrap().is_none());
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 4);
    for (request, suffix) in requests.iter().zip([
        "",
        "?page_token=private-start",
        "?page_token=private-start",
        "?page_token=other",
    ]) {
        check(
            request,
            &format!("POST /open-apis/im/v1/messages/search{suffix}"),
            "batch-tenant",
            Some(json!({"query":keyword})),
        );
    }
    server.abort();
}

#[tokio::test]
async fn reaction_batch_keeps_partial_failures_totals_and_independent_cursors() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({
            "success_msg_reaction_details":[
                {"message_id":"om_b","has_more":true,"page_token":"more-b","message_reaction_items":[{
                    "reaction_id":"r1","action_time":"1700000000","emoji_type":"SMILE",
                    "operator":{"operator_id":"ou_user","operator_type":"user"}
                }]},
                {"message_id":"om_a","has_more":true,"page_token":"more-a"}
            ],
            "success_msg_reaction_counts":[{"message_id":"om_b","reaction_count":[{"reaction_type":"SMILE","count":"3"},{"reaction_type":"OK","count":0}]}],
            "fail_msg_reaction_details":[{"message_id":"om_c","fail_reason":"denied"}]
        })),
        success(json!({})),
        success(json!({})),
    ]).await;
    let client = client_for(addr);
    let resource = client.im().message_reaction;
    let messages = ["om_a", "om_b", "om_c"].map(|id| id.parse().unwrap());
    let query =
        BatchMessageReactionsQuery::new(messages.iter().map(MessageReactionQuery::new)).unwrap();
    let data = resource
        .batch_query(&query, &batch_user())
        .await
        .unwrap()
        .data
        .unwrap();
    let details = data.success_msg_reaction_details.unwrap();
    assert_eq!(details[1].page_token.as_deref(), Some("more-a"));
    assert_eq!(details[0].has_more, Some(true));
    let item = &details[0].message_reaction_items.as_ref().unwrap()[0];
    assert_eq!(item.emoji_type.as_deref(), Some("SMILE"));
    assert_eq!(
        item.operator
            .as_ref()
            .unwrap()
            .operator_id
            .as_ref()
            .and_then(|value| value.as_str()),
        Some("ou_user")
    );
    let counts = data.success_msg_reaction_counts.unwrap();
    let totals = counts[0].reaction_count.as_ref().unwrap();
    assert_eq!(totals[0].count, Some(3));
    assert_eq!(totals[1].count, Some(0));
    let failures = data.fail_msg_reaction_details.unwrap();
    assert_eq!(
        failures[0].message_id.valid().map(|id| id.as_str()),
        Some("om_c")
    );
    assert_eq!(failures[0].fail_reason.as_deref(), Some("denied"));
    let next = MessageReactionQuery::new(details[0].message_id.require().unwrap())
        .page_token(details[0].page_token.as_deref().unwrap());
    resource
        .batch_query(
            &BatchMessageReactionsQuery::new([next]).unwrap(),
            &batch_user(),
        )
        .await
        .unwrap();
    let message_id = "om_id".parse().unwrap();
    let full = BatchMessageReactionsQuery::new([MessageReactionQuery::new(&message_id); 20])
        .unwrap()
        .user_id_type(UserIdType::OpenId)
        .page_size_per_message(5)
        .reaction_type("SMILE");
    resource.batch_query(&full, &batch_tenant()).await.unwrap();
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    let target = "POST /open-apis/im/v1/messages/reactions/batch_query";
    check(
        &requests[0],
        target,
        "batch-user",
        Some(
            json!({"queries":[{"message_id":"om_a"},{"message_id":"om_b"},{"message_id":"om_c"}]}),
        ),
    );
    check(
        &requests[1],
        target,
        "batch-user",
        Some(json!({"queries":[{"message_id":"om_b","page_token":"more-b"}]})),
    );
    check(
        &requests[2],
        &format!("{target}?user_id_type=open_id"),
        "batch-tenant",
        Some(json!({
            "queries":vec![json!({"message_id":"om_id"});20],"reaction_type":"SMILE","page_size_per_message":5
        })),
    );
    server.abort();
}

#[tokio::test]
async fn invalid_search_and_reaction_queries_fail_before_io() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = client_for(addr);
    let long = "搜".repeat(51);
    for query in [
        SearchMessageQuery::new(&long),
        SearchMessageQuery::new("").chat_ids(&["om_wrong".parse().unwrap()]),
        SearchMessageQuery::new("").from_ids(UserIds::OpenId(&[])),
        SearchMessageQuery::new("")
            .from_ids(UserIds::OpenId(&["ou_a".parse().unwrap()]))
            .at_chatter_ids(UserIds::UnionId(&["on_a".parse().unwrap()])),
        SearchMessageQuery::new("")
            .from_types(&["bot", "user"])
            .exclude_from_types(&["user"]),
        SearchMessageQuery::new("test").page(PageQuery::new().page_size(0)),
        SearchMessageQuery::new("test").start_time(" "),
    ] {
        assert!(matches!(
            client.im().message.search(&query, &batch_user()).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    let message_id = "om_id".parse().unwrap();
    let entry = MessageReactionQuery::new(&message_id);
    for queries in [
        vec![],
        vec![entry; 21],
        vec![
            entry,
            MessageReactionQuery::new(&"oc_wrong".parse().unwrap()),
        ],
        vec![entry.page_token("")],
    ] {
        assert!(matches!(
            BatchMessageReactionsQuery::new(queries),
            Err(LarkError::IllegalParam(_))
        ));
    }
    let query = BatchMessageReactionsQuery::new([entry])
        .unwrap()
        .page_size_per_message(0);
    assert!(matches!(
        client
            .im()
            .message_reaction
            .batch_query(&query, &batch_tenant())
            .await,
        Err(LarkError::IllegalParam(_))
    ));
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

#[tokio::test]
async fn chat_search_keeps_filters_and_notices_across_empty_pages_and_resume() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({
            "items": [], "has_more": true, "notice": "partial",
            "page_token": "", "next_page_token": "resume"
        })),
        success(json!({
            "items": [{"id": "hit", "display_info": "<h>研发</h>", "meta_data": {
                "chat_id": "oc_chat", "chat_mode": "topic", "external": false,
                "owner_id": "ou_owner", "name": "研发", "chat_status": "future"
            }}, {"id": "no-meta"}],
            "total": 3, "has_more": true, "page_token": "preferred", "next_page_token": "unused"
        })),
        success(json!({"has_more": false, "page_token": "ignored"})),
    ])
    .await;
    let client = client_for(addr);
    let option = batch_user();
    let members = ["ou_one", "ou_two"].map(|id| id.parse().unwrap());
    let query = SearchChatV2Query::new()
        .query("研发-A")
        .search_types(&[ChatSearchType::Private, ChatSearchType::PublicNotJoined])
        .chat_modes(&[ChatSearchMode::Topic, ChatSearchMode::Group])
        .member_ids(UserIds::OpenId(&members))
        .is_manager(false)
        .disable_search_by_user(true)
        .sorter(ChatSearchSorter::MemberCountDesc)
        .user_id_type(UserIdType::OpenId)
        .page_size(100);
    let mut pages = client
        .im_v2()
        .chat()
        .search_pages(query.page_token("start"), &option);
    assert!(requests.lock().unwrap().is_empty());
    let first = pages.next().await.unwrap().unwrap().data.unwrap();
    assert_eq!(first.notice.as_deref(), Some("partial"));
    assert!(first.items.unwrap().is_empty());
    assert_eq!(pages.next_page_token(), Some("resume"));
    let second = pages.next().await.unwrap().unwrap().data.unwrap();
    assert!(second.notice.is_none());
    assert_eq!(second.total, Some(3));
    assert_eq!(second.next_page_token(), Some("preferred"));
    assert_eq!(second.next_page_token.as_deref(), Some("unused"));
    let items = second.items.unwrap();
    assert_eq!(items[0].id.as_deref(), Some("hit"));
    assert_eq!(items[0].display_info.as_deref(), Some("<h>研发</h>"));
    let meta = items[0].meta_data.as_ref().unwrap();
    assert_eq!(meta.chat_id.valid().map(|id| id.as_str()), Some("oc_chat"));
    assert_eq!(meta.chat_mode.as_deref(), Some("topic"));
    assert_eq!(meta.external, Some(false));
    assert_eq!(meta.chat_status.as_deref(), Some("future"));
    assert_eq!(items[1].id.as_deref(), Some("no-meta"));
    assert!(items[1].meta_data.is_none());
    let resume = query.page_token(pages.next_page_token().unwrap());
    let mut resumed = client.im_v2().chat().search_pages(resume, &option);
    let last = resumed.next().await.unwrap().unwrap().data.unwrap();
    assert_eq!(last.next_page_token(), None);
    assert!(resumed.next().await.unwrap().is_none());
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    for (request, cursor) in requests.iter().zip(["start", "resume", "preferred"]) {
        check(
            request,
            &format!(
                "POST /open-apis/im/v2/chats/search?page_size=100&page_token={cursor}&user_id_type=open_id"
            ),
            "batch-user",
            Some(json!({
                "query": "研发-A", "sorter": "member_count_desc",
                "filter": {"search_types":["private","public_not_joined"],
                    "chat_modes":["thread","default"],"member_ids":["ou_one","ou_two"],
                    "is_manager":false,"disable_search_by_user":true}
            })),
        );
    }
    server.abort();
}

#[tokio::test]
async fn chat_search_accepts_members_alone_and_rejects_invalid_queries_before_io() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"has_more":true,"page_token":"later"})),
        success(json!({})),
    ])
    .await;
    let client = client_for(addr);
    let chat = client.im_v2().chat();
    let option = batch_tenant();
    let base = SearchChatV2Query::new().query("private-query");
    let too_long = "搜".repeat(51);
    for query in [
        SearchChatV2Query::new().is_manager(true),
        base.query(" "),
        base.query(&too_long),
        base.page_size(0),
        base.page_size(101),
        base.page_token(""),
        base.user_id_type(UserIdType::UnionId)
            .member_ids(UserIds::OpenId(&["ou_private".parse().unwrap()])),
        base.member_ids(UserIds::OpenId(&[])),
        base.member_ids(UserIds::OpenId(
            &["ou_private"; 51].map(|id| id.parse().unwrap()),
        )),
        base.member_ids(UserIds::OpenId(&["private-user".parse().unwrap()])),
        base.member_ids(UserIds::OpenId(&["ou_".parse().unwrap()])),
        base.member_ids(UserIds::OpenId(&["ou_private id".parse().unwrap()])),
        base.search_types(&[]),
        base.chat_modes(&[]),
        base.chat_modes(&[ChatSearchMode::Topic, ChatSearchMode::Topic]),
    ] {
        let error = chat.search(&query, &option).await.unwrap_err();
        assert!(matches!(error, LarkError::IllegalParam(_)));
        assert!(!format!("{error:?} {error}").contains("private"));
    }
    assert!(requests.lock().unwrap().is_empty());
    let ids: Vec<_> = (0..50).map(|i| format!("member_{i}")).collect();
    let members: Vec<_> = ids.iter().map(|id| id.parse().unwrap()).collect();
    let query = SearchChatV2Query::new()
        .member_ids(UserIds::UserId(&members))
        .page_size(1);
    let page = chat.search(&query, &option).await.unwrap().data.unwrap();
    assert_eq!(page.next_page_token(), Some("later"));
    assert_eq!(requests.lock().unwrap().len(), 1);
    let keyword = "搜".repeat(50);
    chat.search(&base.query(&keyword), &option).await.unwrap();
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    check(
        &requests[0],
        "POST /open-apis/im/v2/chats/search?page_size=1&user_id_type=user_id",
        "batch-tenant",
        Some(json!({"filter":{"member_ids":ids}})),
    );
    check(
        &requests[1],
        "POST /open-apis/im/v2/chats/search",
        "batch-tenant",
        Some(json!({"query":keyword})),
    );
    server.abort();
}

#[tokio::test]
async fn chat_search_retries_failed_page_and_stops_on_missing_or_cyclic_continuation() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"has_more":true,"page_token":""})),
        http_response(200, r#"{"code":9499,"msg":"rejected"}"#),
        success(json!({"has_more":true,"page_token":"other"})),
        success(json!({"items":[{"id":"duplicate"}],"has_more":true,"next_page_token":"start"})),
    ])
    .await;
    let client = client_for(addr);
    let chat = client.im_v2().chat();
    let option = batch_user();
    let query = SearchChatV2Query::new()
        .query("release")
        .page_token("start");
    let mut missing = chat.search_pages(query, &option);
    assert!(matches!(
        missing.next().await,
        Err(LarkError::MissingPageToken)
    ));
    assert!(missing.next().await.unwrap().is_none());
    let mut pages = chat.search_pages(query, &option);
    assert!(matches!(pages.next().await, Err(LarkError::Api(_))));
    assert_eq!(pages.next_page_token(), Some("start"));
    assert!(pages.next().await.unwrap().is_some());
    assert_eq!(pages.next_page_token(), Some("other"));
    assert!(matches!(
        pages.next().await,
        Err(LarkError::RepeatedPageToken)
    ));
    assert!(pages.next().await.unwrap().is_none());
    assert_eq!(pages.next_page_token(), None);
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 4);
    for (request, token) in requests.iter().zip(["start", "start", "start", "other"]) {
        check(
            request,
            &format!("POST /open-apis/im/v2/chats/search?page_token={token}"),
            "batch-user",
            Some(json!({"query":"release"})),
        );
    }
    server.abort();
}

#[tokio::test]
async fn attachment_diagnostics_redact_paths_validators_and_error_bodies() {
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
        "Content-Type: application/json\r\nX-Request-Id: safe-id\r\n",
        r#"{"code":9499,"msg":"private-echo"}"#,
    );
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response_with_headers(
            206,
            "Content-Range: bytes 0-0/2\r\nETag: \"private-tag\"\r\n",
            "a",
        ),
        rejected.clone(),
        rejected,
    ])
    .await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .log_req_at_debug()
        .build()
        .unwrap();
    let message_id = "private-msg".parse().unwrap();
    let key = "private-key".parse().unwrap();
    let query = GetMessageResourceDownloadQuery::file(&message_id, &key);
    let mut stream = client
        .im()
        .message_resource
        .get_complete_stream_by_query(&query, &batch_user())
        .await
        .unwrap();
    assert_eq!(stream.next_chunk().await.unwrap().unwrap(), "a");
    let err = stream.next_chunk().await.unwrap_err();
    assert!(!format!("{err:?} {err}").contains("private-"));
    let LarkError::Api(error) = err else {
        panic!("expected platform rejection")
    };
    assert_eq!(error.code, 9499);
    assert_eq!(error.error.unwrap().log_id.as_deref(), Some("safe-id"));
    let raw = client
        .raw_request_with_token(
            ApiReq::new(
                http::Method::GET,
                "/prefix/open-apis/im/v1/messages/./private-msg/resources/private-key?type=file",
            ),
            AccessTokenType::User,
            &batch_user(),
        )
        .await
        .unwrap();
    assert!(String::from_utf8_lossy(&raw.raw_body).contains("private-echo"));
    assert_eq!(requests.lock().unwrap().len(), 3);
    let captured = LOGS.lock().unwrap();
    let logs = String::from_utf8_lossy(&captured);
    assert_eq!(logs.matches("lark.request method=").count(), 3);
    assert!(logs.contains("/messages/:message_id/resources/:file_key"));
    assert!(!logs.contains("private-"));
    server.abort();
}

#[tokio::test]
async fn im_downloads_and_message_changes_use_the_selected_identity() {
    let mut replies = Vec::new();
    for _ in 0..2 {
        replies.extend([
            http_response(200, "file"),
            http_response(200, "image"),
            success(json!({})),
            Forward::Merge.response(),
        ]);
    }
    let (addr, server, requests) = mock_server_with_requests(replies).await;
    let client = client_for(addr);
    let im = client.im();
    let edit = EditableContent::Text("edited".into());
    let forward = ["first".parse().unwrap(), "second".parse().unwrap()];
    for option in [batch_user(), batch_tenant()] {
        for invalid in ["", ".", ".."] {
            assert!(matches!(
                invalid.parse::<MessageId>(),
                Err(LarkError::IllegalParam(_))
            ));
        }
        assert_eq!(
            im.file
                .get(&"file/key".parse().unwrap(), &option)
                .await
                .unwrap()
                .data
                .as_slice(),
            b"file"
        );
        assert_eq!(
            im.image
                .get(&"image/key".parse().unwrap(), &option)
                .await
                .unwrap()
                .data
                .as_slice(),
            b"image"
        );
        im.message
            .update(&"om/id%".parse().unwrap(), &edit, &option)
            .await
            .unwrap();
        im.message
            .merge_forward(
                &forward,
                ForwardTarget::Recipient(&chat_recipient("oc_chat")),
                Some("id"),
                &option,
            )
            .await
            .unwrap();
    }
    server.abort();
    let sent = requests.lock().unwrap();
    assert_eq!(sent.len(), 8);
    for (group, token) in sent
        .as_chunks::<4>()
        .0
        .iter()
        .zip(["batch-user", "batch-tenant"])
    {
        check(
            &group[0],
            "GET /open-apis/im/v1/files/file%2Fkey",
            token,
            None,
        );
        check(
            &group[1],
            "GET /open-apis/im/v1/images/image%2Fkey",
            token,
            None,
        );
        check(
            &group[2],
            "PUT /open-apis/im/v1/messages/om%2Fid%25",
            token,
            Some(json!({"msg_type":"text","content":r#"{"text":"edited"}"#})),
        );
        check(
            &group[3],
            "POST /open-apis/im/v1/messages/merge_forward?receive_id_type=chat_id&uuid=id",
            token,
            Some(json!({"receive_id":"oc_chat","message_id_list":["first","second"]})),
        );
    }
}

#[tokio::test]
async fn raw_delivery_only_replays_an_unambiguous_key_in_the_protocol_field() {
    for (path, in_query) in [
        ("/open-apis/im/v1/messages", false),
        ("/gateway/open-apis/im/v1/messages/private/reply", false),
        ("/open-apis/im/v1/messages/private/forward", true),
        ("/open-apis/im/v1/messages/merge_forward", true),
        ("/open-apis/im/v1/threads/private/forward", true),
    ] {
        for (body_key, query_keys, twice) in [
            (None, vec![], false),
            (Some("  "), vec![" "], false),
            (Some("key"), vec![], !in_query),
            (None, vec!["key"], in_query),
            (None, vec!["key", "other"], false),
        ] {
            let mut req = ApiReq::new(http::Method::POST, path);
            let mut body = json!({"receive_id": "chat"});
            if let Some(key) = body_key {
                body["uuid"] = json!(key);
            }
            req.body = Some(ReqBody::json(&body).unwrap());
            for key in query_keys {
                req.query_params.add("uuid", key);
            }
            let (addr, server, requests) = mock_server_with_requests(vec![
                http_response(504, "{}"),
                success(json!({"message_id":"sent"})),
            ])
            .await;
            let result = client_for(addr)
                .raw_request_with_token(req, AccessTokenType::User, &batch_user())
                .await;
            server.abort();
            let sent = requests.lock().unwrap();
            if twice {
                result.unwrap();
                assert_eq!(sent.len(), 2);
                let query = if in_query { "?uuid=key" } else { "" };
                for request in sent.iter() {
                    check(
                        request,
                        &format!("POST {path}{query}"),
                        "batch-user",
                        Some(body.clone()),
                    );
                }
            } else {
                assert_eq!(result.unwrap_err().status(), Some(504));
                assert_eq!(sent.len(), 1);
            }
        }
    }
}

#[tokio::test]
async fn raw_mutations_do_not_resubmit_even_with_a_message_key() {
    use http::Method;
    for (method, path) in [
        (Method::POST, "/open-apis/im/v1/images"),
        (Method::POST, "/gateway/open-apis/im/v1/files"),
        (Method::PATCH, "/open-apis/im/v1/messages/open-apis"),
        (Method::PUT, "/open-apis/im/v1/messages/id"),
        (Method::DELETE, "/open-apis/im/v1/messages/id"),
        (Method::POST, "/open-apis/im/v1/messages/id/reactions"),
        (Method::DELETE, "/open-apis/im/v1/messages/id/reactions/r"),
        (Method::POST, "/open-apis/cardkit/v1/cards"),
        (Method::PUT, "/open-apis/cardkit/v1/cards/id"),
        (
            Method::PUT,
            "/open-apis/cardkit/v1/cards/id/elements/e/content",
        ),
        (Method::POST, "/open-apis/cardkit/v1/cards/id/batch_update"),
        (Method::PATCH, "/open-apis/cardkit/v1/cards/id/settings"),
    ] {
        for status in [307, 504] {
            let mut req = ApiReq::new(method.clone(), path);
            req.body = Some(ReqBody::json(&json!({"uuid":"key","sequence":1})).unwrap());
            let (addr, server, requests) = mock_server_with_requests(vec![
                http_response_with_headers(status, "Location: /wrong-target\r\n", ""),
                success(json!({})),
            ])
            .await;
            let result = client_for(addr)
                .raw_request_with_token(req, AccessTokenType::Tenant, &batch_tenant())
                .await;
            server.abort();
            assert!(result.is_err(), "{method} {path}");
            let sent = requests.lock().unwrap();
            assert_eq!(sent.len(), 1);
            check(
                &sent[0],
                &format!("{method} {path}"),
                "batch-tenant",
                Some(json!({"uuid":"key","sequence":1})),
            );
        }
    }
}

#[tokio::test]
async fn delivery_reuses_the_resolved_target_and_refuses_a_lost_forwarding_key() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(504, "{}"),
        success(json!({"message_id":"sent"})),
    ])
    .await;
    let calls = Arc::new(AtomicUsize::new(0));
    let attempts = Arc::clone(&calls);
    let client = LarkClient::builder("app", "secret")
        .platform_url_resolver(Arc::new(move |_: &str| {
            let route = calls.fetch_add(1, Ordering::Relaxed);
            Ok(format!("http://{addr}/route/{route}"))
        }))
        .build()
        .unwrap();
    let body = reply_text("om_private").uuid("stable");
    client
        .im()
        .message
        .send(&body, &batch_user())
        .await
        .unwrap();
    assert_eq!(attempts.load(Ordering::Relaxed), 1);
    let result = Forward::Message
        .send(&client.im(), Some("stable"), &batch_user())
        .await;
    assert!(matches!(
        result,
        Err(LarkError::IllegalParam(reason)) if reason.field == "uuid"
    ));
    server.abort();
    let sent = requests.lock().unwrap();
    assert_eq!(sent.len(), 2);
    for request in sent.iter() {
        check(
            request,
            "POST /route/0",
            "batch-user",
            Some(json!({"uuid":"stable","msg_type":"text","content":r#"{"text":"hello"}"#})),
        );
    }
}

#[tokio::test]
async fn message_options_and_idempotency_keys_fail_before_fetching_a_token() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .build()
        .unwrap();
    let im = client.im();
    for key in [" ", "a\nb", &"x".repeat(51)] {
        let body = reply_text("id").uuid(key);
        assert!(
            im.message
                .send(&body, &RequestOption::default())
                .await
                .is_err()
        );
        assert!(
            Forward::Thread
                .send(&im, Some(key), &RequestOption::default())
                .await
                .is_err()
        );
    }
    let mut headers = http::HeaderMap::new();
    headers.insert(
        http::header::AUTHORIZATION,
        http::HeaderValue::from_static("custom"),
    );
    for option in [
        RequestOption {
            headers: Some(headers),
            ..Default::default()
        },
        RequestOption {
            file_download: true,
            ..Default::default()
        },
        RequestOption {
            file_upload: true,
            ..Default::default()
        },
        RequestOption {
            user_access_token: Some(" ".into()),
            ..Default::default()
        },
    ] {
        let body = reply_text("id").uuid("key");
        assert!(im.message.send(&body, &option).await.is_err());
        let req = ApiReq::new(http::Method::POST, "/open-apis/cardkit/v1/cards");
        assert!(
            client
                .raw_request_with_token(req, AccessTokenType::Tenant, &option)
                .await
                .is_err()
        );
    }
    let mut req = ApiReq::new(http::Method::POST, "/open-apis/im/v1/messages");
    req.body = Some(ReqBody::json(&json!({"send_mode":"delegated","uuid":"key"})).unwrap());
    assert!(
        client
            .raw_request_with_token(req, AccessTokenType::Tenant, &batch_tenant())
            .await
            .is_err()
    );
    server.abort();
    assert!(requests.lock().unwrap().is_empty());
}

#[tokio::test]
async fn private_message_and_card_diagnostics_survive_a_gateway_rewrite() {
    static LOGS: Mutex<Vec<u8>> = Mutex::new(Vec::new());
    let _guard = tracing::subscriber::set_default(
        tracing_subscriber::fmt()
            .with_ansi(false)
            .with_max_level(tracing::Level::DEBUG)
            .with_writer(|| LOGS.make_writer())
            .finish(),
    );
    let rejection = http_response_with_headers(
        200,
        "Content-Type: application/json\r\nX-Tt-Logid: safe-log\r\n",
        r#"{"code":230001,"msg":"private-echo","data":"private-bad"}"#,
    );
    let (addr, server, requests) = mock_server_with_requests(vec![rejection]).await;
    let client = LarkClient::builder("app", "secret")
        .log_req_at_debug()
        .platform_url_resolver(std::sync::Arc::new(move |_: &str| {
            Ok(format!(
                "http://{addr}/private-rewritten?token=private-token"
            ))
        }))
        .build()
        .unwrap();
    for (method, path) in [
        (
            http::Method::POST,
            "/open-apis/im/v1/messages/private-id/reply",
        ),
        (
            http::Method::POST,
            "/gateway/open-apis/im/v1/private-extra/%2e%2e/files",
        ),
        (
            http::Method::PATCH,
            "/open-apis/cardkit/v1/cards/private-id/settings",
        ),
        (
            http::Method::GET,
            "/open-apis/docx/v1/documents/private-doc/raw_content",
        ),
        (http::Method::GET, "/open-apis/application/v6/scopes"),
    ] {
        let mut req = ApiReq::new(method, path);
        if req.http_method != http::Method::GET {
            req.body = Some(ReqBody::json(&json!({"content":"private-body"})).unwrap());
        }
        let error = client
            .raw_request_typed_with_token::<serde_json::Value>(
                req,
                AccessTokenType::Tenant,
                &batch_tenant(),
            )
            .await
            .unwrap_err();
        assert!(!format!("{error:?} {error}").contains("private-"));
        let LarkError::Api(error) = error else {
            panic!("expected an API rejection")
        };
        assert_eq!(error.code, 230001);
        assert_eq!(error.error.unwrap().log_id.as_deref(), Some("safe-log"));
    }
    server.abort();
    assert_eq!(requests.lock().unwrap().len(), 5);
    let logs = LOGS.lock().unwrap();
    let logs = String::from_utf8_lossy(&logs);
    assert!(logs.contains("/messages/:message_id/reply"));
    assert!(logs.contains("/cards/:card_id/settings"));
    assert!(!logs.contains("private-"));
}

#[tokio::test]
async fn invalid_raw_message_paths_and_gateway_bases_fail_before_token_lookup() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .build()
        .unwrap();
    for (segment, parameter) in [
        (":id", None),
        (":id", Some("")),
        (":id", Some(" ")),
        (":id", Some(".")),
        (":id", Some("..")),
        (":message_id", None),
        ("..", None),
        ("%2e", None),
        ("%2e%2e", None),
    ] {
        let mut req = ApiReq::new(
            http::Method::POST,
            format!("/open-apis/im/v1/messages/{segment}/reply"),
        );
        if let Some(value) = parameter {
            req.path_params.set("id", value);
        }
        let result = client
            .raw_request_with_token(req, AccessTokenType::Tenant, &RequestOption::default())
            .await;
        assert!(result.is_err(), "unexpected request to {segment}");
    }
    for segment in [".", "%2e", ":id"] {
        let mut req = ApiReq::new(
            http::Method::GET,
            format!("/open-apis/im/v1/messages/{segment}"),
        );
        if segment == ":id" {
            req.path_params.set("id", ".");
        }
        let result = client
            .raw_request_with_token(req, AccessTokenType::Tenant, &RequestOption::default())
            .await;
        assert!(result.is_err(), "message lookup became a list request");
    }
    for suffix in ["?existing=1", "#fragment"] {
        let client = LarkClient::builder("app", "secret")
            .base_url(format!("http://{addr}{suffix}"))
            .build()
            .unwrap();
        let result = Forward::Thread
            .send(&client.im(), Some("stable"), &RequestOption::default())
            .await;
        assert!(matches!(
            result,
            Err(LarkError::IllegalParam(reason)) if reason.field == "base_url"
        ));
    }
    let option = RequestOption {
        file_upload: true,
        ..Default::default()
    };
    let message = "id".parse().unwrap();
    let key = "key".parse().unwrap();
    let query = GetMessageResourceDownloadQuery::file(&message, &key);
    let result = client
        .im()
        .message_resource
        .get_complete_stream_by_query(&query, &option)
        .await;
    assert!(matches!(
        result,
        Err(LarkError::IllegalParam(reason)) if reason.field == "file_upload"
    ));
    server.abort();
    assert!(requests.lock().unwrap().is_empty());
}

#[tokio::test]
async fn event_ids_flow_directly_into_lookup_reply_attachment_and_reactions() {
    let event: P2MessageReceiveV1 = serde_json::from_value(json!({
        "message": {
            "message_id":"om/中%20", "root_id":"", "parent_id":"", "chat_id":"oc_group",
            "message_type":"image", "content":r#"{"image_key":"img/中%"}"#
        }
    }))
    .unwrap();
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"items":[{"message_id":"om/中%20"}]})),
        success(json!({"message_id":"om_reply","parent_id":"om/中%20"})),
        http_response(200, "image bytes"),
        success(json!({"reaction_id":"reaction/中%"})),
        success(json!({})),
    ])
    .await;
    let client = client_for(addr);
    let im = client.im();
    let option = batch_user();
    let ids = event.message.identifiers().unwrap();
    let items = im
        .message
        .get(ids.message_id(), None, &option)
        .await
        .unwrap()
        .data
        .unwrap()
        .items
        .unwrap();
    let original = items[0].identifiers().unwrap();
    assert_eq!(ids.message_id(), original.message_id());
    let body = SendMessage::new(
        Destination::reply(original.message_id()),
        OutboundContent::text("received"),
    );
    let reply = im.message.send(&body, &option).await.unwrap();
    assert_eq!(reply.parent_id(), Some(ids.message_id()));
    assert!(reply.thread_id().is_none());

    let decoded = event.message.decode().unwrap();
    let image = decoded.content().attachments().next().unwrap();
    let query = image.download(ids.message_id()).unwrap();
    let resource = im
        .message_resource
        .get_by_query(&query, &option)
        .await
        .unwrap();
    assert_eq!(resource.data, b"image bytes");
    let reaction = ReactionType::new("THUMBSUP").unwrap();
    let created = im
        .message_reaction
        .create(reply.message_id(), &reaction, &option)
        .await
        .unwrap();
    assert_eq!(created.message_id(), reply.message_id());
    im.message_reaction
        .delete(created.message_id(), created.reaction_id(), &option)
        .await
        .unwrap();

    server.abort();
    let sent = requests.lock().unwrap();
    assert_eq!(sent.len(), 5);
    let prefix = "/open-apis/im/v1/messages/om%2F%E4%B8%AD%2520";
    check(&sent[0], &format!("GET {prefix}"), "batch-user", None);
    check(
        &sent[1],
        &format!("POST {prefix}/reply"),
        "batch-user",
        Some(json!({"msg_type":"text","content":r#"{"text":"received"}"#})),
    );
    check(
        &sent[2],
        &format!("GET {prefix}/resources/img%2F%E4%B8%AD%25?type=image"),
        "batch-user",
        None,
    );
    check(
        &sent[3],
        "POST /open-apis/im/v1/messages/om_reply/reactions",
        "batch-user",
        Some(json!({"reaction_type":{"emoji_type":"THUMBSUP"}})),
    );
    check(
        &sent[4],
        "DELETE /open-apis/im/v1/messages/om_reply/reactions/reaction%2F%E4%B8%AD%25",
        "batch-user",
        None,
    );
}

#[tokio::test]
async fn malformed_identifiers_and_unknown_actors_remain_local_to_one_message() {
    let entries = json!([
        {"message_id":"om_bad", "thread_id": {"unexpected":"private-thread"}},
        {"message_id":"om_unknown", "sender":{"id_type":"future","id":{"future":"private-id"}}},
        {"message_id":"om_bad_sender","sender":{"id_type":"open_id","id":13}},
        {"message_id":"om_good", "body":{"content":"private-content"}, "sender":{"id_type":"app_id","id":"private-app","open_bot_id":"private-bot"},
            "mentions":[{"id_type":"union_id","id":"ou_ambiguous"}]},
        {"message_id":"om_new_shape", "sender":{"id_type":7,"id":"private-sender"},
            "mentions":[{"id_type":{"kind":"private-field"},"id":"private-mention"}]}
    ]);
    let (addr, server, requests) =
        mock_server_with_requests(vec![success(json!({"items":entries}))]).await;
    let client = client_for(addr);
    let chat = "oc_group".parse().unwrap();
    let response = client
        .im()
        .message
        .list_by_query(&ListMessageQuery::chat(&chat), &batch_tenant())
        .await
        .unwrap();
    assert!(!format!("{response:?}").contains("private-"));
    let items = response.data.unwrap().items.unwrap();
    assert_eq!(items.len(), 5);
    let error = items[0].identifiers().unwrap_err();
    assert!(!format!("{error} {error:?}").contains("private-"));
    let unknown = items[1].sender.as_ref().unwrap();
    assert_eq!(unknown.identity().unwrap(), Some(ActorId::Unknown));
    assert_eq!(serde_json::to_value(unknown).unwrap(), entries[1]["sender"]);
    let invalid = items[2].sender.as_ref().unwrap();
    assert!(invalid.identity().is_err());
    assert_eq!(
        items[3].identifiers().unwrap().message_id().as_str(),
        "om_good"
    );
    let sender = items[3].sender.as_ref().unwrap();
    assert!(
        matches!(sender.identity().unwrap(), Some(ActorId::AppId(app)) if app.as_str() == "private-app")
    );
    assert_eq!(
        sender.open_bot_id.require().unwrap().as_str(),
        "private-bot"
    );
    let mention = &items[3].mentions.as_ref().unwrap()[0];
    assert!(
        matches!(mention.identity().unwrap(), Some(ActorId::UnionId(id)) if id.as_str() == "ou_ambiguous")
    );
    let sender = items[4].sender.as_ref().unwrap();
    let mention = &items[4].mentions.as_ref().unwrap()[0];
    assert_eq!(sender.identity().unwrap(), Some(ActorId::Unknown));
    assert_eq!(mention.identity().unwrap(), Some(ActorId::Unknown));
    assert_eq!(serde_json::to_value(sender).unwrap(), entries[4]["sender"]);
    assert_eq!(
        serde_json::to_value(mention).unwrap(),
        entries[4]["mentions"][0]
    );
    assert!(!format!("{items:?}").contains("private-"));
    server.abort();
    assert_eq!(requests.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn explicit_recipient_variants_choose_the_wire_namespace_without_guessing() {
    let (addr, server, requests) =
        mock_server_with_requests(vec![success(json!({"message_id":"ok"}))]).await;
    let client = client_for(addr);
    let im = client.im();
    for (recipient, kind) in [
        (Recipient::OpenId("shared".parse().unwrap()), "open_id"),
        (Recipient::UnionId("shared".parse().unwrap()), "union_id"),
        (Recipient::UserId("shared".parse().unwrap()), "user_id"),
        (Recipient::Chat("shared".parse().unwrap()), "chat_id"),
        (Recipient::Email("user@example.org".into()), "email"),
    ] {
        let address = recipient.as_str().to_owned();
        let body = create_text(recipient);
        im.message.send(&body, &batch_user()).await.unwrap();
        let sent = requests.lock().unwrap();
        check(
            sent.last().unwrap(),
            &format!("POST /open-apis/im/v1/messages?receive_id_type={kind}"),
            "batch-user",
            Some(json!({"receive_id":address,"msg_type":"text","content":r#"{"text":"hello"}"#})),
        );
    }
    server.abort();
    assert_eq!(requests.lock().unwrap().len(), 5);
}

#[test]
fn chat_members_and_reaction_operators_follow_the_selected_namespace() {
    let hits: larksuite_oapi_sdk_rs::service::im::SearchMessageRespData = serde_json::from_value(json!({
        "items":[{"meta_data":{"from_id":{"future":"private-shared"}}}, {"meta_data":{"message_id":"om_ok"}}]
    })).unwrap();
    assert!(!format!("{hits:?}").contains("private-"));
    let hits = hits.items.unwrap();
    assert_eq!(
        hits[0]
            .meta_data
            .as_ref()
            .unwrap()
            .from_id
            .as_ref()
            .unwrap()["future"]
            .as_str(),
        Some("private-shared")
    );
    assert_eq!(
        hits[1]
            .meta_data
            .as_ref()
            .unwrap()
            .message_id
            .require()
            .unwrap()
            .as_str(),
        "om_ok"
    );

    let member: ListMember = serde_json::from_value(json!({
        "member_id_type":"union_id", "member_id":"private-shared"
    }))
    .unwrap();
    assert!(
        matches!(member.identity().unwrap(), Some(ActorId::UnionId(id)) if id.as_str()=="private-shared")
    );

    let reader: ReadUser = serde_json::from_value(json!({
        "user_id_type":"future", "user_id":{"opaque":"private-shared"}
    }))
    .unwrap();
    assert_eq!(reader.identity().unwrap(), Some(ActorId::Unknown));
    assert_eq!(
        serde_json::to_value(&reader).unwrap()["user_id"]["opaque"],
        "private-shared"
    );

    let operator: Operator = serde_json::from_value(json!({
        "operator_type":"user", "operator_id":"private-shared"
    }))
    .unwrap();
    assert!(
        matches!(operator.identity(UserIdType::OpenId).unwrap(), Some(ActorId::OpenId(id)) if id.as_str()=="private-shared")
    );
    let bot: Operator = serde_json::from_value(json!({
        "operator_type":"app", "operator_id":"private-bot"
    }))
    .unwrap();
    assert_eq!(
        bot.identity(UserIdType::OpenId).unwrap(),
        Some(ActorId::Unknown)
    );
    assert!(!format!("{member:?} {reader:?} {operator:?} {bot:?}").contains("private-"));
}

#[tokio::test]
async fn urgent_notifications_derive_their_namespace_from_a_nonempty_user_list() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = client_for(addr);
    let message = client.im().message;
    let id = "om_urgent".parse().unwrap();
    assert!(UrgentMessageReqBody::new(UserIds::OpenId(&[])).is_err());
    assert!(requests.lock().unwrap().is_empty());
    let users = ["shared".parse().unwrap()];
    let body = UrgentMessageReqBody::new(UserIds::UnionId(&users)).unwrap();
    message
        .urgent_app(&id, &body, &batch_tenant())
        .await
        .unwrap();
    message
        .urgent_phone(&id, &body, &batch_tenant())
        .await
        .unwrap();
    message
        .urgent_sms(&id, &body, &batch_tenant())
        .await
        .unwrap();
    server.abort();
    let sent = requests.lock().unwrap();
    assert_eq!(sent.len(), 3);
    for (request, kind) in sent.iter().zip(["app", "phone", "sms"]) {
        check(
            request,
            &format!(
                "PATCH /open-apis/im/v1/messages/om_urgent/urgent_{kind}?user_id_type=union_id"
            ),
            "batch-tenant",
            Some(json!({"user_id_list":["shared"]})),
        );
    }
}

mod media {
    #[cfg(feature = "messaging")]
    use std::io::{Seek, SeekFrom};

    #[cfg(feature = "messaging")]
    use larksuite_oapi_sdk_rs::service::im::{
        Destination, OutboundContent, Recipient, SendMessage,
    };
    use larksuite_oapi_sdk_rs::{LarkError, ParameterKind, RequestOption, SubmissionState};
    use serde_json::json;
    use tokio::io::{AsyncWriteExt, BufReader};
    use tokio::net::TcpListener;

    use super::{batch_tenant, batch_user, client_for};
    use crate::common::{
        http_response_with_headers, mock_server_with_requests, read_request_parts, success,
    };
    use larksuite_oapi_sdk_rs::service::im::{
        Attachment, MediaDuration, MediaUpload, UploadFileType, UploadSource,
    };

    fn part(boundary: &str, key: &str, value: &str) -> String {
        format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{key}\"\r\n\r\n{value}\r\n")
    }

    fn upload_bytes() -> Vec<u8> {
        vec![0, 255, 254, 13, 10, 127]
    }

    #[tokio::test]
    async fn media_upload_preserves_file_bytes_utf8_name_and_duration() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let client = client_for(listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            let mut requests = Vec::new();
            for _ in 0..3 {
                let (stream, _) = listener.accept().await.unwrap();
                let mut reader = BufReader::new(stream);
                requests.push(read_request_parts(&mut reader).await.unwrap());
                let response = success(json!({"file_key":"private-key"}));
                reader
                    .get_mut()
                    .write_all(response.as_bytes())
                    .await
                    .unwrap();
            }
            requests
        });
        let im = client.im();
        let file = MediaUpload::file(
            UploadSource::Bytes(upload_bytes()),
            "报告.pdf",
            UploadFileType::Pdf,
        );
        let audio = MediaUpload::audio(
            UploadSource::Bytes(upload_bytes()),
            "声音.opus",
            MediaDuration::Milliseconds(1250),
        );
        let video = MediaUpload::video(
            UploadSource::Bytes(upload_bytes()),
            "影像.mp4",
            MediaDuration::Omit,
        );
        let result = im.upload(file, &batch_user()).await.unwrap();
        assert!(!format!("{result:?}").contains("private-"));
        assert!(
            matches!(result,Attachment::File{ref file_key, ref file_name} if file_key.as_str()=="private-key" && file_name.as_deref()==Some("报告.pdf"))
        );
        let result = im.upload(audio, &batch_user()).await.unwrap();
        assert!(
            matches!(result,Attachment::Audio{ref file_key,duration_ms:Some(1250)} if file_key.as_str()=="private-key")
        );
        let result = im.upload(video, &batch_user()).await.unwrap();
        assert!(
            matches!(result,Attachment::Video{ref file_key, duration_ms:None, cover_image_key:None, ..} if file_key.as_str()=="private-key")
        );
        let sent = server.await.unwrap();
        for ((headers, bytes), (kind, name, duration)) in sent.iter().zip([
            ("pdf", "报告.pdf", None),
            ("opus", "声音.opus", Some("1250")),
            ("mp4", "影像.mp4", None),
        ]) {
            assert!(headers.starts_with("POST /open-apis/im/v1/files HTTP/"));
            assert!(headers.contains("authorization: Bearer batch-user\r\n"));
            let boundary = headers
                .lines()
                .find_map(|line| line.strip_prefix("content-type: multipart/form-data; boundary="))
                .unwrap()
                .trim_matches('"');
            assert!(!boundary.is_empty());
            let mut expected = part(boundary, "file_type", kind).into_bytes();
            expected.extend(part(boundary, "file_name", name).into_bytes());
            expected.extend(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{name}\"\r\nContent-Type: application/octet-stream\r\n\r\n").into_bytes());
            expected.extend(upload_bytes());
            expected.extend(b"\r\n");
            if let Some(value) = duration {
                expected.extend(part(boundary, "duration", value).into_bytes());
            }
            expected.extend(format!("--{boundary}--\r\n").into_bytes());
            assert_eq!(bytes, &expected);
        }
    }

    fn uploads() -> [MediaUpload; 4] {
        let bytes = || UploadSource::Bytes(b"data".to_vec());
        [
            MediaUpload::image(bytes()),
            MediaUpload::file(bytes(), "报告.txt", UploadFileType::Stream),
            MediaUpload::audio(bytes(), "音频.opus", MediaDuration::Milliseconds(900)),
            MediaUpload::video(bytes(), "视频.mp4", MediaDuration::Milliseconds(2200)),
        ]
    }

    #[tokio::test]
    async fn upload_reports_incomplete_receipts_without_sending_messages() {
        for (response, field, malformed) in [
            (json!({}), "data", false),
            (json!({"data":{}}), "key", false),
            (
                json!({"data":{"image_key":"","file_key":{"other":"private-key"}}}),
                "key",
                true,
            ),
        ] {
            let mut body = response;
            body["code"] = json!(0);
            let (addr, server, sent) = mock_server_with_requests(vec![http_response_with_headers(
                200,
                "Content-Type: application/json\r\nX-Tt-Logid: media-safe-id\r\n",
                &body.to_string(),
            )])
            .await;
            let client = client_for(addr);
            for (index, upload) in uploads().into_iter().enumerate() {
                let error = client
                    .im()
                    .upload(upload, &batch_tenant())
                    .await
                    .unwrap_err();
                let expected = match field {
                    "data" => "data",
                    _ if index == 0 => "data.image_key",
                    _ => "data.file_key",
                };
                assert_eq!(error.submission_state(), SubmissionState::InvalidReceipt);
                assert_eq!(error.status(), Some(200));
                assert_eq!(error.log_id(), Some("media-safe-id"));
                assert!(!format!("{error:?} {error}").contains("private-"));
                if malformed {
                    assert!(
                        matches!(error,LarkError::InvalidResponseField{field,..} if field==expected)
                    );
                } else {
                    assert!(
                        matches!(error,LarkError::MissingResponseField{field,..} if field==expected)
                    );
                }
            }
            server.abort();
            let sent = sent.lock().unwrap();
            assert_eq!(sent.len(), 4);
            assert!(sent[0].starts_with("POST /open-apis/im/v1/images HTTP/"));
            assert!(sent[0].contains("name=\"image_type\"\r\n\r\nmessage\r\n"));
            assert!(
                sent[1..]
                    .iter()
                    .all(|r| r.starts_with("POST /open-apis/im/v1/files HTTP/"))
            );
        }
    }

    #[tokio::test]
    async fn upload_validates_source_name_and_duration_before_io() {
        let (addr, server, sent) = mock_server_with_requests(vec![success(json!({}))]).await;
        let client = client_for(addr);
        let bytes = || UploadSource::Bytes(b"abcd".to_vec());
        for upload in [
            MediaUpload::image(UploadSource::Bytes(vec![])),
            MediaUpload::image(bytes()).max_bytes(3),
            MediaUpload::file(bytes(), "", UploadFileType::Stream),
            MediaUpload::file(bytes(), "dir/private-id.pdf", UploadFileType::Pdf),
            MediaUpload::file(bytes(), "private-name\r\nfield.txt", UploadFileType::Stream),
            MediaUpload::video(bytes(), "clip.mp4", MediaDuration::Milliseconds(-1)),
            MediaUpload::audio(bytes(), "clip.opus", MediaDuration::Milliseconds(0)),
        ] {
            let error = client
                .im()
                .upload(upload, &batch_tenant())
                .await
                .unwrap_err();
            assert!(
                matches!(error,LarkError::IllegalParam(ref field) if matches!(field.kind,ParameterKind::Invalid | ParameterKind::Missing | ParameterKind::OutOfRange))
            );
            assert!(!format!("{error:?} {error}").contains("private-"));
        }
        for option in [
            RequestOption::default(),
            RequestOption {
                file_download: true,
                ..batch_user()
            },
        ] {
            assert!(
                client
                    .im()
                    .upload(MediaUpload::image(bytes()), &option)
                    .await
                    .is_err()
            );
        }
        assert!(sent.lock().unwrap().is_empty());
        server.abort();
    }

    #[tokio::test]
    async fn uploads_use_one_submission_even_for_redirect_timeout_or_token_rejection() {
        for response in [
            http_response_with_headers(307, "Location: /redirected\r\n", ""),
            http_response_with_headers(504, "Content-Type: application/json\r\n", "{}"),
            http_response_with_headers(
                401,
                "Content-Type: application/json\r\n",
                r#"{"code":99991663,"msg":"private-token"}"#,
            ),
        ] {
            let (addr, server, sent) = mock_server_with_requests(vec![response]).await;
            let client = client_for(addr);
            for upload in uploads() {
                let error = client
                    .im()
                    .upload(upload, &batch_tenant())
                    .await
                    .unwrap_err();
                assert!(!format!("{error:?} {error}").contains("private-"));
            }
            server.abort();
            assert_eq!(sent.lock().unwrap().len(), 4);
        }
    }

    #[cfg(feature = "messaging")]
    #[tokio::test]
    async fn file_upload_checks_regular_file_size_and_uses_the_authorized_handle() {
        let path = std::env::temp_dir().join(format!("upload-private-{}", uuid::Uuid::new_v4()));
        std::fs::write(&path, b"abcd").unwrap();
        let (addr, server, sent) =
            mock_server_with_requests(vec![success(json!({"image_key":"img_ok"}))]).await;
        let client = client_for(addr);
        let im = client.im();
        for upload in [
            MediaUpload::image(UploadSource::Path(path.clone())).max_bytes(3),
            MediaUpload::image(UploadSource::Path(std::env::temp_dir())),
        ] {
            assert!(im.upload(upload, &batch_tenant()).await.is_err());
        }
        assert!(sent.lock().unwrap().is_empty());
        let mut file = std::fs::File::open(&path).unwrap();
        file.seek(SeekFrom::End(0)).unwrap();
        for source in [UploadSource::Path(path.clone()), UploadSource::File(file)] {
            let attachment = im
                .upload(MediaUpload::image(source).max_bytes(4), &batch_tenant())
                .await
                .unwrap();
            assert!(matches!(attachment,Attachment::Image(key) if key.as_str()=="img_ok"));
        }
        std::fs::write(&path, b"").unwrap();
        assert!(
            im.upload(
                MediaUpload::image(UploadSource::Path(path.clone())),
                &batch_tenant()
            )
            .await
            .is_err()
        );
        std::fs::remove_file(&path).unwrap();
        let error = im
            .upload(
                MediaUpload::image(UploadSource::Path(path)),
                &batch_tenant(),
            )
            .await
            .unwrap_err();
        assert!(matches!(error, LarkError::Io(_)));
        assert!(!format!("{error:?} {error}").contains("private-"));
        let sent = sent.lock().unwrap();
        assert_eq!(sent.len(), 2);
        assert!(
            sent.iter()
                .all(|request| request.contains("\r\n\r\nabcd\r\n"))
        );
        server.abort();
    }

    #[cfg(feature = "messaging")]
    #[tokio::test]
    async fn uploads_infer_opus_and_mp4_durations_before_submitting() {
        let (addr, server, sent) =
            mock_server_with_requests(vec![success(json!({"file_key":"file-ok"}))]).await;
        let client = client_for(addr);
        let im = client.im();
        let mut audio = Vec::from(*b"OggS");
        audio.extend([0, 6]);
        audio.extend(48_312i64.to_le_bytes());
        audio.extend([0; 12]);
        audio.extend([1, 19]);
        audio.extend(b"OpusHead\x01\x01\x38\x01\x80\xbb\x00\x00\x00\x00\x00");
        let mut video = Vec::from(36u32.to_be_bytes());
        video.extend(b"moov");
        video.extend(28u32.to_be_bytes());
        video.extend(b"mvhd");
        video.extend([0; 12]);
        video.extend(1000u32.to_be_bytes());
        video.extend(1550u32.to_be_bytes());
        for upload in [
            MediaUpload::audio(
                UploadSource::Bytes(vec![0; 32]),
                "broken.opus",
                MediaDuration::Infer,
            ),
            MediaUpload::video(
                UploadSource::Bytes(vec![0; 32]),
                "broken.mp4",
                MediaDuration::Infer,
            ),
        ] {
            let error = im.upload(upload, &batch_tenant()).await.unwrap_err();
            assert!(
                matches!(error,LarkError::IllegalParam(ref field) if field.field=="duration" && field.kind==ParameterKind::Invalid)
            );
            assert_eq!(error.submission_state(), SubmissionState::NotSubmitted);
        }
        assert!(sent.lock().unwrap().is_empty());
        let clip = im
            .upload(
                MediaUpload::audio(
                    UploadSource::Bytes(audio),
                    "voice.opus",
                    MediaDuration::Infer,
                ),
                &batch_tenant(),
            )
            .await
            .unwrap();
        let movie = im
            .upload(
                MediaUpload::video(
                    UploadSource::Bytes(video),
                    "movie.mp4",
                    MediaDuration::Infer,
                ),
                &batch_tenant(),
            )
            .await
            .unwrap();
        assert!(matches!(
            clip,
            Attachment::Audio {
                duration_ms: Some(1000),
                ..
            }
        ));
        assert!(matches!(
            movie,
            Attachment::Video {
                duration_ms: Some(1550),
                ..
            }
        ));
        let sent = sent.lock().unwrap();
        assert_eq!(sent.len(), 2);
        assert!(sent[0].contains("name=\"duration\"\r\n\r\n1000\r\n"));
        assert!(sent[1].contains("name=\"duration\"\r\n\r\n1550\r\n"));
        server.abort();
    }

    #[cfg(feature = "messaging")]
    #[tokio::test]
    async fn source_io_waits_for_local_validation_and_rejects_nonpublic_urls() {
        let (addr, server, sent) = mock_server_with_requests(vec![success(json!({}))]).await;
        let client = client_for(addr);
        let source =
            || UploadSource::Path(std::env::temp_dir().join("not-an-existing-source-private"));
        let error = client
            .im()
            .upload(MediaUpload::image(source()), &RequestOption::default())
            .await
            .unwrap_err();
        assert!(matches!(error,LarkError::IllegalParam(field) if field.field=="access_token"));
        let error = client
            .im()
            .upload(
                MediaUpload::audio(source(), "voice.opus", MediaDuration::Milliseconds(0)),
                &batch_user(),
            )
            .await
            .unwrap_err();
        assert!(matches!(error,LarkError::IllegalParam(field) if field.field=="duration"));
        let error = client
            .im()
            .upload(
                MediaUpload::image(UploadSource::Url(format!("http://{addr}/private-file"))),
                &batch_user(),
            )
            .await
            .unwrap_err();
        assert!(!format!("{error:?} {error}").contains("private-"));
        assert_eq!(error.submission_state(), SubmissionState::NotSubmitted);
        assert!(matches!(error,LarkError::IllegalParam(field) if field.field=="source_url"));
        assert!(sent.lock().unwrap().is_empty());
        server.abort();
    }

    #[cfg(feature = "messaging")]
    #[tokio::test]
    async fn a_failed_send_does_not_consume_or_reupload_the_attachment() {
        for (upload, kind) in uploads()
            .into_iter()
            .zip(["image", "file", "audio", "media"])
        {
            let key = if kind == "image" {
                "image_key"
            } else {
                "file_key"
            };
            let (addr, server, sent) = mock_server_with_requests(vec![
                success(json!({(key):"uploaded-once"})),
                http_response_with_headers(504, "", ""),
                success(json!({"message_id":"om_accepted"})),
            ])
            .await;
            let client = larksuite_oapi_sdk_rs::LarkClient::builder("app", "secret")
                .base_url(format!("http://{addr}"))
                .max_attempts(1)
                .disable_token_cache()
                .build()
                .unwrap();
            let option = batch_tenant();
            let attachment = client.im().upload(upload, &option).await.unwrap();
            let input = SendMessage::new(
                Destination::Create(Recipient::Chat("oc_destination".parse().unwrap())),
                OutboundContent::attachment(&attachment),
            )
            .uuid("same-retry");
            let messaging = client.channel_messaging();
            let error = messaging.send(&input, &option).await.unwrap_err();
            assert_eq!(error.submission_state(), SubmissionState::Unconfirmed);
            assert_eq!(sent.lock().unwrap().len(), 2);
            let response = messaging.send(&input, &option).await.unwrap();
            assert_eq!(response.message_id().as_str(), "om_accepted");
            let sent = sent.lock().unwrap();
            assert_eq!(sent.len(), 3);
            for request in &sent[1..] {
                assert!(
                    request.starts_with(
                        "POST /open-apis/im/v1/messages?receive_id_type=chat_id HTTP/"
                    )
                );
                let body: serde_json::Value =
                    serde_json::from_str(request.split_once("\r\n\r\n").unwrap().1).unwrap();
                assert_eq!(body["msg_type"], kind);
                assert_eq!(body["receive_id"], "oc_destination");
                assert_eq!(
                    serde_json::from_str::<serde_json::Value>(body["content"].as_str().unwrap())
                        .unwrap(),
                    json!({(key):"uploaded-once"})
                );
            }
            server.abort();
        }
    }
}

#[cfg(feature = "messaging")]
mod long_messages {
    use std::time::Duration;

    use larksuite_oapi_sdk_rs::id::{ChatId, MessageId, PersonId};
    use larksuite_oapi_sdk_rs::messaging::{LongMessage, StreamUpdate};
    use larksuite_oapi_sdk_rs::service::im::{Destination, MentionTarget, MessageSendMode};
    use larksuite_oapi_sdk_rs::{LarkClient, LarkError, SubmissionState};
    use serde_json::{Value, json};

    use super::{batch_tenant, batch_user, chat_recipient, client_for};
    use crate::common::{
        check, http_response, mock_server_with_gated_body, mock_server_with_requests, success,
    };

    fn message(id: &str) -> String {
        success(json!({"message_id":id,"chat_id":"oc_chat"}))
    }

    fn chat() -> Destination {
        Destination::Create(chat_recipient("oc_chat"))
    }

    #[test]
    fn planning_validates_every_key_and_both_body_limits_before_io() {
        let raw = "🙂".repeat(10);
        let base = "k".repeat(48);
        let nine = LongMessage::text(&raw[4..])
            .uuid(&base)
            .max_bytes(4)
            .prepare(chat())
            .unwrap();
        assert_eq!(nine.parts().len(), 9);
        assert_eq!(nine.parts()[8].key(), format!("{base}-9"));
        assert!(
            LongMessage::text(&raw)
                .uuid(base)
                .max_bytes(4)
                .prepare(chat())
                .is_err()
        );
        for input in [
            LongMessage::text(""),
            LongMessage::text("data").uuid("  "),
            LongMessage::text("data").max_bytes(0),
            LongMessage::text("data").max_request_bytes(0),
            LongMessage::text("data").max_parts(0),
            LongMessage::text("data").max_parts(1).max_bytes(2),
            LongMessage::markdown("x").max_request_bytes(50),
            LongMessage::markdown_post("", "title", "x"),
            LongMessage::markdown("private").mention(MentionTarget::Person(PersonId::UserId(
                "all".parse().unwrap(),
            ))),
        ] {
            let error = input.prepare(chat()).unwrap_err();
            assert!(matches!(error, LarkError::IllegalParam(_)));
            assert_eq!(error.submission_state(), SubmissionState::NotSubmitted);
            assert!(!format!("{error:?} {error}").contains("private"));
        }
        assert!(
            LongMessage::text(&"x".repeat(4 * 1024 * 1024 + 1))
                .prepare(chat())
                .is_err()
        );
        let limit = LongMessage::markdown_post("en_us", "title", "🦀")
            .uuid("x")
            .prepare(chat())
            .unwrap()
            .parts()[0]
            .encoded_len();
        assert!(
            LongMessage::markdown_post("en_us", "title", "🦀")
                .uuid("x")
                .max_request_bytes(limit - 1)
                .prepare(chat())
                .is_err()
        );
        let exact = LongMessage::markdown_post("en_us", "title", "🦀")
            .uuid("x")
            .max_request_bytes(limit)
            .prepare(chat())
            .unwrap();
        assert_eq!(exact.parts()[0].encoded_len(), limit);
    }

    #[test]
    fn large_inputs_bound_each_request_and_reconstruct_every_byte() {
        let raw = format!("````text\n{}\n````\n", "a\\\"中🦀\n".repeat(60_000));
        for (builder, limit) in [
            (LongMessage::markdown(&raw), 30 * 1024),
            (LongMessage::text(&raw), 150 * 1024),
        ] {
            let plan = builder.prepare(chat()).unwrap();
            assert!(plan.parts().len() > 3);
            assert_eq!(plan.parts()[0].key().len(), 36);
            let mut cursor = 0;
            let mut keys = std::collections::HashSet::new();
            for part in plan.parts() {
                assert!(part.encoded_len() <= limit);
                assert!(keys.insert(part.key()));
                let range = part.source_range();
                assert_eq!(range.start, cursor);
                let text = part
                    .text()
                    .strip_prefix(part.inserted_prefix())
                    .unwrap()
                    .strip_suffix(part.inserted_suffix())
                    .unwrap();
                assert_eq!(text, &raw[range.clone()]);
                cursor = range.end;
            }
            assert_eq!(cursor, raw.len());
        }
    }

    #[tokio::test]
    async fn each_part_matches_the_planned_encoded_budget_and_original_destination() {
        let input = "🐢<at user_id=\"all\">x</at> \\\n\n一二\t\"🦀\" \r\n".repeat(18);
        let id: MessageId = "om/a%".parse().unwrap();
        let plan = || {
            LongMessage::markdown_post("en_us", "Week \"21\"", &input)
                .escape_tags()
                .mention(MentionTarget::Person(PersonId::OpenId(
                    "ou_owner".parse().unwrap(),
                )))
                .uuid("delivery")
                .max_request_bytes(360)
                .send_mode(MessageSendMode::Delegated)
                .prepare(Destination::reply_normally(&id))
                .unwrap()
        };
        let mut delivery = plan();
        let count = delivery.parts().len();
        assert!(count > 3);
        let (addr, server, requests) =
            mock_server_with_requests((0..count).map(|i| message(&format!("om_{i}"))).collect())
                .await;
        let client = client_for(addr);
        delivery.send_all(&client, &batch_user()).await.unwrap();
        assert_eq!(delivery.confirmed().len(), count);
        assert!(delivery.stopped().is_none());
        assert!(delivery.next_part().is_none());
        delivery.send_all(&client, &batch_user()).await.unwrap();
        let sent = requests.lock().unwrap();
        assert_eq!(sent.len(), count);
        let other = plan();
        for (i, (part, request)) in delivery.parts().iter().zip(sent.iter()).enumerate() {
            assert_eq!(part.key(), other.parts()[i].key());
            assert_eq!(part.text(), other.parts()[i].text());
            assert!(part.encoded_len() <= 360);
            let body = request.split_once("\r\n\r\n").unwrap().1;
            assert_eq!(body.len(), part.encoded_len());
            let md = json!([{"tag":"md","text":part.text()}]);
            let (title, rows) = if i == 0 {
                (
                    "Week \"21\"",
                    json!([[{"tag":"at","user_id":"ou_owner"}], md]),
                )
            } else {
                ("", json!([md]))
            };
            let payload: Value = serde_json::from_str(body).unwrap();
            let content = payload["content"].as_str().unwrap();
            assert_eq!(
                serde_json::from_str::<Value>(content).unwrap(),
                json!({"en_us":{"title":title,"content":rows}})
            );
            check(
                request,
                "POST /open-apis/im/v1/messages/om%2Fa%25/reply",
                "batch-user",
                Some(json!({
                    "reply_in_thread":false, "send_mode":"delegated", "msg_type":"post", "uuid":part.key(),"content":content
                })),
            );
        }
        server.abort();
    }

    #[tokio::test]
    async fn a_rejection_preserves_confirmed_parts_and_reuses_the_same_key_and_body() {
        let (addr, server, requests) = mock_server_with_requests(vec![
            message("om_first"),
            http_response(200, r#"{"code":230001,"msg":"private"}"#),
            message("om_second"),
            message("om_third"),
        ])
        .await;
        let client = client_for(addr);
        let mut delivery = LongMessage::text("中文好")
            .mention(MentionTarget::Everyone)
            .max_bytes(3)
            .uuid("batch")
            .prepare(chat())
            .unwrap();
        let opt = batch_tenant();
        let error = delivery.send_all(&client, &opt).await.unwrap_err();
        assert_eq!(error.api_code(), Some(230001));
        assert_eq!(delivery.stopped(), Some(SubmissionState::Rejected));
        assert!(!delivery.needs_reconciliation());
        assert_eq!(delivery.next_index(), 1);
        assert_eq!(
            delivery.confirmed()[0]
                .receipt()
                .unwrap()
                .message_id()
                .as_str(),
            "om_first"
        );
        assert_eq!(delivery.next_part().unwrap().text(), "文");
        assert_eq!(delivery.unattempted()[0].text(), "好");
        assert!(delivery.send_next(&client, &batch_user()).await.is_err());
        let mut changed = opt.clone();
        changed.tenant_key = Some("different".into());
        assert!(delivery.send_next(&client, &changed).await.is_err());
        let other = LarkClient::builder("other", "secret")
            .base_url(format!("http://{addr}"))
            .build()
            .unwrap();
        assert!(delivery.send_next(&other, &opt).await.is_err());
        assert_eq!(requests.lock().unwrap().len(), 2);
        delivery.send_all(&client, &opt).await.unwrap();
        assert_eq!(delivery.confirmed().len(), 3);
        assert!(delivery.unattempted().is_empty());
        let sent = requests.lock().unwrap();
        assert_eq!(sent.len(), 4);
        for (request, (key, text)) in sent.iter().zip([
            ("batch", "<at user_id=\"all\"></at> 中"),
            ("batch-2", "文"),
            ("batch-2", "文"),
            ("batch-3", "好"),
        ]) {
            check(
                request,
                "POST /open-apis/im/v1/messages?receive_id_type=chat_id",
                "batch-tenant",
                Some(json!({
                    "msg_type":"text","content":json!({"text":text}).to_string(),"receive_id":"oc_chat","uuid":key
                })),
            );
        }
        server.abort();
    }

    #[tokio::test]
    async fn a_lost_third_response_stops_topic_delivery_until_explicit_reconciliation() {
        let topic = |id| {
            success(json!({
                "message_id":id,"chat_id":"oc_chat","root_id":"om_first","thread_id":"omt_unknown"
            }))
        };
        let (addr,server,requests) = mock_server_with_requests(vec![
            message("om_first"), topic("om_second"),
            "HTTP/1.1 200 OK\r\nContent-Length: 60\r\nContent-Type: application/json\r\n\r\n{\"code\":0".into(),
            topic("om_fourth"),
        ]).await;
        let client = LarkClient::builder("app", "secret")
            .max_attempts(1)
            .base_url(format!("http://{addr}"))
            .build()
            .unwrap();
        let chat: ChatId = "oc_chat".parse().unwrap();
        let mut delivery = LongMessage::markdown("abcd")
            .max_bytes(1)
            .uuid("topic")
            .start_thread(&chat)
            .unwrap();
        assert!(delivery.starts_thread());
        let error = delivery
            .send_all(&client, &batch_tenant())
            .await
            .unwrap_err();
        assert_eq!(error.submission_state(), SubmissionState::Unconfirmed);
        assert!(delivery.needs_reconciliation());
        assert_eq!(delivery.next_index(), 2);
        assert_eq!(delivery.unattempted().len(), 1);
        assert_eq!(delivery.next_part().unwrap().key(), "topic-3");
        assert!(delivery.send_next(&client, &batch_tenant()).await.is_err());
        assert!(delivery.confirm_not_sent("topic-2").is_err());
        assert!(
            delivery
                .confirm_sent("topic-4", "om_wrong".parse().unwrap())
                .is_err()
        );
        assert_eq!(requests.lock().unwrap().len(), 3);
        delivery
            .confirm_sent("topic-3", "om_third".parse().unwrap())
            .unwrap();
        assert!(delivery.confirmed()[2].receipt().is_none());
        delivery.send_all(&client, &batch_tenant()).await.unwrap();
        assert_eq!(delivery.confirmed().len(), 4);
        let sent = requests.lock().unwrap();
        assert_eq!(sent.len(), 4);
        for (i, (request, part)) in sent.iter().zip(delivery.parts()).enumerate() {
            let body = request.split_once("\r\n\r\n").unwrap().1;
            assert_eq!(part.encoded_len(), body.len());
            let payload: Value = serde_json::from_str(body).unwrap();
            assert_eq!(payload["uuid"], part.key());
            if i == 0 {
                assert!(
                    request.starts_with("POST /open-apis/im/v1/messages?receive_id_type=chat_id ")
                );
            } else {
                assert!(request.starts_with("POST /open-apis/im/v1/messages/om_first/reply "));
                assert_eq!(payload["reply_in_thread"], true);
                assert!(payload.get("receive_id").is_none());
            }
        }
        server.abort();
    }

    #[tokio::test]
    async fn a_thread_root_needs_evidence_of_the_selected_chat_before_any_reply() {
        for root in [
            json!({"message_id":"om_root"}),
            json!({"message_id":"om_root","chat_id":"oc_other"}),
        ] {
            let (addr, server, requests) = mock_server_with_requests(vec![success(root)]).await;
            let mut delivery = LongMessage::text("xy")
                .max_bytes(1)
                .start_thread(&"oc_chat".parse().unwrap())
                .unwrap();
            let error = delivery
                .send_all(&client_for(addr), &batch_tenant())
                .await
                .unwrap_err();
            assert_eq!(error.submission_state(), SubmissionState::InvalidReceipt);
            assert!(delivery.needs_reconciliation());
            assert!(delivery.confirmed().is_empty());
            assert_eq!(requests.lock().unwrap().len(), 1);
            server.abort();
        }
    }

    #[tokio::test]
    async fn missing_first_receipt_never_creates_a_second_root_or_replies_to_a_thread_id() {
        let (addr, server, requests) = mock_server_with_requests(vec![
            success(json!({"thread_id":"omt_topic"})),
            success(json!({"message_id":"om_sent","chat_id":"oc_chat","root_id":"om_elsewhere"})),
        ])
        .await;
        let client = client_for(addr);
        let mut delivery = LongMessage::markdown("xy")
            .max_bytes(1)
            .uuid("root")
            .start_thread(&"oc_chat".parse().unwrap())
            .unwrap();
        assert!(delivery.send_all(&client, &batch_tenant()).await.is_err());
        assert_eq!(delivery.stopped(), Some(SubmissionState::InvalidReceipt));
        assert!(delivery.send_all(&client, &batch_tenant()).await.is_err());
        assert_eq!(requests.lock().unwrap().len(), 1);
        delivery
            .confirm_sent("root", "om_verified".parse().unwrap())
            .unwrap();
        let error = delivery
            .send_all(&client, &batch_tenant())
            .await
            .unwrap_err();
        assert_eq!(error.submission_state(), SubmissionState::InvalidReceipt);
        assert_eq!(delivery.confirmed().len(), 1);
        assert_eq!(requests.lock().unwrap().len(), 2);
        assert!(requests.lock().unwrap()[1].contains("/messages/om_verified/reply"));
        server.abort();
    }

    #[tokio::test]
    async fn dropping_an_in_flight_send_keeps_the_part_blocked() {
        let (addr, server, requests, _gate) = mock_server_with_gated_body(
            200,
            "Content-Type: application/json\r\n",
            r#"{"code":0,"#,
            vec![r#""data":{"message_id":"om_ok"}}"#],
        )
        .await;
        let mut delivery = LongMessage::text("x")
            .uuid("stable")
            .prepare(chat())
            .unwrap();
        let option = batch_tenant();
        let client = client_for(addr);
        tokio::select! {
            result = delivery.send_next(&client,&option) => panic!("send returned early {result:?}"),
            () = async {
                while requests.lock().unwrap().is_empty() { tokio::task::yield_now().await; }
            } => {}
        }
        assert!(delivery.needs_reconciliation());
        assert!(delivery.send_next(&client, &option).await.is_err());
        delivery.confirm_not_sent("stable").unwrap();
        assert_eq!(delivery.next_part().unwrap().key(), "stable");
        assert!(!delivery.needs_reconciliation());
        assert_eq!(requests.lock().unwrap().len(), 1);
        server.abort();
    }

    #[tokio::test]
    async fn cancelling_a_pending_edit_keeps_the_sender_even_after_a_later_rejection() {
        let (addr, server, requests, _gate) = mock_server_with_gated_body(
            200,
            "Content-Type: application/json\r\n",
            r#"{"code":0,"#,
            vec![r#""data":{}}"#],
        )
        .await;
        let client = client_for(addr);
        let owner = batch_tenant();
        let mut edit = StreamUpdate::new("om_edit".parse().unwrap(), Duration::from_secs(60));
        edit.push("before").unwrap();
        tokio::select! {
            result = edit.finish(&client, &owner) => panic!("edit returned early {result:?}"),
            () = async {
                while requests.lock().unwrap().is_empty() { tokio::task::yield_now().await; }
            } => {}
        }
        assert!(edit.pending() && !edit.is_finished());
        assert_eq!(requests.lock().unwrap().len(), 1);
        server.abort();

        let (addr, server, requests) = mock_server_with_requests(vec![
            http_response(200, r#"{"code":10002}"#),
            http_response(204, ""),
        ])
        .await;
        let client = client_for(addr);
        for attempt in 0..2 {
            let error = edit.finish(&client, &batch_user()).await.unwrap_err();
            assert!(matches!(error, LarkError::IllegalParam(field) if field.field == "sender"));
            assert!(edit.pending() && !edit.is_finished());
            assert_eq!(requests.lock().unwrap().len(), attempt);
            if attempt == 0 {
                let error = edit.flush(&client, &owner).await.unwrap_err();
                assert_eq!(error.submission_state(), SubmissionState::Rejected);
            }
        }
        edit.push(" and after").unwrap();
        assert!(edit.finish(&client, &owner).await.unwrap().is_some());
        assert!(edit.is_finished() && !edit.pending());
        let sent = requests.lock().unwrap();
        assert_eq!(sent.len(), 2);
        for (request, text) in sent.iter().zip(["before", "before and after"]) {
            check(
                request,
                "PUT /open-apis/im/v1/messages/om_edit",
                "batch-tenant",
                Some(json!({"msg_type":"text","content":json!({"text":text}).to_string()})),
            );
        }
        server.abort();
    }

    #[tokio::test]
    async fn oversized_edits_leave_the_last_sendable_snapshot_intact() {
        let (addr, server, requests) =
            mock_server_with_requests(vec![http_response(204, "")]).await;
        let mut edit = StreamUpdate::new("om_edit".parse().unwrap(), Duration::ZERO);
        let overhead = json!({"msg_type":"text","content":json!({"text":""}).to_string()})
            .to_string()
            .len();
        let budget = 150 * 1024 - overhead;
        let prefix = "a".repeat(budget - 14);
        edit.push(&prefix).unwrap();
        edit.push("\n\"").unwrap();
        assert!(edit.push("\0x").is_err());
        assert_eq!(edit.content().len(), prefix.len() + 2);
        edit.push("\0").unwrap();
        assert!(edit.push("x").is_err());
        assert!(edit.pending());
        assert!(requests.lock().unwrap().is_empty());
        edit.finish(&client_for(addr), &batch_tenant())
            .await
            .unwrap();
        assert!(!edit.pending());
        let sent = requests.lock().unwrap();
        assert_eq!(sent.len(), 1);
        let body = sent[0].split_once("\r\n\r\n").unwrap().1;
        assert_eq!(body.len(), 150 * 1024);
        let payload: Value = serde_json::from_str(body).unwrap();
        let content: Value = serde_json::from_str(payload["content"].as_str().unwrap()).unwrap();
        assert_eq!(content["text"], format!("{prefix}\n\"\0"));
        server.abort();
    }

    #[tokio::test]
    async fn an_edit_keeps_its_sender_after_a_confirmed_or_uncertain_write() {
        for status in [204, 504] {
            let (addr, server, requests) = mock_server_with_requests(vec![
                http_response(200, r#"{"code":10002}"#),
                http_response(status, ""),
                http_response(204, ""),
            ])
            .await;
            let client = client_for(addr);
            let mut edit = StreamUpdate::new("om_edit".parse().unwrap(), Duration::ZERO);
            edit.push("A").unwrap();
            let mut invalid = batch_tenant();
            invalid.file_download = true;
            let error = edit.flush(&client, &invalid).await.unwrap_err();
            assert_eq!(error.submission_state(), SubmissionState::NotSubmitted);
            assert!(requests.lock().unwrap().is_empty());
            // A first, definite rejection has not established the owner.
            let error = edit.flush(&client, &batch_user()).await.unwrap_err();
            assert_eq!(error.submission_state(), SubmissionState::Rejected);
            let mut owner = batch_tenant();
            owner.tenant_key = Some("north".into());
            let result = edit.flush(&client, &owner).await;
            if status == 504 {
                assert_eq!(
                    result.unwrap_err().submission_state(),
                    SubmissionState::Unconfirmed
                );
            } else {
                assert!(result.unwrap().is_some());
            }
            edit.push("B").unwrap();
            let mut other = batch_tenant();
            other.tenant_key = Some("south".into());
            let mut user = batch_user();
            user.tenant_key = owner.tenant_key.clone();
            let other_client = LarkClient::builder("other", "secret")
                .base_url(format!("http://{addr}"))
                .build()
                .unwrap();
            for (app, token) in [(&client, &other), (&client, &user), (&other_client, &owner)] {
                let error = edit.finish(app, token).await.unwrap_err();
                assert!(matches!(error, LarkError::IllegalParam(field) if field.field == "sender"));
                assert!(edit.pending() && !edit.is_finished());
            }
            assert_eq!(requests.lock().unwrap().len(), 2);
            owner.tenant_access_token = Some("rotated".into());
            assert!(edit.finish(&client, &owner).await.unwrap().is_some());
            let sent = requests.lock().unwrap();
            assert_eq!(sent.len(), 3);
            check(
                &sent[2],
                "PUT /open-apis/im/v1/messages/om_edit",
                "rotated",
                Some(json!({"msg_type":"text","content":json!({"text":"AB"}).to_string()})),
            );
            server.abort();
        }
    }

    #[tokio::test]
    async fn text_edits_coalesce_and_only_success_advances_the_throttle() {
        let (addr, server, requests) = mock_server_with_requests(vec![
            success(json!({})),
            http_response(200, r#"{"code":10002}"#),
            http_response(204, ""),
            http_response(200, r#"{"code":10003}"#),
            http_response(204, ""),
        ])
        .await;
        let client = client_for(addr);
        let option = batch_tenant();
        let mut edit = StreamUpdate::new("om_edit".parse().unwrap(), Duration::from_secs(60));
        assert!(edit.flush(&client, &option).await.unwrap().is_none());
        edit.push("A").unwrap();
        assert!(edit.flush(&client, &option).await.unwrap().is_some());
        edit.push("B").unwrap();
        edit.push("C").unwrap();
        assert!(edit.pending());
        assert!(edit.flush(&client, &option).await.unwrap().is_none());
        tokio::time::pause();
        tokio::time::advance(Duration::from_secs(60)).await;
        tokio::time::resume();
        assert_eq!(
            edit.flush(&client, &option).await.unwrap_err().api_code(),
            Some(10002)
        );
        assert!(edit.pending());
        assert!(edit.flush(&client, &option).await.unwrap().is_some());
        tokio::time::pause();
        tokio::time::advance(Duration::from_secs(60)).await;
        tokio::time::resume();
        assert!(edit.flush(&client, &option).await.unwrap().is_none());
        edit.push("D").unwrap();
        assert_eq!(
            edit.finish(&client, &option).await.unwrap_err().api_code(),
            Some(10003)
        );
        assert!(edit.pending() && !edit.is_finished());
        assert!(edit.finish(&client, &option).await.unwrap().is_some());
        assert!(edit.is_finished() && !edit.pending());
        assert!(edit.finish(&client, &option).await.unwrap().is_none());
        assert!(edit.push("E").is_err());
        assert_eq!(edit.content(), "ABCD");
        let sent = requests.lock().unwrap();
        assert_eq!(sent.len(), 5);
        for (request, text) in sent.iter().zip(["A", "ABC", "ABC", "ABCD", "ABCD"]) {
            check(
                request,
                "PUT /open-apis/im/v1/messages/om_edit",
                "batch-tenant",
                Some(json!({
                    "msg_type":"text","content":json!({"text":text}).to_string()
                })),
            );
        }
        server.abort();
    }
}

#[tokio::test]
async fn a_success_without_a_usable_receipt_is_not_resubmitted() {
    let expected_chat = "oc_chat".parse().unwrap();
    let expected_root = "om_root".parse().unwrap();
    let message = reply_text("om_parent")
        .uuid("write-once")
        .expect_chat(&expected_chat)
        .expect_root(&expected_root);
    let invalid = Some(ResponseFieldFailure::Invalid);
    let conflict = Some(ResponseFieldFailure::Conflict);
    for (response, field, reason) in [
        (json!({"code":0}), "data", None),
        (json!({"code":0,"data":null}), "data", None),
        (json!({"code":0,"data":{}}), "data.message_id", None),
        (
            json!({"code":0,"data":{"message_id":""}}),
            "data.message_id",
            invalid,
        ),
        (
            json!({"code":0,"data":{"message_id":" "}}),
            "data.message_id",
            invalid,
        ),
        (
            json!({"code":0,"data":{"message_id":37}}),
            "data.message_id",
            invalid,
        ),
        (
            json!({"code":0,"data":{"message_id":"om_ok"}}),
            "data.chat_id",
            None,
        ),
        (
            json!({"code":0,"data":{"message_id":"om_ok","chat_id":"private-other"}}),
            "data.chat_id",
            conflict,
        ),
        (
            json!({"code":0,"data":{"message_id":"om_ok","chat_id":"oc_chat","parent_id":"om_root"}}),
            "data.root_id",
            None,
        ),
        (
            json!({"code":0,"data":{"message_id":"om_ok","chat_id":"oc_chat","root_id":"private-other"}}),
            "data.root_id",
            conflict,
        ),
    ] {
        let (addr, server, requests) = mock_server_with_requests(vec![
            http_response_with_headers(
                200,
                "Content-Type: application/json\r\nX-Tt-Logid: safe-log\r\n",
                &response.to_string(),
            ),
            success(json!({"message_id":"wrong","chat_id":"oc_chat","root_id":"om_root"})),
        ])
        .await;
        let error = client_for(addr)
            .im()
            .message
            .send(&message, &batch_tenant())
            .await
            .unwrap_err();
        assert_eq!(error.submission_state(), SubmissionState::InvalidReceipt);
        assert_eq!(error.status(), Some(200));
        assert_eq!(error.log_id(), Some("safe-log"));
        assert!(!format!("{error:?} {error}").contains("private-"));
        let observed = match error {
            LarkError::MissingResponseField { field, .. } => (field, None),
            LarkError::InvalidResponseField { field, reason, .. } => (field, Some(reason)),
            error => panic!("unexpected failure {error:?}"),
        };
        assert_eq!(observed, (field, reason));
        assert_eq!(requests.lock().unwrap().len(), 1);
        server.abort();
    }
}

#[tokio::test]
async fn receipts_keep_independent_relationships_without_guessing_the_topic() {
    let (addr,server,requests) = mock_server_with_requests(vec![
        http_response_with_headers(200,"Content-Type: application/json\r\nX-Request-Id: safe-id\r\n",
            r#"{"code":0,"data":{"message_id":"om_sent","chat_id":"oc_group","thread_id":"omt_topic",
                "parent_id":"om_root","root_id":"om_root","upper_message_id":"om_upper","create_time":"123",
                "sync_to_chat_info":{"thread_id":"omt_sync","related_message_id":"om_link"},
                "body":{"content":"private-body"}}}"#),
        success(json!({"message_id":"om_second","parent_id":"om_parent","root_id":"","thread_id":""})),
        success(json!({"message_id":"om_third","thread_id":"   "})),
        success(json!({"message_id":"om_fourth","chat_id":"oc_other"})),
        http_response(200,r#"{"code":230020,"msg":"private-rejected","data":"wrong shape"}"#),
    ]).await;
    let client = client_for(addr);
    let im = client.im();
    let parent = "om_parent".parse().unwrap();
    let destination = Destination::reply_in_thread(&parent);
    let stored = serde_json::to_string(&destination).unwrap();
    let restored: Destination = serde_json::from_str(&stored).unwrap();
    assert_eq!(destination, restored);
    let message = SendMessage::new(restored, OutboundContent::text("private-text"));
    let option = batch_tenant();
    let sent = im.message.send(&message, &option).await.unwrap();
    assert_eq!(sent.message_id().as_str(), "om_sent");
    assert_eq!(sent.chat_id().unwrap().as_str(), "oc_group");
    assert_eq!(sent.root_id().unwrap().as_str(), "om_root");
    assert_eq!(sent.parent_id().unwrap().as_str(), "om_root");
    assert_eq!(sent.thread_id().unwrap().as_str(), "omt_topic");
    assert_eq!(sent.upper_message_id().unwrap().as_str(), "om_upper");
    let link = sent.sync_to_chat_info().unwrap();
    assert_eq!(link.thread_id.require().unwrap().as_str(), "omt_sync");
    assert_eq!(
        link.related_message_id.require().unwrap().as_str(),
        "om_link"
    );
    assert_eq!(sent.data().create_time.as_deref(), Some("123"));
    assert_eq!(sent.api_resp().request_id(), Some("safe-id"));
    assert!(String::from_utf8_lossy(&sent.api_resp().raw_body).contains("private-body"));
    assert!(!format!("{message:?} {sent:?} {:?}", sent.data()).contains("private-"));
    let next = im.message.send(&message, &option).await.unwrap();
    assert_eq!(next.parent_id(), Some(&parent));
    assert!(next.root_id().is_none() && next.thread_id().is_none() && next.chat_id().is_none());
    assert!(matches!(
        im.message.send(&message, &option).await,
        Err(LarkError::InvalidResponseField {
            field: "data.thread_id",
            reason: ResponseFieldFailure::Invalid,
            ..
        })
    ));
    let create = create_text(chat_recipient("oc_group"));
    assert!(matches!(
        im.message.send(&create, &option).await,
        Err(LarkError::InvalidResponseField {
            field: "data.chat_id",
            reason: ResponseFieldFailure::Conflict,
            ..
        })
    ));
    let error = im.message.send(&message, &option).await.unwrap_err();
    assert_eq!(error.api_code(), Some(230020));
    assert_eq!(
        error.submission_state(),
        larksuite_oapi_sdk_rs::SubmissionState::Rejected
    );
    assert_eq!(requests.lock().unwrap().len(), 5);
    server.abort();
}

#[tokio::test]
async fn outbound_content_selects_only_its_own_wire_fields() {
    let (addr, server, requests) =
        mock_server_with_requests(vec![success(json!({"message_id":"om_ok"}))]).await;
    let client = client_for(addr);
    let destination = Destination::Create(chat_recipient("oc_chat"));
    let person = MentionTarget::Person(PersonId::OpenId("ou_1".parse().unwrap()));
    let post = RichPost::new(
        "en_us",
        PostBody::new("Progress")
            .paragraph([
                PostElement::Mention {
                    user_id: person.clone(),
                },
                PostElement::Text {
                    text: "hello".into(),
                },
                PostElement::Link {
                    text: "example".into(),
                    href: "https://example.com".into(),
                },
            ])
            .markdown("**done**")
            .paragraph([PostElement::Image {
                image_key: "img_1".parse().unwrap(),
            }])
            .paragraph([PostElement::Video {
                file_key: "file_1".parse().unwrap(),
                image_key: None,
            }])
            .paragraph([PostElement::Emotion {
                emoji_type: "SMILE".into(),
            }])
            .paragraph([PostElement::CodeBlock {
                text: "1+2".into(),
                language: Some("RUST".into()),
            }])
            .paragraph([PostElement::Divider]),
    )
    .translation("zh_cn", PostBody::new("进度").markdown("完成"));
    let cases = [
        (
            OutboundContent::text_with_mentions(
                "hello",
                [(&person, r#"A"</at>&"#), (&MentionTarget::Everyone, "all")],
            )
            .unwrap(),
            "text",
            json!({"text":r#"<at user_id="ou_1">A&quot;&lt;/at&gt;&amp;</at> <at user_id="all">all</at> hello"#}),
        ),
        (
            OutboundContent::post(post),
            "post",
            json!({
                "en_us":{"title":"Progress","content":[
                    [{"tag":"at","user_id":"ou_1"},{"tag":"text","text":"hello"},{"tag":"a","text":"example","href":"https://example.com"}],
                    [{"tag":"md","text":"**done**"}],[{"tag":"img","image_key":"img_1"}],[{"tag":"media","file_key":"file_1"}],
                    [{"tag":"emotion","emoji_type":"SMILE"}],[{"tag":"code_block","text":"1+2","language":"RUST"}],[{"tag":"hr"}]
                ]},
                "zh_cn":{"title":"进度","content":[[{"tag":"md","text":"完成"}]]}
            }),
        ),
        (
            OutboundContent::attachment(&Attachment::Image("img_1".parse().unwrap())),
            "image",
            json!({"image_key":"img_1"}),
        ),
        (
            OutboundContent::attachment(&Attachment::File {
                file_key: "file_1".parse().unwrap(),
                file_name: Some("private-name".into()),
            }),
            "file",
            json!({"file_key":"file_1"}),
        ),
        (
            OutboundContent::attachment(&Attachment::Audio {
                file_key: "audio_1".parse().unwrap(),
                duration_ms: Some(200),
            }),
            "audio",
            json!({"file_key":"audio_1"}),
        ),
        (
            OutboundContent::attachment(&Attachment::Video {
                file_key: "video_1".parse().unwrap(),
                duration_ms: Some(400),
                file_name: None,
                cover_image_key: Some("img_1".parse().unwrap()),
            }),
            "media",
            json!({"file_key":"video_1","image_key":"img_1"}),
        ),
        (
            OutboundContent::attachment(&Attachment::Sticker("sticker_1".parse().unwrap())),
            "sticker",
            json!({"file_key":"sticker_1"}),
        ),
        (
            OutboundContent::share_chat("oc_share".parse().unwrap()),
            "share_chat",
            json!({"chat_id":"oc_share"}),
        ),
        (
            OutboundContent::share_user("ou_share".parse().unwrap()),
            "share_user",
            json!({"user_id":"ou_share"}),
        ),
    ];
    for (idx, (content, kind, expected)) in cases.into_iter().enumerate() {
        let message = SendMessage::new(destination.clone(), content);
        client
            .im()
            .message
            .send(&message, &batch_tenant())
            .await
            .unwrap();
        let sent = requests.lock().unwrap();
        assert_eq!(sent.len(), idx + 1);
        assert!(sent[idx].starts_with("POST /open-apis/im/v1/messages?receive_id_type=chat_id "));
        let body = sent[idx].split_once("\r\n\r\n").unwrap().1;
        assert_eq!(body.len(), message.encoded_len(None).unwrap());
        let value: serde_json::Value = serde_json::from_str(body).unwrap();
        assert_eq!(value["msg_type"], kind);
        assert_eq!(value["receive_id"], "oc_chat");
        assert_eq!(value.as_object().unwrap().len(), 3);
        let nested: serde_json::Value =
            serde_json::from_str(value["content"].as_str().unwrap()).unwrap();
        assert_eq!(nested, expected);
    }
    server.abort();
}

#[tokio::test]
async fn encoded_json_limits_include_metadata_unicode_and_both_levels_of_escaping() {
    let (addr, server, requests) =
        mock_server_with_requests(vec![success(json!({"message_id":"om_ok"}))]).await;
    let client = client_for(addr);
    let mode = MessageSendMode::Proactive;
    let im = client.im().with_send_mode(mode);
    for (limit, post) in [(30 * 1024, true), (150 * 1024, false)] {
        let build = |text: String| {
            SendMessage::new(
                Destination::Create(chat_recipient("oc_中")),
                if post {
                    OutboundContent::markdown(text)
                } else {
                    OutboundContent::text(text)
                },
            )
            .uuid("key 🦀")
        };
        let mut text = "中🦀\r\n\"\\\t".repeat(256);
        let used = build(text.clone()).encoded_len(Some(mode)).unwrap();
        text.push_str(&"x".repeat(limit - used));
        let exact = build(text.clone());
        assert_eq!(exact.encoded_len(Some(mode)).unwrap(), limit);
        im.message.send(&exact, &batch_user()).await.unwrap();
        let wire = requests.lock().unwrap().last().unwrap().clone();
        assert_eq!(wire.split_once("\r\n\r\n").unwrap().1.len(), limit);
        text.push('!');
        let error = im
            .message
            .send(&build(text), &batch_user())
            .await
            .unwrap_err();
        assert_eq!(error.submission_state(), SubmissionState::NotSubmitted);
    }
    assert_eq!(requests.lock().unwrap().len(), 2);
    server.abort();
}

#[cfg(feature = "messaging")]
#[tokio::test]
async fn a_long_text_is_one_complete_message_even_through_channel_messaging() {
    let (addr, server, requests) =
        mock_server_with_requests(vec![success(json!({"message_id":"om_ok"}))]).await;
    let client = client_for(addr);
    let text = "中".repeat(7000);
    let request = SendMessage::new(
        Destination::Create(chat_recipient("oc_chat")),
        OutboundContent::text(&text),
    )
    .uuid("only-once");
    client
        .channel_messaging()
        .send(&request, &batch_tenant())
        .await
        .unwrap();
    let sent = requests.lock().unwrap();
    assert_eq!(sent.len(), 1);
    check(
        &sent[0],
        "POST /open-apis/im/v1/messages?receive_id_type=chat_id",
        "batch-tenant",
        Some(
            json!({"receive_id":"oc_chat","msg_type":"text","uuid":"only-once",
            "content":json!({"text":text}).to_string()}),
        ),
    );
    server.abort();
}

#[tokio::test]
async fn invalid_delivery_combinations_stop_before_credentials() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .build()
        .unwrap();
    let im = client.im();
    let dest = Destination::Create(chat_recipient("oc_chat"));
    let option = RequestOption::default();
    let person = MentionTarget::Person(PersonId::UserId("all".parse().unwrap()));
    assert!(OutboundContent::text_with_mentions("message", [(&person, "someone")]).is_err());
    assert!(ReactionType::new("   ").is_err());
    for body in [
        PostBody::new("empty"),
        PostBody::new("").paragraph([]),
        PostBody::new("").paragraph([PostElement::Mention { user_id: person }]),
        PostBody::new("").paragraph([
            PostElement::Markdown { text: "md".into() },
            PostElement::Divider,
        ]),
        PostBody::new("").paragraph([
            PostElement::Image {
                image_key: "image".parse().unwrap(),
            },
            PostElement::Divider,
        ]),
        PostBody::new("").paragraph([PostElement::Link {
            text: "x".into(),
            href: "".into(),
        }]),
    ] {
        let message = SendMessage::new(
            dest.clone(),
            OutboundContent::post(RichPost::new("en_us", body)),
        );
        assert!(matches!(
            im.message.send(&message, &option).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    let request = create_text(chat_recipient("oc_chat")).expect_chat(&"oc_other".parse().unwrap());
    assert!(matches!(
        im.message.send(&request, &option).await,
        Err(LarkError::IllegalParam(_))
    ));
    for ids in [vec![], vec!["om_ok".parse().unwrap(); 101]] {
        assert!(matches!(
            im.message
                .merge_forward(
                    &ids,
                    ForwardTarget::Recipient(&chat_recipient("oc_chat")),
                    None,
                    &option
                )
                .await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    server.abort();
    assert!(requests.lock().unwrap().is_empty());
}

#[tokio::test]
async fn edits_accept_empty_success_and_merged_forwards_preserve_invalid_items() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(204, ""),
        http_response(204, ""),
        http_response(204, ""),
        success(
            json!({"message":{"message_id":"om_forward"},"invalid_message_id_list":["om_gone"]}),
        ),
        success(json!({"invalid_message_id_list":["om_one","om_gone"]})),
        success(json!({})),
        success(json!({"reaction_id":" "})),
    ])
    .await;
    let client = client_for(addr);
    let option = batch_user();
    let im = client.im();
    let id = "om_one".parse::<MessageId>().unwrap();
    let edit = im
        .message
        .update(&id, &EditableContent::Text("edited".into()), &option)
        .await
        .unwrap();
    assert!(edit.success() && edit.data.is_none());
    assert!(
        im.message
            .patch(&id, &v1_document("new", "text"), &option)
            .await
            .unwrap()
            .success()
    );
    assert!(im.message.delete(&id, &option).await.unwrap().success());
    let ids = [id.clone(), "om_gone".parse().unwrap()];
    let target = chat_recipient("oc_chat");
    let data = im
        .message
        .merge_forward(&ids, ForwardTarget::Recipient(&target), None, &option)
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(
        data.message.unwrap().message_id.require().unwrap().as_str(),
        "om_forward"
    );
    assert_eq!(
        data.invalid_message_id_list.unwrap()[0]
            .require()
            .unwrap()
            .as_str(),
        "om_gone"
    );
    let data = im
        .message
        .merge_forward(&ids, ForwardTarget::Recipient(&target), None, &option)
        .await
        .unwrap()
        .data
        .unwrap();
    assert!(data.message.is_none());
    assert_eq!(data.invalid_message_id_list.unwrap().len(), 2);
    for _ in 0..2 {
        let err = im
            .message_reaction
            .create(&id, &ReactionType::new("SMILE").unwrap(), &option)
            .await
            .unwrap_err();
        assert_eq!(
            err.submission_state(),
            larksuite_oapi_sdk_rs::SubmissionState::InvalidReceipt
        );
    }
    server.abort();
    assert_eq!(requests.lock().unwrap().len(), 7);
}

mod history {
    use larksuite_oapi_sdk_rs::events::im::P2MessageReceiveV1;
    use larksuite_oapi_sdk_rs::service::im::{
        ContentLimit, DecodeOptions, ForwardBody, ForwardOptions, MessageCardFormat,
        MessageContainer, MessageContentError, MessageMatch, MessageReference, MgetMessageQuery,
        UserIdType,
    };
    use larksuite_oapi_sdk_rs::{LarkError, ResponseFieldFailure};
    use serde_json::json;

    use super::{batch_tenant, batch_user, check, client_for};
    use crate::common::{http_response_with_headers, mock_server_with_requests, success};

    #[tokio::test]
    async fn two_triggers_can_read_one_common_reference_and_verify_separate_threads() {
        let root = "om_shared".parse().unwrap();
        let chat = "oc_room".parse().unwrap();
        let (addr, server, requests) = mock_server_with_requests(vec![
            success(json!({"items":[
                {"message_id":"om_child","upper_message_id":"om_shared","chat_id":"oc_origin"},
                {"message_id":"om_shared","chat_id":"oc_room","msg_type":"merge_forward"}
            ]})),
            success(
                json!({"items":[{"message_id":"om_a","chat_id":"oc_room","thread_id":"omt_a"}]}),
            ),
            success(json!({"has_more":false,"items":[
                {"message_id":"om_reply_a","thread_id":"omt_a","chat_id":"oc_room"}
            ]})),
            success(
                json!({"items":[{"message_id":"om_b","chat_id":"oc_room","thread_id":"omt_b"}]}),
            ),
            success(json!({"has_more":false,"items":[
                {"message_id":"om_reply_b","thread_id":"omt_b","chat_id":"oc_room"}
            ]})),
        ])
        .await;
        let client = client_for(addr);
        let messages = client.im().message;
        let option = batch_user();
        let common = MessageReference::new(&root).in_chat(&chat);
        let response = messages
            .get_by_query(
                &common
                    .query()
                    .user_id_type(UserIdType::UnionId)
                    .with_sender_name(false)
                    .card_format(MessageCardFormat::Original),
                &option,
            )
            .await
            .unwrap();
        for user in ["a", "b"] {
            let event: P2MessageReceiveV1 = serde_json::from_value(json!({
                "sender":{"sender_id":{"open_id":format!("ou_{user}")}},
                "message":{
                    "message_id":format!("om_{user}"),"root_id":"om_shared","parent_id":"om_parent",
                    "thread_id":format!("omt_{user}"),"chat_id":"oc_room"
                }
            }))
            .unwrap();
            let ids = event.message.identifiers().unwrap();
            let reference =
                MessageReference::new(ids.root_id().unwrap()).in_chat(ids.chat_id().unwrap());
            let shared = response.resolve(reference).unwrap();
            assert_eq!(shared.message_id.require().unwrap(), &root);
            assert_ne!(ids.parent_id(), Some(&root));
            let thread = ids.thread_id().unwrap();
            let error = response.resolve(reference.in_thread(thread)).unwrap_err();
            assert!(matches!(
                error,
                LarkError::MissingResponseField {
                    field: "data.items[].thread_id",
                    ..
                }
            ));
            let trigger = MessageReference::new(ids.message_id())
                .in_chat(&chat)
                .in_thread(thread);
            let own = messages
                .get_by_query(
                    &trigger
                        .query()
                        .with_sender_name(true)
                        .card_format(MessageCardFormat::Raw),
                    &option,
                )
                .await
                .unwrap();
            assert_eq!(
                own.resolve(trigger).unwrap().message_id.require().unwrap(),
                ids.message_id()
            );
            let replies = messages
                .list(MessageContainer::Thread(thread), &option)
                .await
                .unwrap()
                .into_data()
                .unwrap()
                .items
                .unwrap();
            assert_eq!(replies.len(), 1);
            assert_eq!(replies[0].thread_id.valid(), Some(thread));
            assert_eq!(
                replies[0].message_id.require().unwrap().as_str(),
                format!("om_reply_{user}")
            );
        }
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 5);
        check(
            &requests[0],
            "GET /open-apis/im/v1/messages/om_shared?card_msg_content_type=user_card_content&user_id_type=union_id&with_sender_name=false",
            "batch-user",
            None,
        );
        for (pair, suffix) in requests[1..].as_chunks::<2>().0.iter().zip(["a", "b"]) {
            check(
                &pair[0],
                &format!(
                    "GET /open-apis/im/v1/messages/om_{suffix}?card_msg_content_type=raw_card_content&with_sender_name=true"
                ),
                "batch-user",
                None,
            );
            check(
                &pair[1],
                &format!(
                    "GET /open-apis/im/v1/messages?container_id=omt_{suffix}&container_id_type=thread"
                ),
                "batch-user",
                None,
            );
        }
        server.abort();
    }

    #[tokio::test]
    async fn reference_scope_errors_never_include_a_foreign_or_deleted_body() {
        let id = "om_selected".parse().unwrap();
        let chat = "oc_room".parse().unwrap();
        let thread = "omt_one".parse().unwrap();
        let reference = MessageReference::new(&id).in_chat(&chat).in_thread(&thread);
        let mut responses = Vec::new();
        let cases = [
            (json!([]), "data.items[].message_id", None),
            (
                json!([{"message_id":"om_other"}]),
                "data.items[].message_id",
                None,
            ),
            (
                json!([{"message_id":"om_selected"},{"message_id":"om_selected"}]),
                "data.items[].message_id",
                Some(ResponseFieldFailure::Conflict),
            ),
            (
                json!([{"message_id":"om_selected","upper_message_id":"om_container"}]),
                "data.items[].upper_message_id",
                Some(ResponseFieldFailure::Conflict),
            ),
            (
                json!([{"message_id":"om_selected","upper_message_id":17}]),
                "data.items[].upper_message_id",
                Some(ResponseFieldFailure::Invalid),
            ),
            (
                json!([{"message_id":"om_selected","chat_id":"oc_private"}]),
                "data.items[].chat_id",
                Some(ResponseFieldFailure::Conflict),
            ),
            (
                json!([{"message_id":"om_selected","chat_id":{"invalid":"private"}}]),
                "data.items[].chat_id",
                Some(ResponseFieldFailure::Invalid),
            ),
            (
                json!([{"message_id":"om_selected"}]),
                "data.items[].chat_id",
                None,
            ),
            (
                json!([{"message_id":"om_selected","chat_id":"oc_room","thread_id":"omt_private"}]),
                "data.items[].thread_id",
                Some(ResponseFieldFailure::Conflict),
            ),
            (
                json!([{"message_id":"om_selected","chat_id":"oc_room","thread_id":"  "}]),
                "data.items[].thread_id",
                Some(ResponseFieldFailure::Invalid),
            ),
            (
                json!([{"message_id":"om_selected","chat_id":"oc_room","thread_id":"omt_one","deleted":true}]),
                "data.items[].deleted",
                Some(ResponseFieldFailure::Conflict),
            ),
        ];
        for (items, _, _) in &cases {
            let mut items = items.clone();
            for item in items.as_array_mut().unwrap() {
                item["body"] = json!({"content":"private message"});
            }
            responses.push(http_response_with_headers(
                200,
                "Content-Type: application/json\r\nX-Tt-Logid: reference-log\r\n",
                &json!({"code":0,"data":{"items":items}}).to_string(),
            ));
        }
        let (addr, server, requests) = mock_server_with_requests(responses).await;
        let client = client_for(addr);
        for (_, expected, reason) in &cases {
            let response = client
                .im()
                .message
                .get_by_query(&reference.query(), &batch_tenant())
                .await
                .unwrap();
            let error = response.resolve(reference).unwrap_err();
            assert!(!format!("{error:?} {error}").contains("private"));
            assert_eq!(error.status(), Some(200));
            assert_eq!(error.log_id(), Some("reference-log"));
            match error {
                LarkError::MissingResponseField { field, .. } => {
                    assert_eq!(field, *expected);
                    assert!(reason.is_none());
                }
                LarkError::InvalidResponseField {
                    field,
                    reason: actual,
                    ..
                } => {
                    assert_eq!(field, *expected);
                    assert_eq!(Some(&actual), reason.as_ref());
                }
                other => panic!("unexpected error: {other:?}"),
            }
        }
        assert_eq!(requests.lock().unwrap().len(), cases.len());
        server.abort();
    }

    #[tokio::test]
    async fn batch_matching_preserves_duplicates_and_separates_missing_from_deleted() {
        let inputs = [
            "om_z",
            "om_missing",
            "om_a",
            "om_z",
            "om_dup",
            "om_deleted",
            "om_child",
        ];
        let query = MgetMessageQuery::new(inputs.map(|id| id.parse().unwrap()))
            .unwrap()
            .with_sender_name(false);
        let (addr, server, requests) = mock_server_with_requests(vec![success(json!({"items":[
            {"message_id":"om_dup"}, {"message_id":"om_a"}, {"message_id":"om_z"},
            {"message_id":"om_child","upper_message_id":"om_z"},
            {"message_id":"om_dup"}, {"message_id":"om_deleted","deleted":true},
            {"message_id":"om_unknown"}, {"message_id":17}
        ]}))])
        .await;
        let client = client_for(addr);
        let response = client
            .im()
            .message
            .mget(&query, &batch_tenant())
            .await
            .unwrap();
        let matched = query.matches(&response).unwrap().collect::<Vec<_>>();
        assert_eq!(
            matched
                .iter()
                .map(|(id, _)| id.as_str())
                .collect::<Vec<_>>(),
            inputs
        );
        assert_eq!(query.message_ids().len(), 7);
        for index in [0, 2, 3] {
            let MessageMatch::Found(message) = matched[index].1 else {
                panic!("expected a match")
            };
            assert_eq!(
                message.message_id.require().unwrap().as_str(),
                inputs[index]
            );
        }
        assert!(matches!(matched[1].1, MessageMatch::Missing));
        assert!(matches!(matched[4].1, MessageMatch::Duplicate));
        assert!(matches!(matched[5].1, MessageMatch::Deleted));
        assert!(matches!(matched[6].1, MessageMatch::Enclosed));
        assert_eq!(
            response
                .data
                .as_ref()
                .unwrap()
                .items
                .as_ref()
                .unwrap()
                .len(),
            8
        );
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 1);
        check(
            &requests[0],
            concat!(
                "GET /open-apis/im/v1/messages/mget?message_ids=om_a",
                "&message_ids=om_child&message_ids=om_deleted&message_ids=om_dup",
                "&message_ids=om_missing&message_ids=om_z&message_ids=om_z&with_sender_name=false"
            ),
            "batch-tenant",
            None,
        );
        server.abort();
    }

    fn enclosed_text(id: &str, upper: &str, text: &str) -> serde_json::Value {
        json!({
            "message_id":id, "upper_message_id":upper, "msg_type":"text",
            "create_time":"1234", "body":{"content":json!({"text":text}).to_string()}
        })
    }

    #[tokio::test]
    async fn nested_forwards_preserve_wire_order_and_only_link_unique_reachable_children() {
        let card_fixture: serde_json::Value =
            serde_json::from_str(include_str!("fixtures/card_protocol/received_cards.json"))
                .unwrap();
        let wrapped = card_fixture["fixtures"]
            .as_array()
            .unwrap()
            .iter()
            .find(|fixture| fixture["id"] == "cli-wrapped")
            .unwrap();
        let items = vec![
            json!({"message_id":"om_nested","upper_message_id":"om_root","msg_type":"merge_forward"}),
            enclosed_text("om_z", "om_nested", "first"),
            json!({"message_id":"om_root","chat_id":"oc_current","msg_type":"merge_forward"}),
            json!({
                "message_id":"om_a","upper_message_id":"om_nested","msg_type":"interactive",
                "chat_id":"oc_origin","thread_id":"omt_origin","create_time":"1234",
                "body":{"content":wrapped["raw"]}
            }),
            enclosed_text("om_live", "om_root", "second"),
            json!({"message_id":"om_deleted","upper_message_id":"om_root",
                "msg_type":"merge_forward","deleted":true,"body":{"content":"private"}}),
            enclosed_text("om_hidden", "om_deleted", "private"),
            enclosed_text("om_unlinked", "om_live", "private"),
            enclosed_text("om_orphan", "om_absent", "private"),
            enclosed_text("om_foreign", "", "private"),
            json!({"message_id":"om_outside","msg_type":"merge_forward","chat_id":"oc_elsewhere"}),
            enclosed_text("om_foreign_child", "om_outside", "private"),
            json!({"message_id":"om_dup","upper_message_id":"om_root","msg_type":"merge_forward"}),
            enclosed_text("om_dup", "om_other", "private"),
            enclosed_text("om_dup_child", "om_dup", "private"),
            json!({"message_id":"om_self","upper_message_id":"om_self","msg_type":"merge_forward"}),
            json!({"message_id":"om_cycle1","upper_message_id":"om_cycle2","msg_type":"merge_forward"}),
            json!({"message_id":"om_cycle2","upper_message_id":"om_cycle1","msg_type":"merge_forward"}),
            json!({"message_id":45,"upper_message_id":"om_root","msg_type":"text"}),
            json!({"message_id":"om_malformed","upper_message_id":true,"msg_type":"merge_forward"}),
            json!({"message_id":"om_bad","upper_message_id":"om_root","msg_type":"text","body":{"content":"private"}}),
            json!({"message_id":"om_new","upper_message_id":"om_root","msg_type":"future","body":{"content":"private"}}),
        ];
        let (addr, server, requests) =
            mock_server_with_requests(vec![success(json!({"items":items}))]).await;
        let client = client_for(addr);
        let chat = "oc_current".parse().unwrap();
        let root = "om_root".parse().unwrap();
        let reference = MessageReference::new(&root).in_chat(&chat);
        let response = client
            .im()
            .message
            .get_by_query(&reference.query(), &batch_user())
            .await
            .unwrap();
        let options = ForwardOptions::default().max_items(items.len());
        let tree = response.expand_forward(reference, &options).unwrap();
        assert_eq!(
            tree.entries
                .iter()
                .map(|e| (e.message_id.as_str(), e.depth))
                .collect::<Vec<_>>(),
            [
                ("om_nested", 1),
                ("om_z", 2),
                ("om_a", 2),
                ("om_live", 1),
                ("om_deleted", 1),
                ("om_bad", 1),
                ("om_new", 1)
            ]
        );
        assert_eq!(tree.omitted_items, 14);
        assert!(!tree.depth_limited && !tree.text_limited);
        let entries = &tree.entries;
        assert!(matches!(entries[0].body, ForwardBody::Container));
        assert_eq!(entries[2].upper_message_id.as_str(), "om_nested");
        assert_eq!(entries[2].source_chat_id.unwrap().as_str(), "oc_origin");
        assert_eq!(entries[2].source_thread_id.unwrap().as_str(), "omt_origin");
        let text: Vec<_> = entries
            .iter()
            .filter_map(|entry| match &entry.body {
                ForwardBody::Text(t) => Some(t.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(text, ["first", "inside", "second"]);
        assert!(matches!(entries[4].body, ForwardBody::Deleted));
        assert!(matches!(
            entries[5].body,
            ForwardBody::Unreadable(LarkError::MessageContent(MessageContentError::Json { .. }))
        ));
        assert!(matches!(entries[6].body, ForwardBody::Unknown));
        for secret in ["private", "oc_origin", "om_nested", "inside"] {
            assert!(!format!("{tree:?}").contains(secret));
        }
        let wrong_chat = "oc_origin".parse().unwrap();
        let wrong_scope = reference.in_chat(&wrong_chat);
        assert!(response.expand_forward(wrong_scope, &options).is_err());
        let child = "om_nested".parse().unwrap();
        assert!(
            response
                .expand_forward(MessageReference::new(&child), &options)
                .is_err()
        );
        let missing = "om_absent".parse().unwrap();
        assert!(
            response
                .expand_forward(MessageReference::new(&missing), &options)
                .is_err()
        );
        let omitted = response
            .expand_forward(reference, &options.max_depth(1))
            .unwrap();
        assert!(omitted.depth_limited);
        assert_eq!(omitted.omitted_items, 16);
        assert_eq!(requests.lock().unwrap().len(), 1);
        server.abort();
    }

    #[tokio::test]
    async fn forward_limits_bound_the_whole_input_and_all_utf8_previews() {
        let mut items = vec![json!({"message_id":"om_main","msg_type":"merge_forward"})];
        for index in 0..1024 {
            items.push(enclosed_text(&format!("om_{index}"), "om_main", "你好"));
        }
        let (addr, server, requests) =
            mock_server_with_requests(vec![success(json!({"items":items}))]).await;
        let root = "om_main".parse().unwrap();
        let reference = MessageReference::new(&root);
        let response = client_for(addr)
            .im()
            .message
            .get(&root, None, &batch_tenant())
            .await
            .unwrap();
        assert!(matches!(
            response.expand_forward(reference, &ForwardOptions::default()),
            Err(LarkError::MessageContent(MessageContentError::Limit(
                ContentLimit::ForwardItems
            )))
        ));
        let options = ForwardOptions::default().max_items(items.len());
        let tree = response
            .expand_forward(reference, &options.clone().max_text_bytes(9))
            .unwrap();
        assert_eq!(tree.entries.len(), 1024);
        assert_eq!(tree.omitted_items, 0);
        assert!(tree.text_limited);
        let texts: Vec<_> = tree
            .entries
            .iter()
            .filter_map(|entry| match &entry.body {
                ForwardBody::Text(text) => Some((text.as_str(), text.is_truncated())),
                _ => None,
            })
            .collect();
        assert_eq!(texts, [("你好", false), ("…", true)]);
        assert!(
            tree.entries[2..]
                .iter()
                .all(|entry| matches!(entry.body, ForwardBody::Omitted))
        );
        let per_item = options
            .clone()
            .decode_options(DecodeOptions::default().max_text_bytes(3));
        let tree = response.expand_forward(reference, &per_item).unwrap();
        assert!(tree.text_limited);
        assert!(tree.entries.iter().all(|entry| {
            matches!(&entry.body, ForwardBody::Text(t) if t.as_str() == "…" && t.is_truncated())
        }));
        let none = response
            .expand_forward(reference, &options.clone().max_text_bytes(0))
            .unwrap();
        assert!(
            none.entries
                .iter()
                .all(|entry| matches!(entry.body, ForwardBody::Omitted))
        );
        assert!(none.text_limited);
        let none = response
            .expand_forward(reference, &options.max_depth(0))
            .unwrap();
        assert!(none.entries.is_empty());
        assert!(none.depth_limited);
        assert_eq!(none.omitted_items, 1024);
        assert_eq!(requests.lock().unwrap().len(), 1);
        server.abort();
    }

    #[tokio::test]
    async fn deep_forwards_walk_iteratively_and_fail_closed_on_ambiguous_roots() {
        let mut items = vec![json!({"message_id":"om_0","msg_type":"merge_forward"})];
        for index in 1..=1024 {
            items.push(json!({
                "message_id":format!("om_{index}"),
                "upper_message_id":format!("om_{}",index-1),
                "msg_type":"merge_forward"
            }));
        }
        items.push(enclosed_text("om_leaf", "om_1024", "end"));
        let original = success(json!({"items":items}));
        let len = items.len();
        items.push(
            json!({"message_id":"om_0","msg_type":"merge_forward","upper_message_id":"om_1"}),
        );
        let (addr, server, requests) = mock_server_with_requests(vec![
            original,
            success(json!({"items":items})),
            success(json!({"items":[{"message_id":"om_0","msg_type":"text"}]})),
        ])
        .await;
        let root = "om_0".parse().unwrap();
        let reference = MessageReference::new(&root);
        let client = client_for(addr);
        let messages = client.im().message;
        let response = messages.get(&root, None, &batch_tenant()).await.unwrap();
        let options = ForwardOptions::default().max_items(len);
        let tree = response.expand_forward(reference, &options).unwrap();
        assert!(tree.depth_limited);
        assert_eq!(tree.entries.len(), 8);
        assert_eq!(tree.omitted_items, len - 9);
        let unlimited_depth = options.clone().max_depth(usize::MAX);
        let tree = response
            .expand_forward(reference, &unlimited_depth)
            .unwrap();
        assert_eq!(tree.entries.len(), 1025);
        assert_eq!(tree.entries.last().unwrap().depth, 1025);
        assert!(!tree.depth_limited);
        assert!(
            matches!(&tree.entries.last().unwrap().body,ForwardBody::Text(text) if text.as_str() == "end")
        );
        let response = messages.get(&root, None, &batch_tenant()).await.unwrap();
        assert!(matches!(
            response.expand_forward(reference, &options),
            Err(LarkError::MessageContent(MessageContentError::Limit(
                ContentLimit::ForwardItems
            )))
        ));
        assert!(matches!(
            response.expand_forward(reference, &options.max_items(len + 1)),
            Err(LarkError::InvalidResponseField {
                field: "data.items[].message_id",
                reason: ResponseFieldFailure::Conflict,
                ..
            })
        ));
        let response = messages.get(&root, None, &batch_tenant()).await.unwrap();
        assert!(matches!(
            response.expand_forward(reference, &ForwardOptions::default()),
            Err(LarkError::InvalidResponseField {
                field: "data.items[].msg_type",
                ..
            })
        ));
        assert_eq!(requests.lock().unwrap().len(), 3);
        server.abort();
    }
}
