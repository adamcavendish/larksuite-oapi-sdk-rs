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
    verify::<CardId>(&value);
    verify::<ElementId>("private_ID100");
    verify::<TemplateId>(&value);
    verify::<InstanceId>(&value);
    verify::<ImageKey>(&value);
    verify::<FileKey>(&value);
    verify::<ReactionId>(&value);
    assert_eq!(value.parse::<MessageId>().unwrap().into_string(), value);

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
