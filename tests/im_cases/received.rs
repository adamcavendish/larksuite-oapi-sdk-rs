use larksuite_oapi_sdk_rs::LarkError;
use larksuite_oapi_sdk_rs::event::{CardAction, CardActionTriggerRequest};
use larksuite_oapi_sdk_rs::events::im::{
    Message as EventMessage, P2ChatAccessEventBotP2pChatEnteredV1, P2ChatDisbandedV1,
    P2ChatMemberBotAddedV1, P2ChatMemberBotDeletedV1, P2ChatMemberUserAddedV1,
    P2ChatMemberUserDeletedV1, P2ChatMemberUserWithdrawnV1, P2ChatUpdatedV1,
    P2MessageReactionCreatedV1, P2MessageReactionDeletedV1, P2MessageReadV1, P2MessageRecalledV1,
    P2MessageReceiveV1, UserIdentity,
};
use larksuite_oapi_sdk_rs::id::{
    AppId, BatchMessageId, CardId, ChatId, DocumentId, ElementId, FileKey, ImageKey, InstanceId,
    MessageId, OpenBotId, OpenId, PersonId, ReactionId, TemplateId, ThreadId, UnionId, UserId,
};
use larksuite_oapi_sdk_rs::service::im::{
    Attachment, CardFormat, ContentKind, ContentLimit, ContentPart, DecodeOptions, DecodedContent,
    GetMessageRespData, ListMessageRespData, Message, MessageContentError, RenderStyle,
};
use serde_json::json;

#[test]
fn message_receive_topic_fields_are_typed() {
    let event: P2MessageReceiveV1 = serde_json::from_value(serde_json::json!({
        "sender": {
            "sender_id": {
                "open_id": "ou_sender",
                "user_id": "user_sender",
                "union_id": "on_sender"
            },
            "sender_type": "user",
            "tenant_key": "tenant_1"
        },
        "message": {
            "message_id": "om_reply",
            "root_id": "om_root",
            "parent_id": "om_parent",
            "thread_id": "omt_topic",
            "create_time": "1710000000000",
            "update_time": "1710000000001",
            "chat_id": "oc_group",
            "chat_type": "group",
            "message_type": "text",
            "content": "{\"text\":\"@_user_1 hello\"}",
            "mentions": [
                {
                    "key": "@_user_1",
                    "id": {
                        "open_id": "ou_mentioned",
                        "user_id": "user_mentioned",
                        "union_id": "on_mentioned"
                    },
                    "mentioned_type": "user",
                    "name": "Ada",
                    "tenant_key": "tenant_1"
                }
            ]
        }
    }))
    .unwrap();

    assert_eq!(
        event.message.message_id.require().unwrap().as_str(),
        "om_reply"
    );
    assert_eq!(event.message.root_id.require().unwrap().as_str(), "om_root");
    assert_eq!(
        event.message.parent_id.require().unwrap().as_str(),
        "om_parent"
    );
    assert_eq!(
        event.message.thread_id.require().unwrap().as_str(),
        "omt_topic"
    );
    assert_eq!(
        event.message.chat_id.require().unwrap().as_str(),
        "oc_group"
    );
    assert_eq!(event.message.chat_type, "group");
    assert_eq!(
        event.sender.open_id().map(|id| id.as_str()),
        Some("ou_sender")
    );
    assert_eq!(
        event.sender.user_id().map(|id| id.as_str()),
        Some("user_sender")
    );
    assert_eq!(
        event.sender.union_id().map(|id| id.as_str()),
        Some("on_sender")
    );

    let mention = &event.message.mentions[0];
    assert_eq!(mention.key, "@_user_1");
    assert_eq!(
        mention.open_id().map(|id| id.as_str()),
        Some("ou_mentioned")
    );
    assert_eq!(
        mention.user_id().map(|id| id.as_str()),
        Some("user_mentioned")
    );
    assert_eq!(
        mention.union_id().map(|id| id.as_str()),
        Some("on_mentioned")
    );
}

#[test]
fn message_receive_preserves_agent_flags_and_topic_sync_links() {
    let sync = serde_json::json!({
        "type": 0, "thread_id": "omt_root", "related_message_id": "om_related"
    });
    let event: P2MessageReceiveV1 = serde_json::from_value(serde_json::json!({
        "sender": {"is_agent": false},
        "message": {
            "sync_to_chat_info": sync,
            "mentions": [{"is_agent": true}, {"is_agent": false}, {}]
        }
    }))
    .unwrap();

    assert_eq!(event.sender.is_agent, Some(false));
    let mentions = &event.message.mentions;
    assert_eq!(mentions[0].is_agent, Some(true));
    assert_eq!(mentions[1].is_agent, Some(false));
    assert_eq!(mentions[2].is_agent, None);
    let link = event.message.sync_to_chat_info.as_ref().unwrap();
    assert_eq!(link.type_, Some(0));
    assert_eq!(
        link.thread_id.valid().map(|id| id.as_str()),
        Some("omt_root")
    );
    assert_eq!(
        link.related_message_id.valid().map(|id| id.as_str()),
        Some("om_related")
    );
    let encoded = serde_json::to_value(event).unwrap();
    assert_eq!(encoded["message"]["sync_to_chat_info"], sync);
    assert_eq!(encoded["sender"]["is_agent"], false);
    assert!(encoded["message"]["mentions"][2].get("is_agent").is_none());
}

#[test]
fn message_receive_rejects_unexpected_mention_shape() {
    let result: Result<P2MessageReceiveV1, _> = serde_json::from_value(serde_json::json!({
        "message": {
            "mentions": ["not-an-object"]
        }
    }));

    assert!(result.is_err());
}

#[test]
fn message_receive_missing_topic_fields_default() {
    let event: P2MessageReceiveV1 = serde_json::from_value(serde_json::json!({
        "sender": {},
        "message": {
            "message_id": "om_plain",
            "chat_id": "oc_group",
            "chat_type": "group",
            "message_type": "text",
            "content": "{\"text\":\"hello\"}"
        }
    }))
    .unwrap();

    assert!(event.message.sync_to_chat_info.is_none());
    assert_eq!(event.sender.is_agent, None);
    assert!(event.message.thread_id.is_missing());
    assert!(event.message.root_id.is_missing());
    assert!(event.message.parent_id.is_missing());
    assert!(event.message.mentions.is_empty());
    assert_eq!(event.sender.open_id().map(|id| id.as_str()), None);
}

#[test]
fn message_read_reader_is_typed() {
    let event: P2MessageReadV1 = serde_json::from_value(serde_json::json!({
        "reader": {
            "reader_id": {
                "open_id": "ou_reader",
                "user_id": "user_reader",
                "union_id": "on_reader"
            },
            "read_time": "1710000000123",
            "tenant_key": "tenant_read"
        },
        "message_id_list": ["om_1", "om_2"]
    }))
    .unwrap();

    assert_eq!(event.reader.read_time, "1710000000123");
    assert_eq!(event.reader.tenant_key, "tenant_read");
    assert_eq!(
        event.reader.open_id().map(|id| id.as_str()),
        Some("ou_reader")
    );
    assert_eq!(
        event.reader.user_id().map(|id| id.as_str()),
        Some("user_reader")
    );
    assert_eq!(
        event.reader.union_id().map(|id| id.as_str()),
        Some("on_reader")
    );
    assert_eq!(event.message_id_list.len(), 2);
}

#[test]
fn message_reaction_created_has_typed_emoji_and_user() {
    let event: P2MessageReactionCreatedV1 = serde_json::from_value(serde_json::json!({
        "message_id": "om_reaction",
        "reaction_type": { "emoji_type": "SMILE" },
        "operator_type": "user",
        "user_id": {
            "open_id": "ou_user",
            "user_id": "user_id_val",
            "union_id": ""
        },
        "app_id": "",
        "action_time": "1710000000000"
    }))
    .unwrap();

    assert_eq!(event.message_id.require().unwrap().as_str(), "om_reaction");
    assert_eq!(event.reaction_type.emoji_type.as_deref(), Some("SMILE"));
    assert_eq!(event.operator_type, "user");
    assert_eq!(
        event
            .user_id
            .as_ref()
            .and_then(UserIdentity::open_id)
            .map(|id| id.as_str()),
        Some("ou_user")
    );
}

#[test]
fn message_reaction_deleted_has_typed_emoji_and_app() {
    let event: P2MessageReactionDeletedV1 = serde_json::from_value(serde_json::json!({
        "message_id": "om_reaction",
        "reaction_type": { "emoji_type": "THUMBUP" },
        "operator_type": "app",
        "user_id": null,
        "app_id": "cli_app_123",
        "action_time": "1710000000001"
    }))
    .unwrap();

    assert_eq!(event.operator_type, "app");
    assert_eq!(event.app_id.require().unwrap().as_str(), "cli_app_123");
    assert_eq!(event.reaction_type.emoji_type.as_deref(), Some("THUMBUP"));
}

#[test]
fn message_recalled_has_recall_type() {
    let event: P2MessageRecalledV1 = serde_json::from_value(serde_json::json!({
        "message_id": "om_recalled",
        "chat_id": "oc_group",
        "recall_time": "1710000000000",
        "recall_type": "manual"
    }))
    .unwrap();

    assert_eq!(event.recall_type, "manual");
    assert_eq!(event.chat_id.require().unwrap().as_str(), "oc_group");
}

#[test]
fn chat_member_user_added_has_typed_operator_and_users() {
    let event: P2ChatMemberUserAddedV1 = serde_json::from_value(serde_json::json!({
        "chat_id": "oc_group",
        "operator_id": {
            "open_id": "ou_op",
            "user_id": "user_op",
            "union_id": ""
        },
        "operator_type": "user",
        "external": true,
        "operator_tenant_key": "tenant_op",
        "users": [{
            "name": "Ada",
            "tenant_key": "tenant_u",
            "user_id": {
                "open_id": "ou_u",
                "user_id": "user_u",
                "union_id": ""
            }
        }],
        "name": "Team Chat",
        "i18n_names": { "zh_cn": "组名", "en_us": "Group", "ja_jp": "" }
    }))
    .unwrap();

    assert_eq!(event.chat_id.require().unwrap().as_str(), "oc_group");
    assert_eq!(
        event
            .operator_id
            .as_ref()
            .and_then(UserIdentity::open_id)
            .map(|id| id.as_str()),
        Some("ou_op")
    );
    assert_eq!(event.users.len(), 1);
    assert_eq!(event.users[0].name, "Ada");
    assert_eq!(event.users[0].open_id().map(|id| id.as_str()), Some("ou_u"));
    assert_eq!(event.name, "Team Chat");
    assert_eq!(
        event.i18n_names.as_ref().unwrap().zh_cn.as_deref(),
        Some("组名")
    );
}

#[test]
fn chat_member_user_deleted_has_typed_operator_and_users() {
    let event: P2ChatMemberUserDeletedV1 = serde_json::from_value(serde_json::json!({
        "chat_id": "oc_group",
        "operator_id": { "open_id": "ou_op" },
        "external": false,
        "operator_tenant_key": "t1",
        "users": [],
        "name": "Chat",
        "i18n_names": {}
    }))
    .unwrap();

    assert!(event.users.is_empty());
    assert_eq!(event.name, "Chat");
    assert_eq!(
        event
            .operator_id
            .as_ref()
            .and_then(UserIdentity::open_id)
            .map(|id| id.as_str()),
        Some("ou_op")
    );
}

#[test]
fn chat_member_user_withdrawn_has_typed_operator_and_users() {
    let event: P2ChatMemberUserWithdrawnV1 = serde_json::from_value(serde_json::json!({
        "chat_id": "oc_group",
        "operator_id": { "user_id": "user_op" },
        "external": false,
        "operator_tenant_key": "t1",
        "users": [{
            "name": "Bob",
            "tenant_key": "t2",
            "user_id": { "user_id": "user_b" }
        }],
        "name": "Chat",
        "i18n_names": {}
    }))
    .unwrap();

    assert_eq!(event.users.len(), 1);
    assert_eq!(event.users[0].name, "Bob");
    assert_eq!(
        event
            .operator_id
            .as_ref()
            .and_then(UserIdentity::user_id)
            .map(|id| id.as_str()),
        Some("user_op")
    );
}

#[test]
fn chat_disbanded_has_name_i18n_and_typed_operator() {
    let event: P2ChatDisbandedV1 = serde_json::from_value(serde_json::json!({
        "chat_id": "oc_group",
        "operator_id": { "open_id": "ou_op" },
        "external": false,
        "operator_tenant_key": "t1",
        "name": "Old Chat",
        "i18n_names": { "zh_cn": "旧群", "en_us": "Old Group", "ja_jp": "古いグループ" }
    }))
    .unwrap();

    assert_eq!(event.name, "Old Chat");
    assert_eq!(
        event.i18n_names.as_ref().unwrap().en_us.as_deref(),
        Some("Old Group")
    );
    assert_eq!(
        event
            .operator_id
            .as_ref()
            .and_then(UserIdentity::open_id)
            .map(|id| id.as_str()),
        Some("ou_op")
    );
}

#[test]
fn chat_updated_has_typed_changes_and_moderator_list() {
    let event: P2ChatUpdatedV1 = serde_json::from_value(serde_json::json!({
        "chat_id": "oc_group",
        "operator_id": { "open_id": "ou_op" },
        "external": false,
        "operator_tenant_key": "t1",
        "after_change": {
            "name": "Renamed",
            "owner_id": { "open_id": "ou_owner" },
            "labels": ["label1"],
            "group_message_type": "thread",
            "restricted_mode_setting": { "status": true }
        },
        "before_change": {
            "name": "Original"
        },
        "moderator_list": {
            "added_member_list": [{
                "tenant_key": "t_mod",
                "user_id": { "open_id": "ou_mod" }
            }],
            "removed_member_list": []
        }
    }))
    .unwrap();

    assert_eq!(event.after_change.as_ref().unwrap().name, "Renamed");
    assert_eq!(event.before_change.as_ref().unwrap().name, "Original");
    assert_eq!(
        event
            .operator_id
            .as_ref()
            .and_then(UserIdentity::open_id)
            .map(|id| id.as_str()),
        Some("ou_op")
    );
    let mod_list = event.moderator_list.as_ref().unwrap();
    assert_eq!(mod_list.added_member_list.len(), 1);
    assert_eq!(
        mod_list.added_member_list[0]
            .open_id()
            .map(|id| id.as_str()),
        Some("ou_mod")
    );
    assert_eq!(
        event
            .after_change
            .as_ref()
            .and_then(|change| change.restricted_mode_setting.as_ref())
            .and_then(|setting| setting.status),
        Some(true)
    );
}

#[test]
fn bot_added_and_deleted_have_name_i18n_and_typed_operator() {
    let added: P2ChatMemberBotAddedV1 = serde_json::from_value(serde_json::json!({
        "chat_id": "oc_group",
        "operator_id": { "open_id": "ou_op" },
        "external": false,
        "operator_tenant_key": "t1",
        "name": "Bot Chat",
        "i18n_names": { "zh_cn": "机器人群", "en_us": "Robot Group" }
    }))
    .unwrap();

    assert_eq!(added.name, "Bot Chat");
    assert_eq!(
        added.i18n_names.as_ref().unwrap().en_us.as_deref(),
        Some("Robot Group")
    );
    assert_eq!(
        added
            .operator_id
            .as_ref()
            .and_then(UserIdentity::open_id)
            .map(|id| id.as_str()),
        Some("ou_op")
    );

    let deleted: P2ChatMemberBotDeletedV1 = serde_json::from_value(serde_json::json!({
        "chat_id": "oc_group",
        "operator_id": { "open_id": "ou_op" },
        "external": false,
        "operator_tenant_key": "t1",
        "name": "Bot Chat",
        "i18n_names": {}
    }))
    .unwrap();

    assert_eq!(deleted.name, "Bot Chat");
    assert_eq!(
        deleted
            .operator_id
            .as_ref()
            .and_then(UserIdentity::open_id)
            .map(|id| id.as_str()),
        Some("ou_op")
    );
}

#[test]
fn bot_p2p_chat_entered_has_typed_operator() {
    let event: P2ChatAccessEventBotP2pChatEnteredV1 = serde_json::from_value(serde_json::json!({
        "chat_id": "oc_p2p",
        "operator_id": { "open_id": "ou_enter" },
        "last_message_id": "om_last",
        "last_message_create_time": "1710000000000"
    }))
    .unwrap();

    assert_eq!(event.chat_id.require().unwrap().as_str(), "oc_p2p");
    assert_eq!(event.last_message_id.require().unwrap().as_str(), "om_last");
    assert_eq!(
        event
            .operator_id
            .as_ref()
            .and_then(UserIdentity::open_id)
            .map(|id| id.as_str()),
        Some("ou_enter")
    );
}

#[test]
fn typed_event_subfields_accept_null_values() {
    let reaction: P2MessageReactionCreatedV1 = serde_json::from_value(serde_json::json!({
        "reaction_type": { "emoji_type": null }
    }))
    .unwrap();
    assert_eq!(reaction.reaction_type.emoji_type, None);

    let added: P2ChatMemberUserAddedV1 = serde_json::from_value(serde_json::json!({
        "i18n_names": {
            "zh_cn": null,
            "en_us": null,
            "ja_jp": null
        }
    }))
    .unwrap();
    let names = added.i18n_names.unwrap();
    assert_eq!(names.zh_cn, None);
    assert_eq!(names.en_us, None);
    assert_eq!(names.ja_jp, None);

    let updated: P2ChatUpdatedV1 = serde_json::from_value(serde_json::json!({
        "after_change": {
            "restricted_mode_setting": {
                "status": null,
                "screenshot_has_permission_setting": null,
                "download_has_permission_setting": null,
                "message_has_permission_setting": null
            }
        }
    }))
    .unwrap();
    let setting = updated
        .after_change
        .unwrap()
        .restricted_mode_setting
        .unwrap();
    assert_eq!(setting.status, None);
    assert_eq!(setting.screenshot_has_permission_setting, None);
    assert_eq!(setting.download_has_permission_setting, None);
    assert_eq!(setting.message_has_permission_setting, None);
}

#[test]
fn default_event_structs_deserialize_empty_payload() {
    let _: P2MessageReadV1 = serde_json::from_value(serde_json::json!({})).unwrap();
    let _: P2MessageRecalledV1 = serde_json::from_value(serde_json::json!({})).unwrap();
    let _: P2MessageReactionCreatedV1 = serde_json::from_value(serde_json::json!({})).unwrap();
    let _: P2MessageReactionDeletedV1 = serde_json::from_value(serde_json::json!({})).unwrap();
    let _: P2ChatMemberUserAddedV1 = serde_json::from_value(serde_json::json!({})).unwrap();
    let _: P2ChatMemberUserDeletedV1 = serde_json::from_value(serde_json::json!({})).unwrap();
    let _: P2ChatMemberUserWithdrawnV1 = serde_json::from_value(serde_json::json!({})).unwrap();
    let _: P2ChatDisbandedV1 = serde_json::from_value(serde_json::json!({})).unwrap();
    let _: P2ChatUpdatedV1 = serde_json::from_value(serde_json::json!({})).unwrap();
    let _: P2ChatMemberBotAddedV1 = serde_json::from_value(serde_json::json!({})).unwrap();
    let _: P2ChatMemberBotDeletedV1 = serde_json::from_value(serde_json::json!({})).unwrap();
    let _: P2ChatAccessEventBotP2pChatEnteredV1 =
        serde_json::from_value(serde_json::json!({})).unwrap();
}

#[test]
fn identifiers_parse_and_serialize_without_changing_wire_values() {
    fn verify<T>(input: &str)
    where
        T: std::str::FromStr<Err = LarkError>
            + TryFrom<String, Error = LarkError>
            + serde::Serialize
            + serde::de::DeserializeOwned
            + std::fmt::Debug
            + PartialEq,
    {
        let parsed = input.parse::<T>().unwrap();
        assert_eq!(parsed, T::try_from(input.to_owned()).unwrap());
        assert_eq!(
            parsed,
            serde_json::from_value::<T>(serde_json::json!(input)).unwrap()
        );
        assert_eq!(serde_json::to_value(&parsed).unwrap(), input);
        assert!(!format!("{parsed:?}").contains(input));
        for invalid in ["", " ", "\t", ".", "..", " .. "] {
            assert!(invalid.parse::<T>().is_err());
            assert!(T::try_from(invalid.to_owned()).is_err());
            assert!(serde_json::from_value::<T>(serde_json::json!(invalid)).is_err());
        }
        assert!(serde_json::from_value::<T>(serde_json::json!(123)).is_err());
    }

    let value = format!(" private-AbC/中%{} ", "x".repeat(164));
    verify::<MessageId>(&value);
    verify::<BatchMessageId>(&value);
    verify::<ChatId>(&value);
    verify::<ThreadId>(&value);
    verify::<OpenId>(&value);
    verify::<UserId>(&value);
    verify::<UnionId>(&value);
    verify::<AppId>(&value);
    verify::<OpenBotId>(&value);
    verify::<DocumentId>(&value);
    verify::<CardId>(&"中".repeat(20));
    verify::<ElementId>("private_ID100");
    verify::<TemplateId>(&value);
    verify::<InstanceId>(&value);
    verify::<ImageKey>(&value);
    verify::<FileKey>(&value);
    verify::<ReactionId>(&value);
    assert_eq!(value.parse::<MessageId>().unwrap().into_string(), value);

    let too_long = "中".repeat(21);
    let error = too_long.parse::<CardId>().unwrap_err();
    assert!(!format!("{error} {error:?}").contains(&too_long));
    assert!(CardId::try_from(too_long.clone()).is_err());
    assert!(serde_json::from_value::<CardId>(serde_json::json!(too_long)).is_err());

    assert!("a".repeat(20).parse::<ElementId>().is_ok());
    for invalid in [
        "3private",
        "_private",
        "private-name",
        "中文",
        &"x".repeat(21),
    ] {
        let error = invalid.parse::<ElementId>().unwrap_err();
        assert!(!format!("{error} {error:?}").contains(invalid));
        assert!(serde_json::from_value::<ElementId>(serde_json::json!(invalid)).is_err());
    }
}

#[test]
fn partial_identity_separates_namespaces_and_preserves_unrecognized_values() {
    let value = serde_json::json!({
        "open_id":"private-same",
        "user_id":"private-tenant",
        "union_id":{"future":"private-value"}
    });
    let identity: UserIdentity = serde_json::from_value(value.clone()).unwrap();
    assert!(PersonId::OpenId("private-same".parse().unwrap()).matches(&identity));
    assert!(!PersonId::UserId("private-same".parse().unwrap()).matches(&identity));
    assert!(identity.union_id().is_none());
    assert!(identity.union_id.require().is_err());
    assert_eq!(
        identity.union_id.invalid_value().unwrap()["future"].as_str(),
        Some("private-value")
    );
    assert!(!format!("{identity:?}").contains("private-"));
    assert_eq!(serde_json::to_value(identity).unwrap(), value);
}

#[test]
fn optional_message_relationships_keep_empty_missing_and_invalid_states() {
    let message: EventMessage = serde_json::from_value(serde_json::json!({
        "message_id":"om", "root_id":"", "parent_id":"parent", "upper_message_id":"container",
        "sync_to_chat_info":{"related_message_id":"copy","thread_id":"root-thread"}
    }))
    .unwrap();
    let ids = message.identifiers().unwrap();
    assert_eq!(ids.message_id().as_str(), "om");
    assert_eq!(ids.parent_id().unwrap().as_str(), "parent");
    assert_eq!(ids.upper_message_id().unwrap().as_str(), "container");
    assert_eq!(ids.related_message_id().unwrap().as_str(), "copy");
    assert_eq!(ids.sync_thread_id().unwrap().as_str(), "root-thread");
    assert!(ids.root_id().is_none());
    assert!(ids.thread_id().is_none());
    assert!(message.thread_id.is_missing());
    assert!(!message.root_id.is_missing());
    assert_eq!(message.root_id.invalid_value().unwrap().as_str(), Some(""));
    assert!(message.root_id.require().is_err());

    for invalid in [
        serde_json::json!(" "),
        serde_json::json!(".."),
        serde_json::json!(true),
    ] {
        let message: EventMessage = serde_json::from_value(serde_json::json!({
            "message_id":"om", "thread_id":invalid
        }))
        .unwrap();
        assert_eq!(
            message.identifiers().unwrap_err(),
            LarkError::invalid_parameter("thread_id")
        );
        assert_eq!(serde_json::to_value(message).unwrap()["thread_id"], invalid);
    }
    assert_eq!(
        EventMessage::default().identifiers().unwrap_err(),
        LarkError::missing_parameter("message_id")
    );
}

#[test]
fn card_callbacks_share_user_chat_and_message_namespaces() {
    let request: CardActionTriggerRequest = serde_json::from_value(serde_json::json!({
        "operator":{"open_id":"open","user_id":"user","union_id":"union"},
        "context":{"open_message_id":"m","open_chat_id":"c"}
    }))
    .unwrap();
    let operator = request.operator.unwrap();
    let context = request.context.unwrap();
    let legacy: CardAction = serde_json::from_value(serde_json::json!({
        "open_id":"open","user_id":"user","union_id":"union","open_message_id":"m","open_chat_id":"c",
        "action":{"tag":"button","value":{}}
    })).unwrap();
    assert_eq!(
        operator.open_id.require().unwrap(),
        legacy.open_id.require().unwrap()
    );
    assert_eq!(
        operator.user_id.require().unwrap(),
        legacy.user_id.require().unwrap()
    );
    assert_eq!(
        operator.union_id.require().unwrap(),
        legacy.union_id.require().unwrap()
    );
    assert_eq!(
        context.open_message_id.require().unwrap(),
        legacy.open_message_id.require().unwrap()
    );
    assert_eq!(
        context.open_chat_id.require().unwrap(),
        legacy.open_chat_id.require().unwrap()
    );
}

fn same_received_message(kind: &str, raw: &str) -> (P2MessageReceiveV1, Message) {
    let mut common = json!({
        "message_id":"private-trigger", "root_id":"private-root", "parent_id":"private-parent",
        "upper_message_id":"private-forward", "thread_id":"private-thread", "chat_id":"private-chat",
        "mentions":[{"key":"@_user_1","name":"Ada", "id":{"open_id":"private-u"}}]
    });
    common["message_type"] = json!(kind);
    common["content"] = json!(raw);
    let event = serde_json::from_value(json!({"message":common})).unwrap();
    let object = common.as_object_mut().unwrap();
    object.remove("content");
    object.remove("message_type");
    common["msg_type"] = json!(kind);
    common["body"] = json!({"content":raw});
    common["mentions"][0]["id"] = json!("private-u");
    common["mentions"][0]["id_type"] = json!("open_id");
    let rest: Message = serde_json::from_value(common).unwrap();
    (event, rest)
}

#[test]
fn message_body_views_are_consistent_across_receive_get_list_and_mget_items() {
    for (kind, raw, text) in [
        ("text", r#"{"text":"@_user_1 hello"}"#, "@Ada hello"),
        (
            "post",
            r#"{"content":[[{"tag":"at","user_id":"@_user_1"}]]}"#,
            "@Ada",
        ),
        ("image", r#"{"image_key":"private-image"}"#, ""),
        (
            "file",
            r#"{"file_key":"private-file","file_name":"private-name"}"#,
            "",
        ),
        (
            "audio",
            r#"{"file_key":"private-audio","duration":"0"}"#,
            "",
        ),
        (
            "media",
            r#"{"file_key":"private-video","image_key":"private-cover","duration":4500}"#,
            "",
        ),
        ("sticker", r#"{"file_key":"private-sticker"}"#, ""),
        ("share_chat", r#"{"chat_id":"private-group"}"#, ""),
        ("share_user", r#"{"user_id":"private-contact"}"#, ""),
        (
            "merge_forward",
            r#"{"content":"Merged and Forwarded Message"}"#,
            "Merged and Forwarded Message",
        ),
        (
            "interactive",
            r#"{"json_card":"{\"body\":{\"elements\":[{\"tag\":\"text\",\"property\":{\"content\":\"inside\"}}]}}"}"#,
            "inside",
        ),
        ("unknown", "private-not-json", ""),
    ] {
        let (event, rest) = same_received_message(kind, raw);
        let page = json!({"items":[rest]});
        let get: GetMessageRespData = serde_json::from_value(page.clone()).unwrap();
        let list: ListMessageRespData = serde_json::from_value(page).unwrap();
        let decoded = event.message.decode().unwrap();
        let content = decoded.content();
        assert_eq!(content.raw(), Some(raw));
        assert_eq!(content.text(), text, "{kind}");
        assert_eq!(content.message_type(), Some(kind));
        assert_eq!(decoded.message_id().as_str(), "private-trigger");
        let ids = decoded.identifiers();
        assert_eq!(ids.parent_id().unwrap().as_str(), "private-parent");
        assert_eq!(ids.thread_id().unwrap().as_str(), "private-thread");
        assert_eq!(ids.upper_message_id().unwrap().as_str(), "private-forward");
        assert!(!format!("{decoded:?} {content:?}").contains("private-"));
        for item in [get.items.unwrap(), list.items.unwrap()] {
            assert_eq!(decoded, item[0].decode().unwrap());
        }
        if kind == "media" {
            assert!(matches!(
                content.attachments().next(), Some(Attachment::Video {
                    file_key, cover_image_key: Some(cover), duration_ms: Some(4500), ..
                }) if file_key.as_str() == "private-video" && cover.as_str() == "private-cover"
            ));
        }
        if kind == "audio" {
            assert!(matches!(
                content.attachments().next(),
                Some(Attachment::Audio {
                    duration_ms: Some(0),
                    ..
                })
            ));
        }
        if kind == "sticker" {
            assert!(
                content
                    .attachments()
                    .next()
                    .unwrap()
                    .download(decoded.message_id())
                    .is_none()
            );
        }
    }
}

#[test]
fn a_damaged_item_preserves_the_page_and_the_original_field() {
    let page: ListMessageRespData = serde_json::from_value(json!({"items":[
        {"message_id":"one","msg_type":"text","body":{"content":{"private":1}}},
        {"message_id":"two","msg_type":"text","body":{"content":"private-data"}},
        {"message_id":"three","msg_type":"text","body":{}},
        {"message_id":"four","msg_type":"text","body":{"content":"{\"text\":\"\"}"}},
        {"message_id":"five","msg_type":"future","body":{"content":"private-data"}},
        {"message_id":"six","deleted":true,"body":{"content":"private-data"}},
        {"message_id":"seven","msg_type":7,"body":{"content":"private-data"}},
        {"message_id":"eight","msg_type":"text","body":false},
        {"message_id":"nine","msg_type":"text","body":{"content":"{\"text\":\"ok\"}"}}
    ]}))
    .unwrap();
    let items = page.items.unwrap();
    assert_eq!(items.len(), 9);
    assert_eq!(
        items[0].body.as_ref().unwrap().raw()["content"]["private"],
        1
    );
    assert_eq!(
        items[0].decode().unwrap_err().message_content_error(),
        Some(&MessageContentError::WrongType("content"))
    );
    let invalid = items[1].decode().unwrap_err();
    assert_eq!(invalid.clone(), invalid);
    assert_eq!(invalid.json_error().unwrap().line, None);
    assert!(!format!("{invalid} {invalid:?}").contains("private"));
    assert_eq!(
        items[2].decode().unwrap_err().message_content_error(),
        Some(&MessageContentError::Missing("content"))
    );
    let empty = items[3].decode().unwrap();
    assert_eq!(empty.content().kind(), &ContentKind::Text);
    assert_eq!(empty.content().text(), "");
    assert!(!empty.content().is_truncated());
    let unknown = items[4].decode().unwrap();
    assert_eq!(unknown.content().kind(), &ContentKind::Unknown);
    assert_eq!(unknown.content().raw(), Some("private-data"));
    let deleted = items[5].decode().unwrap();
    assert_eq!(deleted.content().kind(), &ContentKind::Deleted);
    assert_eq!(deleted.content().text(), "");
    assert_eq!(
        items[6].decode().unwrap_err().message_content_error(),
        Some(&MessageContentError::WrongType("msg_type"))
    );
    assert_eq!(
        items[7].decode().unwrap_err().message_content_error(),
        Some(&MessageContentError::WrongType("body"))
    );
    assert_eq!(items[8].decode().unwrap().content().text(), "ok");
    let event: P2MessageReceiveV1 = serde_json::from_value(json!({"message":{
        "message_type":"text","content":"{\"text\":\"ok\"}"
    }}))
    .unwrap();
    assert!(event.message.decode().is_err());
    assert_eq!(
        event
            .message
            .decode_content(&DecodeOptions::default())
            .unwrap()
            .text(),
        "ok"
    );
}

#[test]
fn post_locales_and_element_order_do_not_duplicate_the_converted_body() {
    let value = json!({
        "en_us": {
            "title":"Read",
            "content":[[{"tag":"text","text":"private-fallback"}]],
            "content_v2":[
                [{"tag":"text","text":"See "},{"tag":"a","text":"site","href":"https://example.test"}],
                [{"tag":"at","user_id":"@_user_1","user_name":"Fallback"},{"tag":"file","file_key":"f","file_name":"book"}],
                [{"tag":"code_block","text":"@_user_2 ![image](img_code)","language":"rust"}],
                [{"tag":"img","image_key":"img_1"},{"tag":"future","content":"private-hidden"}]
            ]
        },
        "zh_cn":{"title":"","content":[[{"tag":"text","text":"中文"}]]}
    });
    let raw = value.to_string();
    let (event, rest) = same_received_message("post", &raw);
    assert_eq!(event.message.decode().unwrap().content().text(), "中文");
    let options = DecodeOptions::default().locale("en_us");
    let a = event.message.decode_with(&options).unwrap();
    let b = rest.decode_with(&options).unwrap();
    assert_eq!(a, b);
    let content = a.content();
    assert_eq!(content.locale(), Some("en_us"));
    assert_eq!(
        content.text(),
        "Read\nSee site\n@Ada\n@_user_2 ![image](img_code)"
    );
    assert_eq!(content.mentions().count(), 1);
    assert_eq!(
        content.attachments().cloned().collect::<Vec<_>>(),
        [
            Attachment::File {
                file_key: "f".parse().unwrap(),
                file_name: Some("book".into())
            },
            Attachment::Image("img_1".parse().unwrap())
        ]
    );
    assert!(matches!(content.parts().last(), Some(ContentPart::Unknown(tag)) if tag=="future"));
    let rendered = content.render(RenderStyle::Markdown, 1024);
    assert!(rendered.as_str().contains("[site](https://example.test)"));
    assert!(!rendered.as_str().contains("private-"));
}

#[test]
fn inline_markdown_ignores_code_escapes_and_untrusted_image_urls() {
    let raw = json!({"content_v2":[
        [{"tag":"md","text":"<at user_id=\"ou_1\">Ada</at> ![image](img_yes)"}],
        [{"tag":"md","text":"````rust\n@_user_1\n```\n![image](img_no)"}],
        [{"tag":"md","text":"<at user_id=\"all\">Everyone</at>\n````"}],
        [{"tag":"md","text":"~~~\n![image](img_no)\n~~~\n`@_user_2` \\@_user_3 @all @_user_3x"}],
        [{"tag":"md","text":"![external](https://example.test) ![bad](img_../secret)"}],
        [{"tag":"md","text":"@_user_4"}]
    ]})
    .to_string();
    let content = DecodedContent::decode("post", &raw).unwrap();
    assert_eq!(
        content
            .mentions()
            .map(|entry| entry.key.as_str())
            .collect::<Vec<_>>(),
        ["ou_1", "@_user_4"]
    );
    assert_eq!(
        content.attachments().cloned().collect::<Vec<_>>(),
        [Attachment::Image("img_yes".parse().unwrap())]
    );
    assert!(content.text().contains("![image](img_no)"));
    assert!(content.text().contains("https://example.test"));
}

#[test]
fn unmatched_backticks_leave_following_placeholders_visible() {
    let raw = json!({"content_v2":[
        [{"tag":"md","text":"unpaired ` @_user_1 ``@_user_2 ![image](img_skip)`` @_user_3"}],
        [{"tag":"md","text":"mixed ``@_user_4 ` @_user_5`` @_user_6"}],
        [{"tag":"md","text":"escaped \\``@_user_7` @_user_8"}],
        [{"tag":"md","text":"unpaired `` ![image](img_visible)"}]
    ]})
    .to_string();
    let content = DecodedContent::decode("post", &raw).unwrap();
    assert_eq!(
        content
            .mentions()
            .map(|entry| entry.key.as_str())
            .collect::<Vec<_>>(),
        ["@_user_1", "@_user_3", "@_user_6", "@_user_8"]
    );
    assert_eq!(
        content.attachments().cloned().collect::<Vec<_>>(),
        [Attachment::Image("img_visible".parse().unwrap())]
    );
}

#[test]
fn nested_panel_headers_count_towards_element_depth_across_escaped_properties() {
    let mut item = json!({"tag":"text","content":"visible"});
    for _ in 0..4 {
        let property = json!({"header":{"text_tag_list":[item]}}).to_string();
        item = json!({"tag":"collapsible_panel","property":property});
    }
    let raw = json!({"elements":[item]}).to_string();
    let decode = |depth| {
        DecodedContent::decode_with(
            "interactive",
            &raw,
            &DecodeOptions::default().max_depth(depth),
        )
    };
    assert_eq!(decode(5).unwrap().text(), "visible");
    assert_eq!(
        decode(4).unwrap_err().message_content_error(),
        Some(&MessageContentError::Limit(ContentLimit::Depth))
    );
}

#[test]
fn hidden_card_references_are_absent_from_display_mentions_and_attachments() {
    let card = json!({"elements":[
        {"tag":"text","text":"public"},
        {"tag":"at","userID":"p","user_name":"private-fallback"},
        {"tag":"person","userID":"u"},
        {"tag":"person_list","persons":[{"id":"v","hidden":true}]},
        {"tag":"image","imageID":"i","alt":"private-label","img_key":"img_private"}
    ]});
    let data = json!({
        "at_users":{"p":{"mention_key":"@_user_1","content":"private-mention"}},
        "persons":{"u":{"content":"private-person"},"v":{"content":"private-list"}},
        "images":{"i":{"origin_key":"img_private"}}
    });
    for (field, value) in [("visible", false), ("hidden", true)] {
        for at_group in [false, true] {
            let mut attachment = data.clone();
            for (group, key) in [("at_users", "p"), ("persons", "u"), ("images", "i")] {
                let item = &mut attachment[group];
                let target = if at_group { item } else { &mut item[key] };
                target[field] = json!(value);
            }
            let raw =
                json!({"json_card":card,"json_attachment":attachment.to_string()}).to_string();
            let decoded = DecodedContent::decode("interactive", &raw).unwrap();
            assert_eq!(decoded.text(), "public");
            assert_eq!(decoded.mentions().count(), 0);
            assert_eq!(decoded.attachments().count(), 0);
            assert_eq!(decoded.raw(), Some(raw.as_str()));
        }
    }
}

#[test]
fn cards_follow_visible_fields_and_only_referenced_attachments() {
    let document = json!({
        "schema":2,
        "header":{"property":{"title":{"property":{"i18nContent":{"zh_cn":"标题","en_us":"Heading"}}}}},
        "body":{"property":{"elements":[
            {"tag":"text","property":"{\"content\":\"First\"}"},
            {"tag":"at","property":{"userID":"p"}},
            {"tag":"person","property":{"userID":"u"}},
            {"tag":"image","property":{"imageID":"img-1"}},
            {"tag":"collapsible_panel","expanded":false,"header":{"title":{"content":"Details"}},
             "elements":[{"tag":"column_set","columns":[{"tag":"column","elements":[{"tag":"markdown","content":"Fold"}]}]}]},
            {"tag":"form","elements":[
                {"tag":"button","text":{"content":"Save"},"value":{"text":"private-value"},"behaviors":[{"value":"private-action"}]},
                {"tag":"input","placeholder":{"content":"Comment"},"default_value":"private-initial"},
                {"tag":"text","hidden":true,"content":"private-hidden"}
            ]},
            {"tag":"table","columns":[{"name":"a","displayName":"Visible"}],
             "rows":[{"a":{"data":"First cell"},"b":"private-secret"}]},
            {"tag":"future","text":"private-unknown","elements":[{"tag":"text","content":"private-nested"}]}
        ]}}
    });
    let attachment = json!({
        "at_users":{"p":{"mention_key":"@_user_1","content":"private-stale"}},
        "persons":{"u":{"content":"Bob"},"unreferenced":{"content":"private-unused"}},
        "images":{"img-1":{"origin_key":"img_abc","token":"private-token"}}
    });
    for metadata in [attachment.clone(), json!(attachment.to_string())] {
        let raw = json!({"card_schema":"2.0","json_card":json!(document.to_string()).to_string(), "json_attachment":metadata}).to_string();
        let (event, rest) = same_received_message("interactive", &raw);
        let options = DecodeOptions::default().locale("en_us");
        let decoded = event.message.decode_with(&options).unwrap();
        assert_eq!(decoded, rest.decode_with(&options).unwrap());
        let content = decoded.content();
        assert_eq!(
            content.kind(),
            &ContentKind::Interactive {
                format: CardFormat::V2,
                wrapped: true
            }
        );
        assert_eq!(
            content.text(),
            "Heading\nFirst\n@Ada\nBob\nDetails\nFold\nSave\nComment\nVisible\nFirst cell"
        );
        assert_eq!(content.raw(), Some(raw.as_str()));
        assert_eq!(content.mentions().next().unwrap().key, "@_user_1");
        assert_eq!(
            content.attachments().cloned().collect::<Vec<_>>(),
            [Attachment::Image("img_abc".parse().unwrap())]
        );
        assert!(
            !content
                .render(RenderStyle::Markdown, 8192)
                .as_str()
                .contains("private-")
        );
    }
}

#[test]
fn simplified_and_direct_cards_use_one_visible_document() {
    for (raw, format, expected) in [
        (
            json!({"title":"Title","elements":[[{"tag":"text","text":"A"},{"tag":"button","text":"B"}]]}),
            CardFormat::Simplified,
            "Title\nAB",
        ),
        (
            json!({"i18n_header":{"en_us":{"title":{"content":"English"}}},"elements":[{"tag":"div","text":{"tag":"plain_text","content":"V1"}}]}),
            CardFormat::V1,
            "English\nV1",
        ),
        (
            json!({"schema":"2.0","body":{"elements":[{"tag":"markdown","content":"V2"}]},"elements":[{"tag":"text","text":"private-fallback"}]}),
            CardFormat::V2,
            "V2",
        ),
        (
            json!({"schema":"9.1","body":{"elements":[{"tag":"markdown","content":"private-future"}]}}),
            CardFormat::Unknown,
            "",
        ),
    ] {
        let raw = raw.to_string();
        let content = DecodedContent::decode("interactive", &raw).unwrap();
        assert_eq!(
            content.kind(),
            &ContentKind::Interactive {
                format,
                wrapped: false
            }
        );
        assert_eq!(content.text(), expected);
        assert_eq!(content.raw(), Some(raw.as_str()));
    }
}

#[test]
fn input_and_output_limits_have_distinct_recovery_paths() {
    let raw = r#"{"text":"中🙂ABC"}"#;
    for (limit, expected) in [
        (0, ""),
        (1, ""),
        (2, ""),
        (3, "…"),
        (6, "中…"),
        (9, "中…"),
        (10, "中🙂ABC"),
    ] {
        let preview = DecodedContent::decode_with(
            "text",
            raw,
            &DecodeOptions::default().max_text_bytes(limit),
        )
        .unwrap();
        assert_eq!(preview.text(), expected);
        assert_eq!(preview.is_truncated(), limit < 10);
        assert!(preview.text().len() <= limit);
        assert_eq!(preview.render(RenderStyle::Plain, 10).as_str(), "中🙂ABC");
        let owned = preview.into_text();
        assert_eq!(owned.is_truncated(), limit < 10);
        assert_eq!(owned.into_string(), expected);
    }
    let text = r#"{"title":"ABC","content":[[{"tag":"text","text":"中"}]]}"#;
    assert_eq!(
        DecodedContent::decode_with("post", text, &DecodeOptions::default().max_text_bytes(6))
            .unwrap()
            .text(),
        "ABC…"
    );
    let many = json!({"elements": vec![json!({"tag":"hr"}); 2048]}).to_string();
    let deep = format!("{{\"hidden\":{}0{}}}", "[".repeat(96), "]".repeat(96));
    let escaped = r#"{"json_card":"{\"body\":{\"elements\":[]}}"}"#;
    for (body, limit, options) in [
        (
            &many[..],
            ContentLimit::Nodes,
            DecodeOptions::default().max_nodes(64),
        ),
        (
            &deep[..],
            ContentLimit::Depth,
            DecodeOptions::default().max_depth(usize::MAX),
        ),
        (
            escaped,
            ContentLimit::InputBytes,
            DecodeOptions::default().max_input_bytes(escaped.len()),
        ),
        (
            escaped,
            ContentLimit::NestedJson,
            DecodeOptions::default().max_nested_json(0),
        ),
        (
            r#"{"title":"abcd"}"#,
            ContentLimit::ExpandedBytes,
            DecodeOptions::default().max_expanded_bytes(3),
        ),
    ] {
        let error = DecodedContent::decode_with("interactive", body, &options).unwrap_err();
        assert_eq!(
            error.message_content_error(),
            Some(&MessageContentError::Limit(limit))
        );
    }
    let system = r#"{"template":"{name}{name}","name":"{name}"}"#;
    assert_eq!(
        DecodedContent::decode("system", system).unwrap().text(),
        "{name}{name}"
    );
}

#[test]
fn invalid_known_bodies_report_local_and_sanitized_reasons() {
    for (kind, raw) in [
        ("text", r#"{"text":{"private":1}}"#),
        ("post", r#"{"content":[{"private":"value"}]}"#),
        ("image", r#"{"image_key":" "}"#),
        ("media", r#"{"file_key":"private-value","duration":-1}"#),
        (
            "audio",
            r#"{"file_key":"private-value","duration":"9223372036854775808"}"#,
        ),
        ("interactive", r#"{"json_card":"private-content"}"#),
        (
            "interactive",
            r#"{"json_card":{},"json_attachment":"private-content"}"#,
        ),
        (
            "interactive",
            r#"{"body":{"elements":[{"tag":"text","property":"private-content"}]}}"#,
        ),
    ] {
        let error = DecodedContent::decode(kind, raw).unwrap_err();
        assert!(error.message_content_error().is_some());
        assert!(!format!("{error} {error:?}").contains("private-"));
        assert_eq!(error.status(), None);
        assert_eq!(error.api_code(), None);
    }
}

#[test]
fn resource_labels_and_link_destinations_are_explicit_presentation_choices() {
    let image = DecodedContent::decode("image", r#"{"image_key":"img_1"}"#).unwrap();
    assert_eq!(image.text(), "");
    assert_eq!(
        image.render(RenderStyle::WithPlaceholders, 7).as_str(),
        "[image]"
    );
    assert_eq!(
        image.render(RenderStyle::Markdown, 1024).as_str(),
        "![image](img_1)"
    );
    assert_eq!(
        image.render(RenderStyle::WithPlaceholders, 5).as_str(),
        "[i…"
    );
    let unknown = DecodedContent::decode("future", "private").unwrap();
    assert_eq!(unknown.text(), "");
    assert_eq!(
        unknown.render(RenderStyle::WithPlaceholders, 64).as_str(),
        "[unsupported message]"
    );
    let post = DecodedContent::decode("post", r#"{"title":"A","content":[[{"tag":"a","text":"B","href":"link"},{"tag":"file","file_key":"private"}]]}"#).unwrap();
    assert_eq!(post.text(), "A\nB");
    assert_eq!(
        post.render(RenderStyle::WithPlaceholders, 64).as_str(),
        "A\nB[file]"
    );
    let markdown = "**A**\n[B](link)[file]";
    for limit in 0..=markdown.len() + 1 {
        let rendered = post.render(RenderStyle::Markdown, limit);
        assert!(rendered.as_str().len() <= limit);
        assert_eq!(rendered.is_truncated(), limit < markdown.len());
        if !rendered.is_truncated() {
            assert_eq!(rendered.as_str(), markdown);
        }
    }
}

#[test]
fn specialized_messages_keep_wire_metadata_independent_of_local_display_settings() {
    for (kind, raw, expected, text) in [
        (
            "video_chat",
            r#"{"topic":"Sync","start_time":"42"}"#,
            ContentKind::VideoChat {
                start_time_ms: Some(42),
            },
            "Sync",
        ),
        (
            "share_calendar_event",
            r#"{"summary":"Lunch","start_time":"0","end_time":"3600000"}"#,
            ContentKind::Calendar {
                start_time_ms: Some(0),
                end_time_ms: Some(3600000),
            },
            "Lunch",
        ),
        (
            "general_calendar",
            r#"{"summary":"Notice"}"#,
            ContentKind::Calendar {
                start_time_ms: None,
                end_time_ms: None,
            },
            "Notice",
        ),
        (
            "todo",
            r#"{"summary":{"title":"Task","content":[]},"due_time":"123"}"#,
            ContentKind::Todo {
                due_time_ms: Some(123),
            },
            "Task",
        ),
        (
            "location",
            r#"{"name":"Park","latitude":"0","longitude":-5}"#,
            ContentKind::Location {
                latitude: Some("0".into()),
                longitude: Some("-5".into()),
            },
            "Park",
        ),
        (
            "folder",
            r#"{"file_key":"private-key","file_name":"Archive"}"#,
            ContentKind::Folder {
                key: "private-key".into(),
                name: Some("Archive".into()),
            },
            "Archive",
        ),
        (
            "vote",
            r#"{"topic":"Pick","options":["A","B"]}"#,
            ContentKind::Vote,
            "Pick\nA\nB",
        ),
        (
            "system",
            r#"{"template":"{from_user} invited {to_chatters}","from_user":["A"],"to_chatters":["B","C"]}"#,
            ContentKind::System,
            "A invited B, C",
        ),
        (
            "system",
            r#"{"template":"{divider_text}","divider_text":{"text":"Default","i18n_text":{"en_us":"New","zh_cn":"新"}}}"#,
            ContentKind::System,
            "新",
        ),
    ] {
        let (event, rest) = same_received_message(kind, raw);
        let decoded = event.message.decode().unwrap();
        assert_eq!(decoded, rest.decode().unwrap(), "{kind}");
        assert_eq!(decoded.content().kind(), &expected);
        assert_eq!(decoded.content().text(), text);
        assert_eq!(decoded.content().attachments().count(), 0);
    }
}

#[test]
fn future_and_hidden_card_data_do_not_consume_a_nested_json_decode() {
    let raw = json!({"body":{"elements":[
        {"tag":"future","property":"private-future"},
        {"tag":"text","hidden":true,"property":"private-private"},
        {"tag":"form","property":{"visible":false,"elements":[{"tag":"at_all"}]}},
        {"tag":"text","content":"public"},
        {"tag":"at_all"},
        {"tag":"actions","actions":[{"tag":"button","text":"OK","value":"private"}]}
    ]}})
    .to_string();
    let options = DecodeOptions::default().max_nested_json(0);
    let decoded = DecodedContent::decode_with("interactive", &raw, &options).unwrap();
    assert_eq!(decoded.raw(), Some(raw.as_str()));
    assert_eq!(decoded.text(), "public\n@all\nOK");
    assert_eq!(decoded.mentions().count(), 1);
    assert!(matches!(decoded.parts().first(), Some(ContentPart::Unknown(tag)) if tag=="future"));
    let body = r#"{"body":{"visible":false,"elements":[{"tag":"text","text":"private"}]}}"#;
    assert_eq!(
        DecodedContent::decode("interactive", body).unwrap().text(),
        ""
    );
}

#[test]
fn repeated_references_and_sparse_tables_are_bounded_before_rendering() {
    let body = r#"{"text":"@_user_1 @_user_1 @_user_1"}"#;
    let (event, _) = same_received_message("text", body);
    let options = DecodeOptions::default()
        .max_text_bytes(0)
        .max_expanded_bytes(15);
    assert_eq!(
        event
            .message
            .decode_with(&options)
            .unwrap_err()
            .message_content_error(),
        Some(&MessageContentError::Limit(ContentLimit::ExpandedBytes))
    );
    let columns: Vec<_> = (0..100)
        .map(|i| json!({"name":format!("field{i}")}))
        .collect();
    let rows = vec![json!({}); 100];
    let table = json!({"elements":[{"tag":"table","columns":columns,"rows":rows}]}).to_string();
    let options = DecodeOptions::default().max_nodes(1000);
    assert_eq!(
        DecodedContent::decode_with("interactive", &table, &options)
            .unwrap_err()
            .message_content_error(),
        Some(&MessageContentError::Limit(ContentLimit::Nodes))
    );
}
