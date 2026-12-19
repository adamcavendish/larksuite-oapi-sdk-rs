mod common;

use std::sync::Mutex;

use common::{
    check, http_response, http_response_with_headers, mock_server_with_requests, success,
};

use larksuite_oapi_sdk_rs::card::v1::{Card, CardDocument, Div, Element, Header, Text};
use larksuite_oapi_sdk_rs::card::v2::{
    Body as V2Body, Card as V2Card, CardDocument as V2CardDocument, Config as V2Config,
    Element as V2Element, Markdown as V2Markdown, ValidationError as V2ValidationError,
};
use larksuite_oapi_sdk_rs::req::RequestOption;
use larksuite_oapi_sdk_rs::service::im::v1::{
    BatchQueryChatReqBody, CreateMessageReqBody, ListMessageQuery, MessageType, MgetMessageQuery,
    PatchMessageReqBody, ReplyMessageReqBody, UpdateMessageReqBody,
};
use larksuite_oapi_sdk_rs::{AccessTokenType, ApiReq, LarkClient, LarkError};
use serde_json::json;
use tracing_subscriber::fmt::MakeWriter;

fn div(content: impl Into<String>) -> Element {
    Element::Div(Div::new(Text::lark_md(content)))
}

fn v1_document(title: impl Into<String>, content: impl Into<String>) -> CardDocument {
    CardDocument::new(Card::new().header(Header::new(title)).element(div(content)))
        .expect("test Card JSON 1.0 document must be valid")
}

fn client_for(addr: std::net::SocketAddr) -> LarkClient {
    LarkClient::builder("test_app_id", "test_secret")
        .base_url(format!("http://{addr}"))
        .disable_token_cache()
        .build()
        .unwrap()
}

#[test]
fn non_exhaustive_message_type_wrapper_serializes_as_string() {
    let known = CreateMessageReqBody::default().msg_type(MessageType::TEXT);
    let custom = CreateMessageReqBody::default().msg_type(MessageType::new("future_type"));

    assert_eq!(serde_json::to_value(known).unwrap()["msg_type"], "text");
    assert_eq!(
        serde_json::to_value(custom).unwrap()["msg_type"],
        "future_type"
    );
}

#[test]
fn reply_in_thread_body_serializes() {
    let body = ReplyMessageReqBody {
        msg_type: Some("text".to_string()),
        content: Some(r#"{"text":"hello"}"#.to_string()),
        reply_in_thread: Some(true),
        uuid: Some("uuid-1".to_string()),
    };

    let json = serde_json::to_value(&body).unwrap();
    assert_eq!(json["msg_type"], "text");
    assert_eq!(json["reply_in_thread"], true);
    assert_eq!(json["content"], r#"{"text":"hello"}"#);
}

#[test]
fn message_request_uuid_builders_serialize() {
    let create = CreateMessageReqBody::default().uuid("create-uuid");
    let reply = ReplyMessageReqBody::default()
        .reply_in_thread(true)
        .uuid("reply-uuid");

    let create_json = serde_json::to_value(create).unwrap();
    let reply_json = serde_json::to_value(reply).unwrap();
    assert_eq!(create_json["uuid"], "create-uuid");
    assert_eq!(reply_json["uuid"], "reply-uuid");
    assert_eq!(reply_json["reply_in_thread"], true);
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
            let result = if reply {
                let body = ReplyMessageReqBody {
                    uuid: uuid.map(str::to_owned),
                    ..Default::default()
                };
                client
                    .im()
                    .message
                    .reply("message", &body, &option)
                    .await
                    .map(|_| ())
            } else {
                let body = CreateMessageReqBody {
                    uuid: uuid.map(str::to_owned),
                    ..Default::default()
                };
                client
                    .im()
                    .message
                    .create("chat_id", &body, &option)
                    .await
                    .map(|_| ())
            };
            let requests = requests.lock().unwrap();
            if uuid == Some("same-message") {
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
                assert!(matches!(result, Err(LarkError::ServerTimeout(_))));
                assert_eq!(requests.len(), 1);
            }
            handle.abort();
        }
    }
}

#[tokio::test]
async fn single_attempt_writes_decode_api_errors_even_with_the_download_flag() {
    let (addr, _server, requests) = mock_server_with_requests(vec![http_response(
        200,
        r#"{"code":230001,"msg":"invalid message"}"#,
    )])
    .await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .max_retries(0)
        .build()
        .unwrap();
    let option = RequestOption {
        user_access_token: Some("test-user".into()),
        file_download: true,
        ..Default::default()
    };
    let result = client
        .im()
        .message
        .reply("message", &ReplyMessageReqBody::default(), &option)
        .await;
    assert!(matches!(result, Err(LarkError::Api(error)) if error.code == 230001));
    assert_eq!(requests.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn im_create_without_uuid_does_not_follow_a_write_redirect() {
    let (addr, handle, requests) = mock_server_with_requests(vec![
        http_response_with_headers(307, "Location: /unexpected-replay\r\n", ""),
        http_response(200, r#"{"code":0}"#),
    ])
    .await;
    let option = RequestOption {
        user_access_token: Some("test-user".into()),
        ..Default::default()
    };
    let result = client_for(addr)
        .im()
        .message
        .create("chat_id", &CreateMessageReqBody::default(), &option)
        .await;
    assert!(matches!(result, Err(LarkError::Http(aioduct::Error::Status(code))) if code == 307));
    assert_eq!(requests.lock().unwrap().len(), 1);
    handle.abort();
}

#[test]
fn card_document_must_validate_before_an_outbound_transport_can_use_it() {
    let error = V2CardDocument::new(V2Card::new()).unwrap_err();

    assert_eq!(error, V2ValidationError::V2RequiresSharedCard);
}

#[test]
fn card_can_be_sent_as_reply_and_patched_later() {
    let card = v1_document("Working", "Preparing answer");

    let reply = ReplyMessageReqBody::interactive_card(&card)
        .unwrap()
        .reply_in_thread(true);
    let reply_json = serde_json::to_value(&reply).unwrap();
    assert_eq!(reply_json["msg_type"], "interactive");
    assert_eq!(reply_json["reply_in_thread"], true);

    let reply_content: serde_json::Value =
        serde_json::from_str(reply_json["content"].as_str().unwrap()).unwrap();
    assert_eq!(reply_content["header"]["title"]["content"], "Working");

    let updated = v1_document("Done", "Final answer");
    let patch = PatchMessageReqBody::interactive_card(&updated).unwrap();
    let patch_json = serde_json::to_value(&patch).unwrap();
    let patch_content: serde_json::Value =
        serde_json::from_str(patch_json["content"].as_str().unwrap()).unwrap();
    assert_eq!(patch_content["header"]["title"]["content"], "Done");
}

#[test]
fn card_can_be_created_and_updated_as_interactive_message() {
    let card = v1_document("Live", "Initial");
    let create = CreateMessageReqBody::interactive_card("oc_group", &card).unwrap();
    let create_json = serde_json::to_value(&create).unwrap();
    assert_eq!(create_json["receive_id"], "oc_group");
    assert_eq!(create_json["msg_type"], "interactive");

    let update = UpdateMessageReqBody::interactive_card(&card).unwrap();
    let update_json = serde_json::to_value(&update).unwrap();
    assert_eq!(update_json["msg_type"], "interactive");
    assert!(update_json["content"].as_str().unwrap().contains("Live"));
}

#[test]
fn card_json_v2_document_can_use_the_same_im_transport_seam() {
    let document = V2CardDocument::new(
        V2Card::new()
            .config(V2Config::new().update_multi())
            .body(V2Body::new().element(V2Element::Markdown(V2Markdown::new("Ready")))),
    )
    .expect("test Card JSON 2.0 document must be valid");

    let create = CreateMessageReqBody::interactive_card("oc_group", &document).unwrap();
    let content: serde_json::Value =
        serde_json::from_str(create.content.as_deref().expect("card content")).unwrap();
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
    let body = ReplyMessageReqBody::interactive_card(&card)
        .unwrap()
        .reply_in_thread(true);

    let sent = client
        .im()
        .message
        .reply("om_root", &body, &RequestOption::default())
        .await
        .unwrap();
    assert_eq!(sent.data.unwrap().message_id.as_deref(), Some("om_live"));

    let final_card = v1_document("Done", "Final answer");
    let patch = PatchMessageReqBody::interactive_card(&final_card).unwrap();
    let patched = client
        .im()
        .message
        .patch("om_live", &patch, &RequestOption::default())
        .await
        .unwrap();
    assert!(patched.success());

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
    let query = MgetMessageQuery::new(["om_a+/%", "om_missing", "om_z", "om_z"])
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
    assert_eq!(items[0].message_id.as_deref(), Some("om_z"));
    assert_eq!(
        items[0].body.as_ref().unwrap().content.as_deref(),
        Some("raw card")
    );
    let bot = items[0].sender.as_ref().unwrap();
    assert_eq!(bot.id.as_deref(), Some("cli_bot"));
    assert_eq!(bot.open_bot_id.as_deref(), Some("ou_bot"));
    assert_eq!(bot.sender_name.as_deref(), Some("Helper"));
    assert_eq!(bot.sender_i18n_names.as_ref().unwrap()["fr_fr"], "Aide");
    assert!(items[1].sender.as_ref().unwrap().sender_name.is_none());
    let one = MgetMessageQuery::new(["om_one"]).unwrap();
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
    let body = BatchQueryChatReqBody::new(["oc_z", "oc_missing", "oc_a", "oc_z"]).unwrap();
    let items = chat
        .batch_query(&body, &batch_tenant())
        .await
        .unwrap()
        .data
        .unwrap()
        .items
        .unwrap();
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].chat_id.as_deref(), Some("oc_a"));
    assert_eq!(items[0].name.as_deref(), Some("Team"));
    assert_eq!(items[0].owner_id.as_deref(), Some("ou_owner"));
    assert_eq!(items[1].chat_mode.as_deref(), Some("p2p"));
    let one = BatchQueryChatReqBody::new(["oc_one"]).unwrap();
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
    let query = MgetMessageQuery::new((0..50).map(|i| format!("om_{i}")))
        .unwrap()
        .with_sender_name(false);
    let body = BatchQueryChatReqBody::new((0..50).map(|i| format!("oc_{i}"))).unwrap();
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
            MgetMessageQuery::new(ids),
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
            BatchQueryChatReqBody::new(ids),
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
    let query = MgetMessageQuery::new(["om_one"]).unwrap();
    let body = BatchQueryChatReqBody::new(["oc_one"]).unwrap();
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
    let query = ListMessageQuery::new("chat", "oc_chat");
    messages.list_by_query(&query, &batch_user()).await.unwrap();
    messages
        .list_by_query(
            &query.with_sender_name(true).raw_card_content(true),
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
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response_with_headers(
            200,
            "Content-Type: application/json\r\nX-Request-Id: safe-id\r\n",
            r#"{"code":9499,"msg":"private-echo","data":"private-bad"}"#,
        ),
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
    ])
    .await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .log_req_at_debug()
        .build()
        .unwrap();
    let im = client.im();
    let query = MgetMessageQuery::new(["om_private-id"]).unwrap();
    let body = BatchQueryChatReqBody::new(["oc_private-id"]).unwrap();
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
    assert!(matches!(limited, LarkError::RateLimited(_)));
    assert!(limited.to_string().contains("99991400"));
    assert!(limited.to_string().contains("safe-id"));
    assert!(matches!(malformed, LarkError::Http(_)));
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
            &ListMessageQuery::new("chat", "oc_private-list")
                .with_sender_name(true)
                .raw_card_content(true),
            &batch_user(),
        )
        .await
        .unwrap();
    im.message
        .get("om_neighbor", None, &batch_user())
        .await
        .unwrap();
    assert_eq!(requests.lock().unwrap().len(), 7);
    let captured = LOGS.lock().unwrap();
    let logs = String::from_utf8_lossy(&captured);
    assert_eq!(logs.matches("lark.request method=").count(), 7);
    assert!(logs.contains("/open-apis/im/v1/messages/mget"));
    assert!(logs.contains("/open-apis/im/v1/chats/batch_query"));
    assert!(logs.contains("/messages/om_neighbor"));
    assert!(!logs.contains("private-"));
    server.abort();
}
