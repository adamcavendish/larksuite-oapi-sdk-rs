use larksuite_oapi_sdk_rs::service::calendar::{
    BatchFreeBusyReqBody, CheckRoomAvailabilityRequest, ExcludedEventTime, FindRoomsRequest,
    SuggestTimesRequest,
};

use super::{LarkClient, LarkError, RequestOption, client_for, json, tenant, user};
use crate::common::{check, mock_server_with_requests, success};

const START: &str = "2026-12-21T08:30:00+08:00";
const END: &str = "2026-12-21T09:30:00+08:00";
const ZONE: &str = "Asia/Shanghai";
const RULE: &str = "FREQ=WEEKLY;BYDAY=MO";

#[tokio::test]
async fn batch_freebusy_distinguishes_hidden_time_off_from_an_ordinary_event() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({
        "freebusy_lists":[{"user_id":"ou_a","freebusy_items":[
            {"is_timeoff":true},
            {"is_timeoff":false,"summary":"Review","event_id":"evt","rsvp_status":"accept"},
            {"start_time":START,"end_time":END}
        ]}]
    }))])
    .await;
    let body = BatchFreeBusyReqBody {
        user_ids: Some(vec!["ou_a".into()]),
        time_min: Some(START.into()),
        time_max: Some(END.into()),
        ..Default::default()
    };
    let data = client_for(addr)
        .calendar()
        .freebusy
        .batch(&body, Some("open_id"), &user())
        .await
        .unwrap()
        .data
        .unwrap();
    let intervals = data.freebusy_lists[0].freebusy_items.as_ref().unwrap();
    assert_eq!(intervals[0].is_timeoff, Some(true));
    assert_eq!(intervals[1].is_timeoff, Some(false));
    assert_eq!(intervals[1].summary.as_deref(), Some("Review"));
    assert_eq!(intervals[1].event_id.as_deref(), Some("evt"));
    assert_eq!(intervals[1].rsvp_status.as_deref(), Some("accept"));
    assert_eq!(intervals[2].is_timeoff, None);
    assert_eq!(
        json!(intervals[2]),
        json!({"start_time":START,"end_time":END})
    );
    check(
        &requests.lock().unwrap()[0],
        "POST /open-apis/calendar/v4/freebusy/batch?user_id_type=open_id",
        "user",
        Some(json!({"user_ids":["ou_a"],"time_min":START,"time_max":END})),
    );
    server.abort();
}

#[tokio::test]
async fn suggestion_and_room_search_preserve_offsets_filters_and_booking_deadlines() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({
            "suggestions":[{"event_start_time":START,"event_end_time":END,"recommend_reason":"All free"}],
            "ai_action_guidance":"Choose a room"
        })),
        success(json!({"available_rooms":[{
            "room_id":"omm_1","room_name":"Orchid","capacity":8,
            "reserve_until_time":"2026-12-20T00:00:00Z"
        }]})),
    ]).await;
    let client = client_for(addr);
    let freebusy = client.calendar().freebusy;
    let from = "2026-12-21T08:00:00+08:00";
    let to = "2026-12-21T17:00:00+08:00";
    let data = freebusy
        .suggest_times(
            &SuggestTimesRequest::new(from, to)
                .duration_minutes(60)
                .attendee_user_ids(&["ou_1", "ou_2"])
                .attendee_chat_ids(&["oc_1"])
                .event_rrule(RULE)
                .timezone(ZONE)
                .excluded_event_times(&[ExcludedEventTime::new(from, START)]),
            &user(),
        )
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(data.ai_action_guidance.as_deref(), Some("Choose a room"));
    let times = data.suggestions.unwrap();
    assert_eq!(times[0].recommend_reason.as_deref(), Some("All free"));
    let rooms = freebusy
        .find_rooms(
            &FindRoomsRequest::new(
                times[0].event_start_time.as_deref().unwrap(),
                times[0].event_end_time.as_deref().unwrap(),
            )
            .city("上海")
            .building("A")
            .floor("2")
            .room_name("Orchid")
            .min_capacity(6)
            .max_capacity(10)
            .timezone(ZONE)
            .event_rrule(RULE)
            .attendee_user_ids(&["ou_1"])
            .attendee_chat_ids(&["oc_1"]),
            &tenant(),
        )
        .await
        .unwrap()
        .data
        .unwrap()
        .available_rooms
        .unwrap();
    assert_eq!(rooms[0].room_id.as_deref(), Some("omm_1"));
    assert_eq!(rooms[0].capacity, Some(8));
    assert_eq!(
        rooms[0].reserve_until_time.as_deref(),
        Some("2026-12-20T00:00:00Z")
    );
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    check(
        &requests[0],
        "POST /open-apis/calendar/v4/freebusy/suggestion",
        "user",
        Some(json!({
            "search_start_time":from,"search_end_time":to,"duration_minutes":60,
            "attendee_user_ids":["ou_1","ou_2"],"attendee_chat_ids":["oc_1"],
            "event_rrule":RULE,"timezone":ZONE,
            "excluded_event_times":[{"event_start_time":from,"event_end_time":START}]
        })),
    );
    check(
        &requests[1],
        "POST /open-apis/calendar/v4/freebusy/room_find",
        "tenant",
        Some(json!({
            "event_start_time":START,"event_end_time":END,
            "city":"上海","building":"A","floor":"2","room_name":"Orchid",
            "min_capacity":6,"max_capacity":10,"timezone":ZONE,"event_rrule":RULE,
            "attendee_user_ids":["ou_1"],"attendee_chat_ids":["oc_1"]
        })),
    );
    server.abort();
}

#[tokio::test]
async fn room_check_preserves_approvals_requisitions_and_unknown_states_without_updating() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({
        "room_availabilitys":[
            {"room_id":"a","status":"available"},
            {"room_id":"b","status":"need_approval","room_approval_info":{
                "approval_mode":"over_duration","approval_duration_threshold":"3600"
            }},
            {"room_id":"c","status":"unavailable","unavailable_reason_type":"during_requisition",
             "room_requisition":{"start_time":START},"room_strategy":{"daily_start_time":"28800","timezone":ZONE}},
            {"room_id":"d","status":"future_status"}
        ]
    }))]).await;
    let client = client_for(addr);
    let ids = ["a", "b", "c", "d"];
    let rooms = client
        .calendar()
        .freebusy
        .check_room_availability(
            &CheckRoomAvailabilityRequest::new("primary", "evt", START, END, &ids)
                .start_timezone(ZONE)
                .event_rrule(RULE),
            &tenant(),
        )
        .await
        .unwrap()
        .data
        .unwrap()
        .room_availabilities
        .unwrap();
    assert_eq!(rooms.len(), 4);
    assert_eq!(rooms[0].status.as_deref(), Some("available"));
    assert_eq!(rooms[1].status.as_deref(), Some("need_approval"));
    let approval = rooms[1].room_approval_info.as_ref().unwrap();
    assert_eq!(approval.approval_mode.as_deref(), Some("over_duration"));
    assert_eq!(
        approval.approval_duration_threshold.as_deref(),
        Some("3600")
    );
    assert_eq!(
        rooms[2].unavailable_reason_type.as_deref(),
        Some("during_requisition")
    );
    let period = rooms[2].room_requisition.as_ref().unwrap();
    assert_eq!(period.start_time.as_deref(), Some(START));
    assert!(period.end_time.is_none());
    assert_eq!(
        rooms[2]
            .room_strategy
            .as_ref()
            .unwrap()
            .daily_start_time
            .as_deref(),
        Some("28800")
    );
    assert_eq!(rooms[3].status.as_deref(), Some("future_status"));
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    check(
        &requests[0],
        "POST /open-apis/calendar/v4/freebusy/room_availability_check",
        "tenant",
        Some(
            json!({"calendar_id":"primary","event_id":"evt","room_ids":ids,
            "start_time":START,"end_time":END,"start_timezone":ZONE,"event_rrule":RULE}),
        ),
    );
    server.abort();
}

#[tokio::test]
async fn minimal_queries_omit_optional_fields_and_preserve_empty_lists() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"suggestions":[]})),
        success(json!({"available_rooms":[]})),
        success(json!({"room_availabilitys":[]})),
    ])
    .await;
    let client = client_for(addr);
    let freebusy = client.calendar().freebusy;
    let times = freebusy
        .suggest_times(&SuggestTimesRequest::new(START, END), &tenant())
        .await
        .unwrap();
    let rooms = freebusy
        .find_rooms(&FindRoomsRequest::new(START, END), &user())
        .await
        .unwrap();
    let check_result = freebusy
        .check_room_availability(
            &CheckRoomAvailabilityRequest::new("cal", "event", START, END, &["room"]),
            &user(),
        )
        .await
        .unwrap();
    assert!(times.data.unwrap().suggestions.unwrap().is_empty());
    assert!(rooms.data.unwrap().available_rooms.unwrap().is_empty());
    assert!(
        check_result
            .data
            .unwrap()
            .room_availabilities
            .unwrap()
            .is_empty()
    );
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    check(
        &requests[0],
        "POST /open-apis/calendar/v4/freebusy/suggestion",
        "tenant",
        Some(json!({"search_start_time":START,"search_end_time":END})),
    );
    check(
        &requests[1],
        "POST /open-apis/calendar/v4/freebusy/room_find",
        "user",
        Some(json!({"event_start_time":START,"event_end_time":END})),
    );
    check(
        &requests[2],
        "POST /open-apis/calendar/v4/freebusy/room_availability_check",
        "user",
        Some(
            json!({"calendar_id":"cal","event_id":"event","room_ids":["room"],"start_time":START,"end_time":END}),
        ),
    );
    server.abort();
}

#[tokio::test]
async fn invalid_room_queries_and_missing_credentials_fail_locally() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .disable_token_cache()
        .build()
        .unwrap();
    let freebusy = client.calendar().freebusy;
    let missing = RequestOption::default();
    let times = SuggestTimesRequest::new(START, END);
    let rooms = FindRoomsRequest::new(START, END);
    let availability = CheckRoomAvailabilityRequest::new("cal", "evt", START, END, &["room"]);
    for error in [
        freebusy.suggest_times(&times, &missing).await.unwrap_err(),
        freebusy.find_rooms(&rooms, &missing).await.unwrap_err(),
        freebusy
            .check_room_availability(&availability, &missing)
            .await
            .unwrap_err(),
        freebusy
            .suggest_times(
                &times.excluded_event_times(&[ExcludedEventTime::new(" ", END)]),
                &user(),
            )
            .await
            .unwrap_err(),
        freebusy
            .find_rooms(&rooms.min_capacity(10).max_capacity(5), &user())
            .await
            .unwrap_err(),
        freebusy
            .check_room_availability(
                &CheckRoomAvailabilityRequest::new("cal", "evt", START, END, &[]),
                &tenant(),
            )
            .await
            .unwrap_err(),
        freebusy
            .check_room_availability(
                &CheckRoomAvailabilityRequest::new("cal", " ", START, END, &["room"]),
                &tenant(),
            )
            .await
            .unwrap_err(),
    ] {
        assert!(matches!(error, LarkError::IllegalParam(_)));
    }
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}
