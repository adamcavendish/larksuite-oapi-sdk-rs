use std::sync::mpsc;

use larksuite_oapi_sdk_rs::event::{EventDispatcher, EventReq};
use larksuite_oapi_sdk_rs::events::vc::{
    P2VcMeetingLeftV1, P2VcMeetingParticipantMeetingEndedV1, P2VcMeetingRecordingReadyV1,
    P2VcMeetingStartedV1, P2VcNoteGeneratedV1, P2VcReserveConfigUpdatedV1, P2VcRoomCreatedV1,
    P2VcRoomLevelDeletedV1, P2VcRoomLevelUpdatedV1, P2VcRoomUpdatedV1,
};

#[test]
fn vc_bot_countdown_and_share_reason_round_trip() {
    use larksuite_oapi_sdk_rs::events::vc::P2VcBotMeetingActivityV1;

    let payload = serde_json::json!({"meeting_activity_items": [
        {"activity_event_type": "countdown_changed", "meeting":{"id":"meeting-1","host_user":{"id":{"open_id":"ou_host"}}}, "countdown_items": [{
            "action": "REMIND", "operator": {"id": {"open_id": "ou_operator", "user_id":"user-1", "union_id":"union-1"}, "user_name":"Operator", "user_type":1, "user_role":2},
            "end_time": "1789000000000", "event_time": "1788999940000",
            "need_play_audio_at_end": false, "reminders_before_end_in_second": [60, 30],
            "seq_id": "seq-1", "countdown_set_time": "1788999700000", "remain_minutes": 1
        }]},
        {"activity_event_type": "magic_share_started", "magic_share_started_items": [{
            "share_id": "share-1", "start_reason": "share_detected", "operator":{"id":{"open_id":"ou_operator"}}
        }]}
    ]});
    let event: P2VcBotMeetingActivityV1 = serde_json::from_value(payload.clone()).unwrap();
    let items = event.meeting_activity_items.as_ref().unwrap();
    let countdown = &items[0].countdown_items.as_ref().unwrap()[0];
    assert_eq!(countdown.action.as_deref(), Some("REMIND"));
    assert_eq!(countdown.need_play_audio_at_end, Some(false));
    assert_eq!(countdown.remain_minutes, Some(1));
    assert_eq!(
        countdown
            .operator
            .as_ref()
            .unwrap()
            .structured_id
            .as_ref()
            .unwrap()
            .open_id()
            .map(|id| id.as_str()),
        Some("ou_operator")
    );
    assert_eq!(
        items[1].magic_share_started_items.as_ref().unwrap()[0]
            .start_reason
            .as_deref(),
        Some("share_detected")
    );
    assert_eq!(serde_json::to_value(&event).unwrap(), payload);
}

#[test]
fn vc_bot_user_ids_preserve_both_wire_shapes_without_ambiguity() {
    use larksuite_oapi_sdk_rs::events::vc::MeetingAgentEventUser;
    for payload in [
        serde_json::json!({}),
        serde_json::json!({"id":"ou_legacy"}),
        serde_json::json!({"id":{"open_id":"ou_new","user_id":"user-1","union_id":"union-1"}}),
    ] {
        let user: MeetingAgentEventUser = serde_json::from_value(payload.clone()).unwrap();
        assert_eq!(user.id.as_deref(), payload["id"].as_str());
        assert_eq!(user.structured_id.is_some(), payload["id"].is_object());
        assert_eq!(serde_json::to_value(&user).unwrap(), payload);
    }
    let mut user: MeetingAgentEventUser =
        serde_json::from_value(serde_json::json!({"id":{"open_id":"ou_new"}})).unwrap();
    user.id = Some("ambiguous".into());
    assert!(serde_json::to_value(user).is_err());
    let user: MeetingAgentEventUser =
        serde_json::from_value(serde_json::json!({"id":null})).unwrap();
    assert!(user.id.is_none() && user.structured_id.is_none());
    assert!(serde_json::from_value::<MeetingAgentEventUser>(serde_json::json!({"id":42})).is_err());
}

#[test]
fn vc_bot_old_payloads_do_not_invent_new_fields() {
    use larksuite_oapi_sdk_rs::events::vc::{CountdownItem, P2VcBotMeetingActivityV1};

    let payload = serde_json::json!({"meeting_activity_items": [{
        "activity_event_type": "magic_share_started", "magic_share_started_items": [{"share_id": "old"}]
    }]});
    let event: P2VcBotMeetingActivityV1 = serde_json::from_value(payload.clone()).unwrap();
    let item = &event.meeting_activity_items.as_ref().unwrap()[0];
    assert!(item.countdown_items.is_none());
    assert!(
        item.magic_share_started_items.as_ref().unwrap()[0]
            .start_reason
            .is_none()
    );
    assert_eq!(serde_json::to_value(event).unwrap(), payload);
    let countdown: CountdownItem = serde_json::from_value(serde_json::json!({
        "action": "ENDED", "operator": null, "reminders_before_end_in_second": []
    }))
    .unwrap();
    assert!(countdown.operator.is_none());
    assert_eq!(countdown.reminders_before_end_in_second, Some(vec![]));
}

#[test]
fn vc_meeting_events_have_typed_meeting_and_operator() {
    let event: P2VcMeetingStartedV1 = serde_json::from_value(serde_json::json!({
        "meeting": {
            "id": "meet_1",
            "topic": "Weekly Sync",
            "meeting_no": "123456789",
            "host_user": {
                "id": { "open_id": "ou_host", "user_id": "host_user" },
                "user_role": 1,
                "user_type": 1
            },
            "owner": {
                "id": { "union_id": "on_owner" }
            },
            "security_setting": {
                "security_level": 2,
                "user_ids": [{ "open_id": "ou_allowed" }]
            }
        },
        "operator": {
            "id": { "open_id": "ou_operator" },
            "user_role": 2
        }
    }))
    .unwrap();

    let meeting = event.meeting.as_ref().unwrap();
    assert_eq!(meeting.id.as_deref(), Some("meet_1"));
    assert_eq!(
        meeting
            .host_user
            .as_ref()
            .unwrap()
            .open_id()
            .map(|id| id.as_str()),
        Some("ou_host")
    );
    assert_eq!(
        meeting
            .owner
            .as_ref()
            .unwrap()
            .union_id()
            .map(|id| id.as_str()),
        Some("on_owner")
    );
    assert_eq!(
        meeting
            .security_setting
            .as_ref()
            .unwrap()
            .user_ids
            .as_ref()
            .unwrap()[0]
            .open_id()
            .map(|id| id.as_str()),
        Some("ou_allowed")
    );
    assert_eq!(
        event
            .operator
            .as_ref()
            .unwrap()
            .open_id()
            .map(|id| id.as_str()),
        Some("ou_operator")
    );
}

#[test]
fn vc_meeting_left_adds_leave_reason_and_leave_user() {
    let event: P2VcMeetingLeftV1 = serde_json::from_value(serde_json::json!({
        "meeting": { "id": "meet_1" },
        "operator": { "id": { "open_id": "ou_operator" } },
        "leave_reason": 3,
        "leave_user": { "id": { "open_id": "ou_left" } }
    }))
    .unwrap();

    assert_eq!(event.leave_reason, Some(3));
    assert_eq!(
        event
            .leave_user
            .as_ref()
            .unwrap()
            .open_id()
            .map(|id| id.as_str()),
        Some("ou_left")
    );
}

#[test]
fn vc_participant_and_recording_events_match_go_shape() {
    let participant: P2VcMeetingParticipantMeetingEndedV1 =
        serde_json::from_value(serde_json::json!({
            "meeting": { "id": "meet_1" },
            "operator": { "id": { "open_id": "ou_operator" } },
            "subscriber_ids": [{ "open_id": "ou_sub" }]
        }))
        .unwrap();
    assert_eq!(
        participant.subscriber_ids.as_ref().unwrap()[0]
            .open_id()
            .map(|id| id.as_str()),
        Some("ou_sub")
    );

    let recording: P2VcMeetingRecordingReadyV1 = serde_json::from_value(serde_json::json!({
        "meeting": { "id": "meet_1" },
        "url": "https://example.test/recording",
        "duration": "120000"
    }))
    .unwrap();
    assert_eq!(
        recording.url.as_deref(),
        Some("https://example.test/recording")
    );
    assert_eq!(recording.duration.as_deref(), Some("120000"));
}

#[test]
fn vc_room_events_have_typed_room_payloads() {
    let created: P2VcRoomCreatedV1 = serde_json::from_value(serde_json::json!({
        "room": {
            "room_id": "room_1",
            "name": "Board Room",
            "capacity": 8,
            "room_status": {
                "status": true,
                "contact_ids": [{ "open_id": "ou_contact" }],
                "disable_notice": false
            },
            "device": [{ "name": "Display" }]
        }
    }))
    .unwrap();
    let room = created.room.as_ref().unwrap();
    assert_eq!(room.room_id.as_deref(), Some("room_1"));
    assert_eq!(room.room_status.as_ref().unwrap().status, Some(true));
    assert_eq!(
        room.room_status
            .as_ref()
            .unwrap()
            .contact_ids
            .as_ref()
            .unwrap()[0]
            .open_id()
            .map(|id| id.as_str()),
        Some("ou_contact")
    );

    let updated: P2VcRoomUpdatedV1 = serde_json::from_value(serde_json::json!({
        "room": { "room_id": "room_2", "name": "Updated" },
        "old_room": { "room_id": "ignored_by_current_go_shape" }
    }))
    .unwrap();
    assert_eq!(
        updated.room.as_ref().unwrap().name.as_deref(),
        Some("Updated")
    );
}

#[test]
fn vc_room_level_events_match_go_shape() {
    let updated: P2VcRoomLevelUpdatedV1 = serde_json::from_value(serde_json::json!({
        "room_level": {
            "room_level_id": "level_1",
            "name": "Floor 1",
            "parent_id": "root",
            "path": ["root", "level_1"],
            "has_child": true,
            "custom_group_id": "cg_1"
        }
    }))
    .unwrap();
    let room_level = updated.room_level.as_ref().unwrap();
    assert_eq!(room_level.room_level_id.as_deref(), Some("level_1"));
    assert_eq!(room_level.has_child, Some(true));

    let deleted: P2VcRoomLevelDeletedV1 = serde_json::from_value(serde_json::json!({
        "room_level_id": "level_1",
        "delete_child": true
    }))
    .unwrap();
    assert_eq!(deleted.room_level_id.as_deref(), Some("level_1"));
    assert_eq!(deleted.delete_child, Some(true));
}

#[test]
fn vc_reserve_config_updated_is_typed() {
    let event: P2VcReserveConfigUpdatedV1 = serde_json::from_value(serde_json::json!({
        "scope_id": "room_1",
        "scope_type": 2,
        "approve_config": {
            "approval_switch": 1,
            "meeting_duration": 1.5,
            "approvers": [{ "user_id": { "open_id": "ou_approver" } }]
        },
        "time_config": {
            "if_cover_child_scope": true,
            "time_switch": 1,
            "days_in_advance": 30
        },
        "reserve_scope_config": {
            "allow_all_users": 0,
            "allow_users": [{ "user_id": { "open_id": "ou_allowed" } }],
            "allow_depts": [{ "department_id": "od_1", "department_name": "Engineering" }]
        }
    }))
    .unwrap();

    assert_eq!(event.scope_id.as_deref(), Some("room_1"));
    assert_eq!(
        event.approve_config.as_ref().unwrap().meeting_duration,
        Some(1.5)
    );
    assert_eq!(
        event
            .approve_config
            .as_ref()
            .unwrap()
            .approvers
            .as_ref()
            .unwrap()[0]
            .user_id
            .as_ref()
            .unwrap()
            .open_id()
            .map(|id| id.as_str()),
        Some("ou_approver")
    );
    assert_eq!(
        event.time_config.as_ref().unwrap().days_in_advance,
        Some(30)
    );
    assert_eq!(
        event
            .reserve_scope_config
            .as_ref()
            .unwrap()
            .allow_depts
            .as_ref()
            .unwrap()[0]
            .department_name
            .as_deref(),
        Some("Engineering")
    );
}

#[test]
fn vc_event_structs_accept_empty_and_null_payloads() {
    let started: P2VcMeetingStartedV1 = serde_json::from_value(serde_json::json!({})).unwrap();
    assert!(started.meeting.is_none());

    let room: P2VcRoomCreatedV1 = serde_json::from_value(serde_json::json!({
        "room": null
    }))
    .unwrap();
    assert!(room.room.is_none());
}

#[test]
fn vc_note_generated_event_is_typed() {
    let event: P2VcNoteGeneratedV1 = serde_json::from_value(serde_json::json!({
        "event": {
            "note_id": "note_1",
            "subscriber_ids": [{ "open_id": "ou_subscriber" }]
        }
    }))
    .unwrap();
    let data = event.event.as_ref().unwrap();
    assert_eq!(data.note_id.as_deref(), Some("note_1"));
    assert_eq!(
        data.subscriber_ids.as_ref().unwrap()[0]
            .open_id()
            .map(|id| id.as_str()),
        Some("ou_subscriber")
    );

    let empty: P2VcNoteGeneratedV1 = serde_json::from_value(serde_json::json!({})).unwrap();
    assert!(empty.event.is_none());
}

async fn dispatch(dispatcher: &EventDispatcher, key: &str, event: serde_json::Value) {
    let body = serde_json::json!({
        "schema": "2.0",
        "header": {"event_id": "event-1", "event_type": key, "create_time": "1608725989000"},
        "event": event
    });
    let response = dispatcher
        .handle(EventReq {
            headers: Default::default(),
            body: serde_json::to_vec(&body).unwrap(),
            request_uri: "/events".into(),
        })
        .await;
    assert_eq!(response.status_code, 200, "{key}");
}

#[tokio::test]
async fn note_generated_delivers_the_note_and_subscribers_from_the_event_body() {
    let (tx, rx) = mpsc::channel();
    let dispatcher = EventDispatcher::new("", "").on_p2_vc_note_generated_v1(move |note| {
        tx.send(note.event).unwrap();
        async { Ok(()) }
    });
    dispatch(
        &dispatcher,
        "vc.note.generated_v1",
        serde_json::json!({
            "note_id": "note-1", "subscriber_ids": [{"open_id": "ou_subscriber"}]
        }),
    )
    .await;
    let data = rx.try_recv().unwrap().expect("dispatched note data");
    assert_eq!(data.note_id.as_deref(), Some("note-1"));
    assert_eq!(
        data.subscriber_ids.unwrap()[0]
            .open_id()
            .map(|id| id.as_str()),
        Some("ou_subscriber")
    );
}

#[tokio::test]
async fn participant_events_and_minutes_use_distinct_handlers() {
    let (tx, rx) = mpsc::channel();
    let started = tx.clone();
    let joined = tx.clone();
    let ended = tx.clone();
    let dispatcher = EventDispatcher::new("", "")
        .on_p2_vc_meeting_participant_meeting_started_v1(move |event| {
            started
                .send(("started", event.meeting.unwrap().id))
                .unwrap();
            async { Ok(()) }
        })
        .on_p2_vc_meeting_participant_meeting_joined_v1(move |event| {
            joined
                .send(("joined", event.meeting.unwrap().calendar_event_id))
                .unwrap();
            async { Ok(()) }
        })
        .on_p2_vc_meeting_participant_meeting_ended_v1(move |event| {
            ended
                .send(("ended", event.meeting.unwrap().end_time))
                .unwrap();
            async { Ok(()) }
        })
        .on_p2_minutes_minute_generated_v1(move |event| {
            tx.send(("generated", event.minute_token)).unwrap();
            async { Ok(()) }
        });
    for (key, expected) in [
        (
            "vc.meeting.participant_meeting_started_v1",
            ("started", "meeting-id"),
        ),
        (
            "vc.meeting.participant_meeting_joined_v1",
            ("joined", "calendar-id"),
        ),
        (
            "vc.meeting.participant_meeting_ended_v1",
            ("ended", "1608883899"),
        ),
    ] {
        dispatch(
            &dispatcher,
            key,
            serde_json::json!({"meeting": {
                "id": "meeting-id", "calendar_event_id": "calendar-id", "end_time": "1608883899"
            }}),
        )
        .await;
        let (handler, value) = rx.try_recv().unwrap();
        assert_eq!((handler, value.unwrap().as_str()), expected);
    }
    dispatch(
        &dispatcher,
        "minutes.minute.generated_v1",
        serde_json::json!({"minute_token": "minute-1"}),
    )
    .await;
    assert_eq!(
        rx.try_recv().unwrap(),
        ("generated", Some("minute-1".into()))
    );
}

#[tokio::test]
async fn device_recordings_preserve_the_session_and_redact_transcript_debug_output() {
    let (tx, rx) = mpsc::channel();
    let start = tx.clone();
    let (batches, received) = mpsc::channel();
    let dispatcher = EventDispatcher::new("", "")
        .on_p2_vc_recording_recording_started_v1(move |event| {
            start.send(("started", event)).unwrap();
            async { Ok(()) }
        })
        .on_p2_vc_recording_recording_ended_v1(move |event| {
            tx.send(("ended", event)).unwrap();
            async { Ok(()) }
        })
        .on_p2_vc_recording_recording_transcript_generated_v1(move |event| {
            batches.send(event).unwrap();
            async { Ok(()) }
        });
    for (key, expected) in [
        ("vc.recording.recording_started_v1", "started"),
        ("vc.recording.recording_ended_v1", "ended"),
    ] {
        dispatch(
            &dispatcher,
            key,
            serde_json::json!({"source":"recording_bean","unique_key":"private-key"}),
        )
        .await;
        let (handler, session) = rx.try_recv().unwrap();
        assert_eq!(handler, expected);
        assert_eq!(session.unique_key.as_deref(), Some("private-key"));
        assert_eq!(session.source.as_deref(), Some("recording_bean"));
    }
    dispatch(
        &dispatcher,
        "vc.recording.recording_transcript_generated_v1",
        serde_json::json!({
            "source": "recording_bean", "unique_key": "private-key",
            "transcript_items": [{
                "speaker": {"id": {"open_id":"private-id"}, "user_name":"private-name"},
                "text": "private-text", "language":"en_us", "sentence_id":"private-sentence",
                "start_time_ms":"1761782399000", "end_time_ms":1761782400000_i64
            }, {"start_time_ms":null}]
        }),
    )
    .await;
    let batch = received.try_recv().unwrap();
    assert!(!format!("{batch:?}").contains("private-"));
    assert_eq!(batch.session.unique_key.as_deref(), Some("private-key"));
    let items = batch.transcript_items.unwrap();
    assert_eq!(items.len(), 2);
    let first = &items[0];
    let speaker = first.speaker.as_ref().unwrap();
    assert_eq!(speaker.user_name.as_deref(), Some("private-name"));
    assert_eq!(
        speaker
            .structured_id
            .as_ref()
            .unwrap()
            .open_id()
            .map(|id| id.as_str()),
        Some("private-id")
    );
    assert_eq!(first.text.as_deref(), Some("private-text"));
    assert_eq!(first.sentence_id.as_deref(), Some("private-sentence"));
    assert_eq!(first.start_time_ms.as_deref(), Some("1761782399000"));
    assert_eq!(first.end_time_ms.as_deref(), Some("1761782400000"));
    assert!(items[1].start_time_ms.is_none());
    assert!(items[1].end_time_ms.is_none());
}
