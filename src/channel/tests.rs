use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
#[cfg(feature = "channel")]
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use crate::card::v1::{Card, CardDocument, Config, Header};
#[cfg(feature = "channel")]
use crate::event::{CardActionTriggerResponse, EventDispatcher, EventReq};
#[cfg(feature = "channel")]
use crate::events::im::{Mention, Message, MessageSender, P2MessageReceiveV1};
use crate::id::PersonId;
#[cfg(feature = "channel")]
use crate::id::{ChatId, MessageId, OpenId};
#[cfg(feature = "channel")]
use crate::id::{ReceivedId, UserId, UserIdentity};
#[cfg(feature = "channel")]
use crate::service::im::MessageResourceKey;
#[cfg(feature = "channel")]
use crate::service::im::v1::MessageType;
use crate::service::im::{
    Attachment, Destination, MentionTarget, OutboundContent, Recipient, SendMessage,
};
use crate::{LarkClient, RequestOption};

#[cfg(feature = "channel")]
use super::handler::{ChannelHandlers, emit_message_event, register_channel_handlers};
#[cfg(feature = "channel")]
use super::identity::BotIdentityCache;
#[cfg(feature = "channel")]
use super::state::ChannelState;
use super::*;

pub(super) fn tenant_option() -> RequestOption {
    RequestOption {
        tenant_access_token: Some("tenant-token".to_owned()),
        ..Default::default()
    }
}

fn client_for(addr: std::net::SocketAddr) -> LarkClient {
    LarkClient::builder("app_id", "app_secret")
        .base_url(format!("http://{addr}"))
        .disable_token_cache()
        .build()
        .unwrap()
}

#[cfg(feature = "channel")]
#[allow(dead_code, deprecated)]
async fn deprecated_channel_messaging_methods_compile(
    channel: &Channel<'_>,
    option: &RequestOption,
) {
    let _ = channel
        .edit_text(&"om_message".parse().unwrap(), "hello", option)
        .await;
    let _ = channel
        .edit_card(
            &"om_message".parse().unwrap(),
            &CardDocument::new(Card::new().config(Config::new().update_multi(true)))
                .expect("shared card"),
            option,
        )
        .await;
    let _ = channel.upload_image("message", Vec::new(), option).await;
    let _ = channel
        .upload_file("stream", "file.bin", None, Vec::new(), option)
        .await;
    let _ = channel
        .download_message_resource(
            &"om_message".parse().unwrap(),
            MessageResourceKey::File(&"file_key".parse().unwrap()),
            option,
        )
        .await;
    let _ = channel
        .download_file(
            &"om_message".parse().unwrap(),
            &"file_key".parse().unwrap(),
            option,
        )
        .await;
    let mut stream = StreamUpdate::new("om_message".parse().unwrap(), Duration::ZERO);
    let _ = channel.flush_stream_text(&mut stream, option).await;
}

#[cfg(feature = "channel")]
async fn counting_json_server(
    body: &'static str,
) -> (
    std::net::SocketAddr,
    Arc<AtomicUsize>,
    tokio::task::JoinHandle<()>,
) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let calls = Arc::new(AtomicUsize::new(0));
    let handle = tokio::spawn({
        let calls = Arc::clone(&calls);
        async move {
            loop {
                let Ok((mut stream, _)) = listener.accept().await else {
                    break;
                };
                let calls = Arc::clone(&calls);
                tokio::spawn(async move {
                    use tokio::io::{AsyncReadExt, AsyncWriteExt};

                    let mut buf = [0; 1024];
                    if stream.read(&mut buf).await.is_err() {
                        return;
                    }
                    calls.fetch_add(1, Ordering::SeqCst);
                    let response = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    let _ = stream.write_all(response.as_bytes()).await;
                    let _ = stream.shutdown().await;
                });
            }
        }
    });

    (addr, calls, handle)
}

async fn mock_json_server_with_requests(
    responses: Vec<&'static str>,
) -> (
    std::net::SocketAddr,
    tokio::task::JoinHandle<()>,
    Arc<Mutex<Vec<String>>>,
) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let responses = Arc::new(responses);
    let counter = Arc::new(AtomicUsize::new(0));
    let requests = Arc::new(Mutex::new(Vec::new()));

    let handle = tokio::spawn({
        let requests = requests.clone();
        async move {
            loop {
                let Ok((mut stream, _)) = listener.accept().await else {
                    break;
                };
                let responses = responses.clone();
                let counter = counter.clone();
                let requests = requests.clone();
                tokio::spawn(async move {
                    use tokio::io::{AsyncReadExt, AsyncWriteExt};

                    let mut buf = vec![0u8; 131_072];
                    let Ok(n) = stream.read(&mut buf).await else {
                        return;
                    };
                    requests
                        .lock()
                        .unwrap()
                        .push(String::from_utf8_lossy(&buf[..n]).to_string());
                    let idx = counter.fetch_add(1, Ordering::SeqCst);
                    let body = responses[idx.min(responses.len() - 1)];
                    let response = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    let _ = stream.write_all(response.as_bytes()).await;
                    let _ = stream.shutdown().await;
                });
            }
        }
    });

    (addr, handle, requests)
}

#[cfg(feature = "channel")]
fn message_event(message_id: &str, message_type: &str, content: &str) -> P2MessageReceiveV1 {
    P2MessageReceiveV1 {
        sender: MessageSender {
            sender_id: Some(UserIdentity {
                open_id: ReceivedId::from("ou_user".parse::<OpenId>().unwrap()),
                user_id: ReceivedId::from("user_1".parse::<UserId>().unwrap()),
                ..Default::default()
            }),
            sender_type: "user".into(),
            tenant_key: "tenant".into(),
            ..Default::default()
        },
        message: Message {
            message_id: ReceivedId::from(message_id.parse::<MessageId>().unwrap()),
            chat_id: ReceivedId::from("oc_group".parse::<ChatId>().unwrap()),
            chat_type: "group".into(),
            message_type: message_type.into(),
            content: content.into(),
            create_time: now_ms().to_string(),
            ..Default::default()
        },
    }
}

#[cfg(feature = "channel")]
fn dm_message_event(message_id: &str) -> P2MessageReceiveV1 {
    let mut event = message_event(message_id, MessageType::TEXT, r#"{"text":"hello"}"#);
    event.message.chat_type = "p2p".into();
    event
}

#[cfg(feature = "channel")]
fn mentioned_group_event(message_id: &str) -> P2MessageReceiveV1 {
    let mut event = message_event(message_id, MessageType::TEXT, r#"{"text":"hello"}"#);
    event.message.mentions.push(Mention {
        key: "@_user_1".into(),
        id: Some(UserIdentity {
            open_id: ReceivedId::from("ou_bot".parse::<OpenId>().unwrap()),
            user_id: ReceivedId::from("bot_user".parse::<UserId>().unwrap()),
            ..Default::default()
        }),
        mentioned_type: "user".into(),
        name: "bot".into(),
        tenant_key: "tenant".into(),
        ..Default::default()
    });
    event
}

#[cfg(feature = "channel")]
#[test]
fn normalizes_text_message_content() {
    let event = message_event("om_1", MessageType::TEXT, r#"{"text":"hello"}"#);
    let message = NormalizedMessage::from_event(event).unwrap();
    assert_eq!(
        message.decode_content(&Default::default()).unwrap().text(),
        "hello"
    );
}

#[cfg(feature = "channel")]
#[test]
fn normalizes_go_channel_content_cases() {
    let cases = [
        (
            MessageType::TEXT,
            r#"{"text":"hello"}"#,
            "hello",
            Vec::<Attachment>::new(),
        ),
        (
            MessageType::IMAGE,
            r#"{"image_key":"img_123"}"#,
            "",
            vec![Attachment::Image("img_123".parse().unwrap())],
        ),
        (
            MessageType::FILE,
            r#"{"file_key":"file_123", "file_name":"test.txt"}"#,
            "",
            vec![Attachment::File {
                file_key: "file_123".parse().unwrap(),
                file_name: Some("test.txt".into()),
            }],
        ),
        (
            "folder",
            r#"{"file_key":"folder_123", "file_name":"my_folder"}"#,
            "my_folder",
            Vec::new(),
        ),
        (
            MessageType::AUDIO,
            r#"{"file_key":"audio_123", "duration": 120000}"#,
            "",
            vec![Attachment::Audio {
                file_key: "audio_123".parse().unwrap(),
                duration_ms: Some(120000),
            }],
        ),
        (
            MessageType::MEDIA,
            r#"{"file_key":"video_123", "file_name":"vid.mp4", "duration": 65000, "image_key":"cover_1"}"#,
            "",
            vec![Attachment::Video {
                file_key: "video_123".parse().unwrap(),
                file_name: Some("vid.mp4".into()),
                duration_ms: Some(65000),
                cover_image_key: Some("cover_1".parse().unwrap()),
            }],
        ),
        (
            MessageType::STICKER,
            r#"{"file_key":"sticker_123"}"#,
            "",
            vec![Attachment::Sticker("sticker_123".parse().unwrap())],
        ),
        (
            "hongbao",
            r#"{"text":"Happy New Year"}"#,
            "Happy New Year",
            Vec::new(),
        ),
        (
            "location",
            r#"{"name":"Beijing", "latitude":"39.9042", "longitude":"116.4074"}"#,
            "Beijing",
            Vec::new(),
        ),
        (
            MessageType::SHARE_CHAT,
            r#"{"chat_id":"chat_123"}"#,
            "",
            Vec::new(),
        ),
        (
            MessageType::SHARE_USER,
            r#"{"user_id":"user_123"}"#,
            "",
            Vec::new(),
        ),
        (
            "system",
            r#"{"template":"Hello {name}, welcome to {place}", "name":"Alice", "place":"Wonderland"}"#,
            "Hello Alice, welcome to Wonderland",
            Vec::new(),
        ),
        (
            "vote",
            r#"{"topic":"What's for lunch?", "options":["Pizza", "Burger"]}"#,
            "What's for lunch?\nPizza\nBurger",
            Vec::new(),
        ),
        (
            "video_chat",
            r#"{"topic":"Daily Sync", "start_time":"1609459200000"}"#,
            "Daily Sync",
            Vec::new(),
        ),
        (
            "calendar",
            r#"{"summary":"Meeting", "start_time":"1609459200000", "end_time":"1609462800000"}"#,
            "Meeting",
            Vec::new(),
        ),
        (
            "todo",
            r#"{"summary":{"title":"Buy milk", "content":[[{"tag":"text","text":"From the store"}]]}, "due_time":"1609459200000"}"#,
            "Buy milk\nFrom the store",
            Vec::new(),
        ),
        (
            MessageType::INTERACTIVE,
            r#"{"config":{"wide_screen_mode":true}}"#,
            "",
            Vec::new(),
        ),
    ];

    for (message_type, content, expected_text, expected_resources) in cases {
        let message =
            NormalizedMessage::from_event(message_event("om_norm", message_type, content)).unwrap();
        let decoded = message.decode_content(&Default::default()).unwrap();
        assert_eq!(decoded.text(), expected_text, "{message_type}");
        assert_eq!(
            decoded.attachments().cloned().collect::<Vec<_>>(),
            expected_resources,
            "{message_type}"
        );
        assert_eq!(message.content.as_str(), Some(content));
    }
}

#[cfg(feature = "channel")]
#[test]
fn normalizes_post_content_v2_and_rich_text_fallback() {
    let post = NormalizedMessage::from_event(message_event(
        "om_post",
        MessageType::POST,
        r#"{"zh_cn": {"title":"Post Title", "content":[[{"tag":"text","text":"Hello "}, {"tag":"a", "text":"Link", "href":"https://example.com"}], [{"tag":"at", "user_id":"all"}], [{"tag":"img", "image_key":"img_abc"}]]}}"#,
    )).unwrap();
    let post = post.decode_content(&Default::default()).unwrap();
    assert_eq!(post.text(), "Post Title\nHello Link\n@all");
    assert_eq!(
        post.attachments().cloned().collect::<Vec<_>>(),
        vec![Attachment::Image("img_abc".parse().unwrap())]
    );

    let content_v2 = NormalizedMessage::from_event(message_event(
        "om_v2",
        MessageType::POST,
        r#"{"zh_cn":{"content_v2":[[{"tag":"md","text":"<at user_id=\"ou_123\">小明</at> hello ![image](img_key_123)"}]]}}"#,
    )).unwrap();
    let content_v2 = content_v2.decode_content(&Default::default()).unwrap();
    assert_eq!(content_v2.text(), "@小明 hello ");
    assert_eq!(
        content_v2.attachments().cloned().collect::<Vec<_>>(),
        vec![Attachment::Image("img_key_123".parse().unwrap())]
    );

    let protected = NormalizedMessage::from_event(message_event(
        "om_code",
        MessageType::POST,
        "{\"zh_cn\":{\"content_v2\":[[{\"tag\":\"md\",\"text\":\"Before\\n```go\\n<at user_id=\\\"ou_1\\\">name</at>\\n![image](k)\\n```\\nAfter\"}]]}}",
    )).unwrap();
    let protected = protected.decode_content(&Default::default()).unwrap();
    assert_eq!(
        protected.text(),
        "Before\n```go\n<at user_id=\"ou_1\">name</at>\n![image](k)\n```\nAfter"
    );
    assert!(protected.attachments().next().is_none());
}

#[cfg(feature = "channel")]
#[test]
fn normalizes_root_post_content_with_one_image_resource() {
    let event: P2MessageReceiveV1 = serde_json::from_value(serde_json::json!({
        "sender": {},
        "message": {
            "message_id": "om_post",
            "message_type": "post",
            "content": serde_json::to_string(&serde_json::json!({
                "title": "",
                "content": [[
                    {"tag": "text", "text": "Inspect this image"},
                    {"tag": "img", "image_key": "img_v2_test"}
                ]],
                "content_v2": [[
                    {"tag": "text", "text": "Inspect this image"},
                    {"tag": "img", "image_key": "img_v2_test"}
                ]]
            })).unwrap()
        }
    }))
    .unwrap();
    let message = NormalizedMessage::from_event(event).unwrap();

    let message = message.decode_content(&Default::default()).unwrap();
    assert_eq!(message.text(), "Inspect this image");
    assert_eq!(
        message.attachments().cloned().collect::<Vec<_>>(),
        vec![Attachment::Image("img_v2_test".parse().unwrap())]
    );
}

#[cfg(feature = "channel")]
#[test]
fn rejects_duplicate_messages() {
    let state = ChannelState::new(
        ChannelPolicy::default().require_mention(false),
        BotIdentityCacheConfig::default(),
    );
    let first = state.accept_message(message_event("om_dup", MessageType::TEXT, "{}"));
    let second = state.accept_message(message_event("om_dup", MessageType::TEXT, "{}"));
    assert!(matches!(first, ChannelDecision::Accepted(_)));
    assert!(matches!(
        second,
        ChannelDecision::Rejected(RejectEvent {
            reason: RejectReason::Duplicate,
            ..
        })
    ));
}

#[cfg(feature = "channel")]
#[test]
fn rejects_cached_bot_sender() {
    let state = ChannelState::new(
        ChannelPolicy::default().require_mention(false),
        BotIdentityCacheConfig::default(),
    );
    state.remember_bot_identity(BotIdentity {
        open_id: Some("ou_user".parse().unwrap()),
        ..Default::default()
    });
    let result = state.accept_message(message_event("om_bot", MessageType::TEXT, "{}"));
    assert!(matches!(
        result,
        ChannelDecision::Rejected(RejectEvent {
            reason: RejectReason::BotSender,
            ..
        })
    ));
}

#[cfg(feature = "channel")]
#[test]
fn group_policy_requires_bot_mention_by_default() {
    let state = ChannelState::new(ChannelPolicy::default(), BotIdentityCacheConfig::default());
    state.remember_bot_identity(BotIdentity {
        open_id: Some("ou_bot".parse().unwrap()),
        ..Default::default()
    });
    let result = state.accept_message(message_event("om_no_mention", MessageType::TEXT, "{}"));
    assert!(matches!(
        result,
        ChannelDecision::Rejected(RejectEvent {
            reason: RejectReason::NoMention,
            ..
        })
    ));
    let result = state.accept_message(mentioned_group_event("om_mention"));
    assert!(matches!(result, ChannelDecision::Accepted(_)));
}

#[cfg(feature = "channel")]
#[test]
fn displayed_text_does_not_grant_group_admission() {
    for body in [
        r#"{"text":"@all"}"#,
        r#"{"text":"@_all"}"#,
        r#"{"text":"~~~\n@all\n~~~"}"#,
    ] {
        let event = message_event("om_text", MessageType::TEXT, body);
        let state = ChannelState::new(
            ChannelPolicy::default().respond_to_mention_all(true),
            BotIdentityCacheConfig::default(),
        );
        assert!(matches!(
            state.accept_message(event),
            ChannelDecision::Rejected(_)
        ));
    }
}

#[cfg(feature = "channel")]
#[test]
fn mention_all_is_rejected_unless_enabled() {
    let mut event = message_event("om_all", MessageType::TEXT, "{}");
    event.message.mentions.push(Mention {
        key: "@all".into(),
        mentioned_type: "all".into(),
        ..Default::default()
    });
    let state = ChannelState::new(ChannelPolicy::default(), BotIdentityCacheConfig::default());
    assert!(matches!(
        state.accept_message(event.clone()),
        ChannelDecision::Rejected(RejectEvent {
            reason: RejectReason::MentionAll,
            ..
        })
    ));

    let state = ChannelState::new(
        ChannelPolicy::default().respond_to_mention_all(true),
        BotIdentityCacheConfig::default(),
    );
    assert!(matches!(
        state.accept_message(event),
        ChannelDecision::Accepted(_)
    ));
}

#[cfg(feature = "channel")]
#[test]
fn group_and_dm_policy_rejections_are_typed() {
    let state = ChannelState::new(
        ChannelPolicy::default()
            .require_mention(false)
            .allow_group("oc_allowed".parse().unwrap()),
        BotIdentityCacheConfig::default(),
    );
    assert!(matches!(
        state.accept_message(message_event("om_group", MessageType::TEXT, "{}")),
        ChannelDecision::Rejected(RejectEvent {
            reason: RejectReason::GroupNotAllowed,
            ..
        })
    ));

    let state = ChannelState::new(
        ChannelPolicy::default().dm_mode(DmMode::Disabled),
        BotIdentityCacheConfig::default(),
    );
    assert!(matches!(
        state.accept_message(dm_message_event("om_dm")),
        ChannelDecision::Rejected(RejectEvent {
            reason: RejectReason::DmDisabled,
            ..
        })
    ));

    let state = ChannelState::new(
        ChannelPolicy::default().dm_mode(DmMode::Allowlist),
        BotIdentityCacheConfig::default(),
    );
    assert!(matches!(
        state.accept_message(dm_message_event("om_dm_allow")),
        ChannelDecision::Rejected(RejectEvent {
            reason: RejectReason::SenderNotAllowed,
            ..
        })
    ));
}

#[cfg(feature = "channel")]
#[test]
fn runtime_policy_update_changes_acceptance() {
    let state = ChannelState::new(ChannelPolicy::default(), BotIdentityCacheConfig::default());
    assert!(matches!(
        state.accept_message(message_event("om_before", MessageType::TEXT, "{}")),
        ChannelDecision::Rejected(RejectEvent {
            reason: RejectReason::NoMention,
            ..
        })
    ));
    state.update_policy(ChannelPolicy::default().require_mention(false));
    assert!(matches!(
        state.accept_message(message_event("om_after", MessageType::TEXT, "{}")),
        ChannelDecision::Accepted(_)
    ));
    assert!(!state.policy().require_mention);
}

#[cfg(feature = "channel")]
#[test]
fn bot_identity_cache_normalizes_and_tracks_freshness() {
    let config = BotIdentityCacheConfig {
        ttl: Duration::from_millis(1),
        min_refresh_interval: Duration::from_millis(1),
    }
    .normalized();
    assert_eq!(config.min_refresh_interval, Duration::from_secs(30));

    let mut cache = BotIdentityCache::new(BotIdentityCacheConfig {
        ttl: Duration::from_secs(60),
        min_refresh_interval: Duration::from_secs(30),
    });
    let identity = BotIdentity {
        open_id: Some("ou_bot".parse().unwrap()),
        ..Default::default()
    };
    cache.remember(identity.clone());
    assert_eq!(cache.fresh(), Some(identity.clone()));
    cache.last_failure_at = Some(Instant::now());
    assert_eq!(cache.throttled_stale(), Some(identity));
}

#[test]
fn split_markdown_keeps_char_boundaries() {
    let chunks = split_markdown("一二三四五", 2);
    assert_eq!(chunks, vec!["一二", "三四", "五"]);
}

#[test]
fn stream_throttle_blocks_immediate_flush() {
    let mut stream = StreamUpdate::new("om_1".parse().unwrap(), Duration::from_secs(60));
    stream.push("hello");
    assert!(stream.should_flush());
    let _ = stream.pending_content();
    assert!(stream.should_flush());
    stream.mark_flushed();
    assert!(!stream.should_flush());
    stream.force_due();
    assert!(stream.should_flush());
}

#[cfg(feature = "channel")]
#[allow(deprecated)]
#[tokio::test]
async fn deprecated_channel_methods_delegate_across_wire_families() {
    let (addr, _handle, requests) = mock_json_server_with_requests(vec![
        r#"{"code":0,"msg":"ok","data":{"message_id":"om_send","chat_id":"oc_chat"}}"#,
        r#"{"code":0,"msg":"ok","data":{"message_id":"om_reply","chat_id":"oc_chat"}}"#,
        r#"{"code":0,"msg":"ok","data":{"message_id":"om_edit"}}"#,
        r#"{"code":0,"msg":"ok","data":{"file_key":"file_key"}}"#,
        "resource-bytes",
    ])
    .await;
    let client = client_for(addr);
    let channel = Channel::builder(&client, EventDispatcher::new("", "")).build();
    let option = tenant_option();

    let messaging = client.channel_messaging();
    for destination in [
        Destination::Create(Recipient::Chat("oc_chat".parse().unwrap())),
        Destination::reply_normally(&"om_parent".parse().unwrap()),
    ] {
        let message = SendMessage::new(destination, OutboundContent::text("hello"));
        messaging.send(&message, &option).await.unwrap();
    }
    channel
        .edit_text(&"om_edit".parse().unwrap(), "updated", &option)
        .await
        .unwrap();
    channel
        .upload_file("stream", "file.bin", None, b"resource".to_vec(), &option)
        .await
        .unwrap();
    let resource = channel
        .download_file(
            &"om_message".parse().unwrap(),
            &"file_key".parse().unwrap(),
            &option,
        )
        .await
        .unwrap();
    assert_eq!(resource.data, b"resource-bytes");

    let requests = requests.lock().unwrap();
    assert!(requests[0].contains("POST /open-apis/im/v1/messages?receive_id_type=chat_id"));
    assert!(requests[1].contains("POST /open-apis/im/v1/messages/om_parent/reply"));
    assert!(requests[2].contains("PUT /open-apis/im/v1/messages/om_edit"));
    assert!(requests[3].contains("POST /open-apis/im/v1/files"));
    assert!(
        requests[4]
            .contains("GET /open-apis/im/v1/messages/om_message/resources/file_key?type=file")
    );
}

#[tokio::test]
async fn channel_send_text_uses_explicit_recipient_and_mentions() {
    let (addr, _handle, requests) = mock_json_server_with_requests(vec![
        r#"{"code":0,"msg":"ok","data":{"message_id":"om_sent","chat_id":"oc_group"}}"#,
    ])
    .await;
    let client = client_for(addr);
    let messaging = client.channel_messaging();

    let user = MentionTarget::Person(PersonId::UserId("user_1".parse().unwrap()));
    let content = OutboundContent::text_with_mentions("hello", [(&user, "Alice")]).unwrap();
    let message = SendMessage::new(
        Destination::Create(Recipient::OpenId("ou_user".parse().unwrap())),
        content,
    );
    let result = messaging.send(&message, &tenant_option()).await.unwrap();
    assert_eq!(result.message_id().as_str(), "om_sent");
    let request_dump = requests.lock().unwrap().join("\n---\n");
    assert!(request_dump.contains("POST /open-apis/im/v1/messages?receive_id_type=open_id"));
    assert!(request_dump.contains(r#""receive_id":"ou_user""#));
    assert!(request_dump.contains(r#""msg_type":"text""#));
    assert!(request_dump.contains("user_1"));
    assert!(request_dump.contains("Alice"));
    assert!(request_dump.contains("hello"));
}

#[tokio::test]
async fn channel_sends_each_explicit_content_once_with_its_original_key() {
    let (addr, _handle, requests) = mock_json_server_with_requests(vec![
        r#"{"code":0,"data":{"message_id":"om_sent","chat_id":"oc_group"}}"#,
    ])
    .await;
    let client = client_for(addr);
    let messaging = client.channel_messaging();
    let destination = Destination::Create(Recipient::UserId("user_123".parse().unwrap()));
    for (index, (content, kind)) in [
        (OutboundContent::text("text"), "text"),
        (OutboundContent::markdown("**rich**"), "post"),
        (
            OutboundContent::attachment(&Attachment::Image("img_1".parse().unwrap())),
            "image",
        ),
        (
            OutboundContent::attachment(&Attachment::File {
                file_key: "f1".parse().unwrap(),
                file_name: None,
            }),
            "file",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let key = format!("write-{index}");
        let request = SendMessage::new(destination.clone(), content).uuid(&key);
        let receipt = messaging.send(&request, &tenant_option()).await.unwrap();
        assert_eq!(receipt.message_id().as_str(), "om_sent");
        let sent = requests.lock().unwrap();
        assert_eq!(sent.len(), index + 1);
        assert!(sent[index].contains("?receive_id_type=user_id"));
        assert!(sent[index].contains(r#""receive_id":"user_123""#));
        assert!(sent[index].contains(&format!(r#""msg_type":"{kind}""#)));
        assert!(sent[index].contains(&format!(r#""uuid":"{key}""#)));
    }
}

#[tokio::test]
async fn invalid_channel_content_and_keys_make_no_requests() {
    let (addr, _handle, requests) = mock_json_server_with_requests(vec![r#"{"code":0}"#]).await;
    let client = client_for(addr);
    let messaging = client.channel_messaging();
    let parent = "om_parent".parse().unwrap();
    let destination = Destination::reply_in_thread(&parent);
    for request in [
        SendMessage::new(destination.clone(), OutboundContent::text("")),
        SendMessage::new(destination.clone(), OutboundContent::markdown("")),
        SendMessage::new(destination.clone(), OutboundContent::text("x")).uuid(" "),
        SendMessage::new(destination.clone(), OutboundContent::text("x")).uuid("x".repeat(51)),
        SendMessage::new(destination, OutboundContent::text("x".repeat(150 * 1024))),
    ] {
        let error = messaging
            .send(&request, &tenant_option())
            .await
            .unwrap_err();
        assert_eq!(
            error.submission_state(),
            crate::SubmissionState::NotSubmitted
        );
    }
    assert!(requests.lock().unwrap().is_empty());
}

#[tokio::test]
async fn channel_edit_text_uses_message_update_contract() {
    let (addr, _handle, requests) = mock_json_server_with_requests(vec![
        r#"{"code":0,"msg":"ok","data":{"message_id":"om_text"}}"#,
    ])
    .await;
    let client = client_for(addr);
    let messaging = client.channel_messaging();

    let response = messaging
        .edit_text(
            &"om_text".parse().unwrap(),
            "updated text",
            &tenant_option(),
        )
        .await
        .unwrap();

    assert!(response.success());
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    assert!(requests[0].contains("PUT /open-apis/im/v1/messages/om_text"));
    assert!(requests[0].contains(r#""msg_type":"text""#));
    assert!(requests[0].contains(r#"\"text\":\"updated text\""#));
    assert!(!requests[0].contains("PATCH /open-apis/im/v1/messages/om_text"));
}

#[tokio::test]
async fn channel_edit_card_uses_message_patch_contract() {
    let (addr, _handle, requests) =
        mock_json_server_with_requests(vec![r#"{"code":0,"msg":"ok","data":{}}"#]).await;
    let client = client_for(addr);
    let messaging = client.channel_messaging();

    let response = messaging
        .edit_card(
            &"om_card".parse().unwrap(),
            &CardDocument::new(
                Card::new()
                    .config(Config::new().update_multi(true))
                    .header(Header::new("Updated")),
            )
            .expect("test Card JSON 1.0 document must be valid"),
            &tenant_option(),
        )
        .await
        .unwrap();

    assert!(response.success());
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    assert!(requests[0].contains("PATCH /open-apis/im/v1/messages/om_card"));
    assert!(requests[0].contains("Updated"));
    assert!(!requests[0].contains(r#"\"msg_type\""#));
}

#[tokio::test]
async fn channel_strict_reply_never_falls_back_to_top_level_send() {
    let (addr, _handle, requests) =
        mock_json_server_with_requests(vec![r#"{"code":230020,"msg":"reply target unavailable"}"#])
            .await;
    let client = client_for(addr);
    let messaging = client.channel_messaging();

    let request = SendMessage::new(
        Destination::reply(&"om_missing".parse().unwrap()),
        OutboundContent::text("must remain a reply"),
    );
    let err = messaging
        .send(&request, &tenant_option())
        .await
        .unwrap_err();
    assert_eq!(err.api_code(), Some(230020));
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    assert!(requests[0].contains("POST /open-apis/im/v1/messages/om_missing/reply"));
    assert!(!requests[0].contains("POST /open-apis/im/v1/messages?"));
}

#[tokio::test]
async fn channel_send_does_not_retry_based_on_server_text() {
    for (response, code) in [
        (r#"{"code":998877,"msg":"format error"}"#, 998877),
        (r#"{"code":230001,"msg":"format error"}"#, 230001),
        (
            r#"{"code":230020,"msg":"reply target unavailable"}"#,
            230020,
        ),
    ] {
        let (addr, _handle, requests) = mock_json_server_with_requests(vec![response]).await;
        let client = client_for(addr);
        let destination = if code == 998877 {
            Destination::Create(Recipient::Chat("oc_group".parse().unwrap()))
        } else {
            Destination::reply_in_thread(&"om_missing".parse().unwrap())
        };
        let message = SendMessage::new(destination, OutboundContent::markdown("do not send twice"))
            .uuid("post-1");
        let error = client
            .channel_messaging()
            .send(&message, &tenant_option())
            .await
            .unwrap_err();
        assert_eq!(error.api_code(), Some(code));
        let sent = requests.lock().unwrap();
        assert_eq!(sent.len(), 1);
        if code == 998877 {
            assert!(sent[0].starts_with("POST /open-apis/im/v1/messages?"));
        } else {
            assert!(sent[0].contains("POST /open-apis/im/v1/messages/om_missing/reply"));
            assert!(sent[0].contains(r#""reply_in_thread":true"#));
        }
        assert!(sent[0].contains(r#""msg_type":"post""#));
        assert!(sent[0].contains(r#""uuid":"post-1""#));
    }
}

#[cfg(feature = "channel")]
#[tokio::test]
async fn typed_handlers_and_observer_receive_events() {
    let (addr, _calls, handle) = counting_json_server(
        r#"{"code":0,"msg":"success","bot":{"open_id":"ou_other","app_name":"Bot"}}"#,
    )
    .await;
    let client = client_for(addr);
    let message_called = Arc::new(Mutex::new(false));
    let observed_called = Arc::new(Mutex::new(false));

    let message_flag = message_called.clone();
    let observed_flag = observed_called.clone();
    let handlers = Arc::new(ChannelHandlers {
        messages: vec![Arc::new(move |_| {
            let message_flag = message_flag.clone();
            Box::pin(async move {
                *message_flag.lock().unwrap() = true;
                Ok(())
            })
        })],
        observers: vec![Arc::new(move |_| {
            let observed_flag = observed_flag.clone();
            Box::pin(async move {
                *observed_flag.lock().unwrap() = true;
                Ok(())
            })
        })],
        ..Default::default()
    });
    let state = Arc::new(ChannelState::new(
        ChannelPolicy::default().require_mention(false),
        BotIdentityCacheConfig::default(),
    ));
    emit_message_event(
        client,
        state,
        handlers,
        message_event("om_handlers", MessageType::TEXT, "{}"),
    )
    .await
    .unwrap();
    handle.abort();
    assert!(*message_called.lock().unwrap());
    assert!(*observed_called.lock().unwrap());
}

#[cfg(feature = "channel")]
#[tokio::test]
async fn message_dispatch_fetches_bot_identity_before_policy() {
    let (addr, calls, handle) = counting_json_server(
        r#"{"code":0,"msg":"success","bot":{"open_id":"ou_bot","app_name":"Bot"}}"#,
    )
    .await;
    let client = client_for(addr);
    let message_called = Arc::new(Mutex::new(false));
    let message_flag = message_called.clone();
    let handlers = Arc::new(ChannelHandlers {
        messages: vec![Arc::new(move |message| {
            let message_flag = message_flag.clone();
            Box::pin(async move {
                assert!(message.mentioned_bot);
                *message_flag.lock().unwrap() = true;
                Ok(())
            })
        })],
        ..Default::default()
    });
    let state = Arc::new(ChannelState::new(
        ChannelPolicy::default(),
        BotIdentityCacheConfig::default(),
    ));

    emit_message_event(
        client,
        state,
        handlers,
        mentioned_group_event("om_prefetch"),
    )
    .await
    .unwrap();
    handle.abort();

    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert!(*message_called.lock().unwrap());
}

#[cfg(feature = "channel")]
#[tokio::test]
async fn bot_identity_requires_the_success_payload() {
    let (addr, _handle, requests) = mock_json_server_with_requests(vec![
        r#"{"code":0,"msg":"private-message"}"#,
        r#"{"code":"invalid","bot":{"open_id":"private-id"}}"#,
    ])
    .await;
    let client = client_for(addr);
    for invalid in [false, true] {
        let error = super::identity::fetch_bot_identity(&client, &RequestOption::default())
            .await
            .unwrap_err();
        assert_eq!(error.status(), Some(200));
        assert_eq!(error.json_error().is_some(), invalid);
        if !invalid {
            assert!(matches!(
                error,
                crate::LarkError::MissingResponseField { field: "bot", .. }
            ));
        }
        assert!(!format!("{error:?} {error}").contains("private-"));
    }
    assert_eq!(requests.lock().unwrap().len(), 2);
}

#[cfg(feature = "channel")]
#[tokio::test]
async fn bot_identity_refresh_is_single_flight() {
    let (addr, calls, handle) = counting_json_server(
        r#"{"code":0,"msg":"success","bot":{"open_id":"ou_bot","app_name":"Bot"}}"#,
    )
    .await;
    let client = client_for(addr);
    let state = Arc::new(ChannelState::new(
        ChannelPolicy::default(),
        BotIdentityCacheConfig::default(),
    ));

    let mut handles = Vec::new();
    for _ in 0..8 {
        let client = client.clone();
        let state = state.clone();
        handles.push(tokio::spawn(async move {
            state
                .get_bot_identity(&client, &RequestOption::default())
                .await
                .unwrap()
        }));
    }

    for handle in handles {
        let identity = handle.await.unwrap();
        assert_eq!(
            identity.open_id.as_ref().map(OpenId::as_str),
            Some("ou_bot")
        );
    }
    handle.abort();

    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[cfg(feature = "channel")]
#[tokio::test]
async fn channel_callback_and_observer_receive_the_complete_action_once() {
    let deliveries = Arc::new(Mutex::new(Vec::new()));
    let callback = Arc::clone(&deliveries);
    let observer = Arc::clone(&deliveries);
    let handlers = Arc::new(ChannelHandlers {
        card_actions: vec![Arc::new(move |request| {
            callback.lock().unwrap().push(request);
            Box::pin(async { Ok(()) })
        })],
        observers: vec![Arc::new(move |event| {
            let ChannelEvent::CardAction(request) = event else {
                panic!("expected card action")
            };
            observer.lock().unwrap().push(*request);
            Box::pin(async { Ok(()) })
        })],
        ..Default::default()
    });
    let dispatcher = register_channel_handlers(
        EventDispatcher::new("verify", ""),
        LarkClient::builder("app_id", "app_secret")
            .disable_token_cache()
            .build()
            .unwrap(),
        Arc::new(ChannelState::new(
            ChannelPolicy::default(),
            BotIdentityCacheConfig::default(),
        )),
        handlers,
    );
    let event: serde_json::Value = serde_json::from_str(include_str!(
        "../../tests/fixtures/card_protocol/card_callbacks/action_form.json"
    ))
    .unwrap();
    let body = serde_json::json!({
        "schema":"2.0",
        "header":{"event_type":"card.action.trigger","tenant_key":"app_tenant","event_id":"ev","token":"verify"},
        "event":event
    });
    let reply = dispatcher
        .handle(EventReq {
            headers: Default::default(),
            body: serde_json::to_vec(&body).unwrap(),
            request_uri: "/hook".into(),
        })
        .await;
    assert_eq!(reply.status_code, 200);
    assert_eq!(reply.body, b"{}");
    let seen = deliveries.lock().unwrap();
    assert_eq!(seen.len(), 2);
    assert_eq!(seen[0], seen[1]);
    assert_eq!(seen[0].event_id.as_deref(), Some("ev"));
    assert_eq!(seen[0].app_tenant_key.as_deref(), Some("app_tenant"));
    assert_eq!(serde_json::to_value(&seen[0]).unwrap(), event);
    assert!(std::ptr::eq(
        seen[0].action.as_ref().unwrap().raw(),
        seen[1].action.as_ref().unwrap().raw(),
    ));
}

#[cfg(feature = "channel")]
#[tokio::test]
async fn channel_registration_preserves_existing_card_action_handler() {
    let existing_called = Arc::new(Mutex::new(false));
    let channel_called = Arc::new(Mutex::new(false));

    let existing_flag = existing_called.clone();
    let dispatcher = EventDispatcher::new("", "")
        .skip_sign_verify()
        .on_card_action_trigger(move |_| {
            let existing_flag = existing_flag.clone();
            async move {
                *existing_flag.lock().unwrap() = true;
                Ok(CardActionTriggerResponse::default())
            }
        });

    let channel_flag = channel_called.clone();
    let handlers = Arc::new(ChannelHandlers {
        card_actions: vec![Arc::new(move |_| {
            let channel_flag = channel_flag.clone();
            Box::pin(async move {
                *channel_flag.lock().unwrap() = true;
                Ok(())
            })
        })],
        ..Default::default()
    });

    let dispatcher = register_channel_handlers(
        dispatcher,
        LarkClient::builder("app_id", "app_secret")
            .disable_token_cache()
            .build()
            .unwrap(),
        Arc::new(ChannelState::new(
            ChannelPolicy::default(),
            BotIdentityCacheConfig::default(),
        )),
        handlers,
    );
    let body = serde_json::json!({
        "schema": "2.0",
        "header": {
            "event_id": "ev_trigger",
            "event_type": "card.action.trigger",
            "app_id": "cli_test",
            "tenant_key": "t1",
            "create_time": "0"
        },
        "event": {
            "action": { "tag": "button", "value": {} },
            "token": "tok",
            "host": "lark",
            "delivery_type": "push"
        }
    });
    let resp = dispatcher
        .handle(EventReq {
            headers: Default::default(),
            body: serde_json::to_vec(&body).unwrap(),
            request_uri: String::new(),
        })
        .await;

    assert_eq!(resp.status_code, 200);
    assert!(*existing_called.lock().unwrap());
    assert!(!*channel_called.lock().unwrap());
}

#[cfg(feature = "channel")]
fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system time")
        .as_millis()
}

#[cfg(feature = "channel")]
#[tokio::test]
async fn failed_message_handler_allows_redelivery_and_success_suppresses_duplicates() {
    let invocations = Arc::new(AtomicUsize::new(0));
    let calls = invocations.clone();
    let state = Arc::new(ChannelState::new(
        ChannelPolicy::default(),
        BotIdentityCacheConfig::default(),
    ));
    state.remember_bot_identity(BotIdentity {
        open_id: Some("ou_bot".parse().unwrap()),
        ..Default::default()
    });
    let dispatcher = register_channel_handlers(
        EventDispatcher::new("", ""),
        LarkClient::builder("app", "secret").build().unwrap(),
        state,
        Arc::new(ChannelHandlers {
            messages: vec![Arc::new(move |_| {
                let n = calls.fetch_add(1, Ordering::SeqCst);
                Box::pin(async move {
                    if n == 0 {
                        Err(crate::LarkError::Event(crate::EventError::Handler))
                    } else {
                        Ok(())
                    }
                })
            })],
            ..Default::default()
        }),
    );
    let event = dm_message_event("om_test");
    let msg = serde_json::json!({"schema":"2.0","header":{"event_id":"test","app_id":"app","tenant_key":"tenant","create_time":"0","event_type":"im.message.receive_v1"},"event":event});
    let mut statuses = vec![];
    for _ in 0..3 {
        let reply = dispatcher
            .dispatch_for_ws(EventReq {
                headers: Default::default(),
                body: serde_json::to_vec(&msg).unwrap(),
                request_uri: String::new(),
            })
            .await;
        statuses.push(reply.response().status_code);
    }
    assert_eq!(statuses, vec![500, 200, 200]);
    assert_eq!(invocations.load(Ordering::SeqCst), 2);
}

#[cfg(feature = "channel")]
#[tokio::test]
async fn pending_message_survives_eviction_and_is_released_on_cancellation_or_observer_error() {
    let state = Arc::new(ChannelState::new(
        ChannelPolicy::default(),
        BotIdentityCacheConfig::default(),
    ));
    state.remember_bot_identity(BotIdentity {
        open_id: Some("ou_bot".parse().unwrap()),
        ..Default::default()
    });
    let client = LarkClient::builder("app", "secret").build().unwrap();
    let started = Arc::new(tokio::sync::Notify::new());
    let signal = started.clone();
    let calls = Arc::new(AtomicUsize::new(0));
    let count = calls.clone();
    let observations = AtomicUsize::new(0);
    let handlers = Arc::new(ChannelHandlers {
        messages: vec![Arc::new(move |_| {
            let attempt = count.fetch_add(1, Ordering::SeqCst);
            let signal = signal.clone();
            Box::pin(async move {
                if attempt == 0 {
                    signal.notify_one();
                    std::future::pending::<()>().await;
                }
                Ok(())
            })
        })],
        observers: vec![Arc::new(move |event| {
            let fail = matches!(event, ChannelEvent::Message(_))
                && observations.fetch_add(1, Ordering::SeqCst) == 0;
            Box::pin(async move {
                if fail {
                    return Err(crate::LarkError::Event(crate::EventError::Handler));
                }
                Ok(())
            })
        })],
        ..Default::default()
    });
    let deliver = || {
        emit_message_event(
            client.clone(),
            state.clone(),
            handlers.clone(),
            dm_message_event("pending"),
        )
    };
    let task = tokio::spawn(deliver());
    tokio::time::timeout(Duration::from_secs(5), started.notified())
        .await
        .unwrap();
    state.update_policy(ChannelPolicy::default().dedup_capacity(1));
    for id in ["first", "second"] {
        assert!(matches!(
            state.accept_message(dm_message_event(id)),
            ChannelDecision::Accepted(_)
        ));
    }
    assert!(matches!(deliver().await, Err(crate::LarkError::Event(_))));
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    task.abort();
    assert!(task.await.unwrap_err().is_cancelled());

    assert!(matches!(
        deliver().await,
        Err(crate::LarkError::Event(crate::EventError::Handler))
    ));
    deliver().await.unwrap();
    deliver().await.unwrap();
    assert_eq!(calls.load(Ordering::SeqCst), 3);
}

#[cfg(feature = "channel")]
#[test]
fn sender_allowlists_keep_identical_strings_in_distinct_namespaces() {
    let user = PersonId::UserId("ou_user".parse().unwrap());
    let open = PersonId::OpenId("ou_user".parse().unwrap());
    let policy = ChannelPolicy::default().dm_mode(DmMode::Allowlist);
    let state = ChannelState::new(
        policy.clone().allow_dm_sender(user),
        BotIdentityCacheConfig::default(),
    );
    assert!(matches!(
        state.accept_message(dm_message_event("om_different")),
        ChannelDecision::Rejected(RejectEvent {
            reason: RejectReason::SenderNotAllowed,
            ..
        })
    ));
    state.update_policy(policy.allow_dm_sender(open));
    assert!(matches!(
        state.accept_message(dm_message_event("om_same")),
        ChannelDecision::Accepted(_)
    ));
}

#[cfg(feature = "channel")]
#[tokio::test]
async fn invalid_message_relationships_are_rejected_before_bot_lookup() {
    let (addr, calls, handle) = counting_json_server(r#"{"code":0}"#).await;
    let state = Arc::new(ChannelState::new(
        ChannelPolicy::default(),
        BotIdentityCacheConfig::default(),
    ));
    let mut event = dm_message_event("om_parent");
    event.message.thread_id = serde_json::from_str(r#""  ""#).unwrap();
    assert!(matches!(
        state.accept_message(event.clone()),
        ChannelDecision::Rejected(RejectEvent {
            reason: RejectReason::InvalidIdentifier,
            ..
        })
    ));
    let error = emit_message_event(
        client_for(addr),
        Arc::clone(&state),
        Arc::new(ChannelHandlers::default()),
        event,
    )
    .await
    .unwrap_err();
    assert_eq!(error, crate::LarkError::invalid_parameter("thread_id"));
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    assert!(matches!(
        state.accept_message(dm_message_event("om_parent")),
        ChannelDecision::Accepted(_)
    ));
    handle.abort();
}

#[cfg(feature = "channel")]
#[test]
fn unusable_resource_keys_do_not_hide_the_raw_content() {
    for content in [r#"{"image_key":"   "}"#, r#"{"image_key":17}"#] {
        let message =
            NormalizedMessage::from_event(message_event("om_image", "image", content)).unwrap();
        let error = message.decode_content(&Default::default()).unwrap_err();
        assert!(error.message_content_error().is_some());
        assert_eq!(message.content.as_str(), Some(content));
    }
}
