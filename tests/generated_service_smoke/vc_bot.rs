use super::prelude::*;
use larksuite_oapi_sdk_rs::service::vc::v1::{ListBotEventQuery, UserActiveMeetingBotQuery};

#[tokio::test]
async fn vc_countdown_and_search_credentials_contract() {
    use larksuite_oapi_sdk_rs::service::go_compatibility::GoCompatibilityEndpoint;

    let ok = http_response(200, r#"{"code":0,"msg":"ok","data":{"items":[]}}"#);
    let denied = http_response(200, r#"{"code":99991672,"msg":"permission denied"}"#);
    let (addr, _handle, requests) =
        mock_server_with_requests(vec![ok.clone(), ok.clone(), ok.clone(), ok, denied]).await;
    let client = client_for(addr);
    let mut bodies = Vec::new();
    for (user, token) in [(true, "user-token"), (false, "tenant-token")] {
        let option = if user {
            RequestOption {
                user_access_token: Some(token.into()),
                ..Default::default()
            }
        } else {
            RequestOption {
                tenant_access_token: Some(token.into()),
                ..Default::default()
            }
        };
        let mut body = serde_json::json!({"meeting_id":"1234567890123456789", "action":"set", "duration":"5", "reminder_before_end":"1"});
        if !user {
            body["need_play_audio_at_end"] = serde_json::json!(false);
        }
        assert!(
            client
                .vc()
                .bot
                .countdown(&body, &option)
                .await
                .unwrap()
                .success()
        );
        bodies.push(body);
        let search_body =
            json_value!({"query":"Weekly", "meeting_filter":{"organizer_ids":["ou_organizer"]}});
        let response = client
            .go_compatibility()
            .request_json(
                GoCompatibilityEndpoint::PostVcV1MeetingsSearch,
                std::iter::empty::<(&str, &str)>(),
                [("page_size", "10"), ("page_token", "next page")],
                Some(&search_body),
                &option,
            )
            .await
            .unwrap();
        assert!(response.success());
        assert_eq!(response.data.unwrap()["items"], serde_json::json!([]));
        bodies.push(serde_json::to_value(search_body).unwrap());
    }
    let denied = client
        .vc()
        .bot
        .countdown(
            json_value!({"meeting_id":"1234567890123456789", "action":"close_window"}),
            &RequestOption {
                user_access_token: Some("user-token".into()),
                ..Default::default()
            },
        )
        .await
        .unwrap_err();
    assert!(
        matches!(denied, larksuite_oapi_sdk_rs::LarkError::Api(error) if error.code == 99991672)
    );

    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 5);
    for (index, request) in requests.iter().enumerate() {
        let (headers, body) = request.split_once("\r\n\r\n").unwrap();
        let target = if index == 1 || index == 3 {
            "POST /open-apis/vc/v1/meetings/search?page_size=10&page_token=next+page HTTP/1.1"
        } else {
            "POST /open-apis/vc/v1/bots/countdown HTTP/1.1"
        };
        assert_eq!(headers.lines().next(), Some(target));
        let token = if index == 2 || index == 3 {
            "tenant-token"
        } else {
            "user-token"
        };
        assert!(
            headers
                .lines()
                .any(|line| line == format!("authorization: Bearer {token}"))
        );
        let actual: serde_json::Value = serde_json::from_str(body).unwrap();
        if index < 4 {
            assert_eq!(actual, bodies[index]);
        } else {
            assert_eq!(
                actual,
                serde_json::json!({"meeting_id":"1234567890123456789", "action":"close_window"})
            );
        }
    }
}

#[tokio::test]
async fn vc_bot_contract_smoke() {
    let body = r#"{"code":0,"msg":"ok","data":{}}"#;
    let (addr, _handle, requests) =
        mock_server_with_requests(vec![http_response(200, body); 5]).await;
    let client = client_for(addr);
    let option = RequestOption {
        user_access_token: Some("user-token".to_owned()),
        ..RequestOption::default()
    };

    client
        .vc()
        .bot
        .events(
            &ListBotEventQuery::new()
                .meeting_id("meeting id")
                .page(PageQuery::new().page_size(10)),
            &option,
        )
        .await
        .unwrap();
    client
        .vc()
        .bot
        .join(
            json_value!({"join_type":1,"join_identify":{"meeting_no":"123456789"}}),
            &option,
        )
        .await
        .unwrap();
    client
        .vc()
        .bot
        .leave(json_value!({"meeting_id":"meeting id"}), &option)
        .await
        .unwrap();
    client.vc().bot.message(json_value!({"meeting_id":"meeting id","msg_type":"text","content":"hello","uuid":"message-1"}), &option).await.unwrap();
    client
        .vc()
        .bot
        .user_active_meeting(
            &UserActiveMeetingBotQuery::new()
                .user_id("ou_1")
                .user_id_type("open_id"),
            &option,
        )
        .await
        .unwrap();

    let request = requests.lock().unwrap().join("\n");
    for needle in [
        "GET /open-apis/vc/v1/bots/events?meeting_id=meeting+id&page_size=10 ",
        "POST /open-apis/vc/v1/bots/join ",
        "POST /open-apis/vc/v1/bots/leave ",
        "POST /open-apis/vc/v1/bots/message ",
        "GET /open-apis/vc/v1/bots/user_active_meeting?user_id=ou_1&user_id_type=open_id ",
        "authorization: Bearer user-token",
        r#""uuid":"message-1""#,
    ] {
        assert!(request.contains(needle), "missing {needle}:\n{request}");
    }
}

#[tokio::test]
async fn countdown_once_does_not_replay_timeouts_redirects_or_token_errors() {
    use larksuite_oapi_sdk_rs::LarkError;
    let body =
        serde_json::json!({"meeting_id":"1234567890123456789","action":"prolong","duration":"5"});
    let option = RequestOption {
        tenant_access_token: Some("tenant-token".into()),
        ..Default::default()
    };
    let ok = http_response(200, r#"{"code":0,"data":{}}"#);
    for (status, response) in [
        (504, http_response(504, "gateway timeout")),
        (
            307,
            http_response_with_headers(307, "Location: /redirected\r\n", ""),
        ),
        (
            401,
            http_response(401, r#"{"code":99991663,"msg":"invalid token"}"#),
        ),
    ] {
        let (addr, _server, requests) = mock_server_with_requests(vec![response, ok.clone()]).await;
        let client = client_for(addr);
        let error = client
            .vc()
            .bot
            .countdown_once(&body, &option)
            .await
            .unwrap_err();
        if status == 504 {
            assert!(matches!(error, LarkError::ServerTimeout(_)));
        } else if status == 401 {
            assert!(matches!(error, LarkError::Api(error) if error.code == 99991663));
        } else {
            assert!(
                matches!(error, LarkError::Http(aioduct::Error::Status(code)) if code.as_u16() == status),
                "{error:?}"
            );
        }
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 1);
        assert!(requests[0].starts_with("POST /open-apis/vc/v1/bots/countdown HTTP/1.1"));
        assert!(requests[0].contains("authorization: Bearer tenant-token"));
    }

    let (addr, _server, requests) =
        mock_server_with_requests(vec![http_response(504, "gateway timeout"), ok]).await;
    let client = client_for(addr);
    assert!(
        client
            .vc()
            .bot
            .countdown(&body, &option)
            .await
            .unwrap()
            .success()
    );
    assert_eq!(requests.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn countdown_methods_share_the_request_and_response_contract() {
    let ok = http_response(200, r#"{"code":0,"data":{"result":"accepted"}}"#);
    let denied = http_response(200, r#"{"code":99991672,"msg":"permission denied"}"#);
    let (addr, _server, requests) =
        mock_server_with_requests(vec![ok.clone(), ok, denied.clone(), denied]).await;
    let client = client_for(addr);
    let body = serde_json::json!({"meeting_id":"1234567890123456789","action":"set","duration":"5","need_play_audio_at_end":false});
    let option = RequestOption {
        user_access_token: Some("user-token".into()),
        ..Default::default()
    };
    let bot = &client.vc().bot;
    for (once, success) in [(false, true), (true, true), (false, false), (true, false)] {
        let result = if once {
            bot.countdown_once(&body, &option).await
        } else {
            bot.countdown(&body, &option).await
        };
        let requests = requests.lock().unwrap();
        let (headers, payload) = requests.last().unwrap().split_once("\r\n\r\n").unwrap();
        assert_eq!(
            headers.lines().next(),
            Some("POST /open-apis/vc/v1/bots/countdown HTTP/1.1")
        );
        assert!(headers.contains("authorization: Bearer user-token"));
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(payload).unwrap(),
            body
        );
        if success {
            assert_eq!(
                result.unwrap().data.unwrap()["result"],
                serde_json::json!("accepted")
            );
        } else {
            assert!(
                matches!(result, Err(larksuite_oapi_sdk_rs::LarkError::Api(error)) if error.code == 99991672)
            );
        }
    }
    assert_eq!(requests.lock().unwrap().len(), 4);
}
