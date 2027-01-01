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
            assert!(matches!(
                error,
                LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status {
                    status: 504,
                    ..
                })
            ));
        } else if status == 401 {
            assert!(matches!(error, LarkError::Api(error) if error.code == 99991663));
        } else {
            assert!(
                matches!(error, LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status {status: code, ..}) if code == status),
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

mod controls {
    use std::sync::Mutex;

    use larksuite_oapi_sdk_rs::req::RequestOption;
    use larksuite_oapi_sdk_rs::service::vc::v1::BotInvite;
    use larksuite_oapi_sdk_rs::{
        AccessTokenType, ApiReq, JsonValue, LarkClient, LarkError, ReqBody,
    };
    use serde_json::json;
    use tracing_subscriber::fmt::MakeWriter;

    use crate::common::{
        check, http_response, http_response_with_headers, mock_server_with_requests, success,
    };
    use crate::harness::client_for;

    const ID: &str = "7628568141510692381";
    const INVITE: &str = "POST /open-apis/vc/v1/bots/invite?user_id_type=open_id";
    const END: &str = "POST /open-apis/vc/v1/bots/end";

    fn tenant() -> RequestOption {
        RequestOption {
            tenant_access_token: Some("tenant-token".into()),
            ..Default::default()
        }
    }

    #[tokio::test]
    async fn selected_invites_preserve_order_and_partial_failures() {
        let (addr, _server, requests) = mock_server_with_requests(vec![
            success(json!({
                "invited_count": 1,
                "failed_count": 1,
                "has_more": false,
                "invite_results": [
                    {"id": "ou_c", "status": 2},
                    {"id": "ou_b", "status": 1},
                    {"id": "ou_a", "status": 42}
                ]
            })),
            success(json!({})),
        ])
        .await;
        let client = client_for(addr);
        let bot = &client.vc().bot;
        let ids = [" ou_b ", "", "ou_a", "ou_b", "ou_c"];
        let data = bot
            .invite(&format!(" {ID} "), BotInvite::Selected(&ids), &tenant())
            .await
            .unwrap()
            .data
            .unwrap();
        assert_eq!((data.invited_count, data.failed_count), (Some(1), Some(1)));
        assert_eq!(data.has_more, Some(false));
        let results = data.invite_results.unwrap();
        assert_eq!(
            results
                .iter()
                .map(|r| (r.id.as_deref(), r.status))
                .collect::<Vec<_>>(),
            [
                (Some("ou_c"), Some(2)),
                (Some("ou_b"), Some(1)),
                (Some("ou_a"), Some(42))
            ]
        );
        let end = bot.end(&format!(" {ID} "), &tenant()).await.unwrap();
        assert_eq!(end.data.unwrap(), JsonValue::from(json!({})));
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 2);
        check(
            &requests[0],
            INVITE,
            "tenant-token",
            Some(json!({
                "meeting_id": ID,
                "invite_type": 2,
                "invitees": [
                    {"id": "ou_b", "user_type": 1},
                    {"id": "ou_a", "user_type": 1},
                    {"id": "ou_c", "user_type": 1}
                ]
            })),
        );
        check(
            &requests[1],
            END,
            "tenant-token",
            Some(json!({"meeting_id":ID})),
        );
    }

    #[tokio::test]
    async fn suggested_invites_stop_at_truncation_and_reuse_managed_identity_for_end() {
        let (addr, _server, requests) = mock_server_with_requests(vec![
            http_response(
                200,
                r#"{"code":0,"tenant_access_token":"managed","expire":7200}"#,
            ),
            success(json!({"invited_count":200,"has_more":true})),
            http_response(200, r#"{"code":0}"#),
        ])
        .await;
        let client = LarkClient::builder("vc-app", "secret")
            .base_url(format!("http://{addr}"))
            .build()
            .unwrap();
        let bot = &client.vc().bot;
        let option = RequestOption::default();
        let data = bot
            .invite(ID, BotInvite::AllSuggested, &option)
            .await
            .unwrap()
            .data
            .unwrap();
        assert_eq!(data.has_more, Some(true));
        assert_eq!(data.invited_count, Some(200));
        assert!(data.invite_results.is_none() && data.failed_count.is_none());
        assert!(bot.end(ID, &option).await.unwrap().data.is_none());
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 3);
        assert!(requests[0].starts_with("POST /open-apis/auth/v3/tenant_access_token/internal "));
        check(
            &requests[1],
            INVITE,
            "managed",
            Some(json!({"meeting_id":ID,"invite_type":1})),
        );
        check(&requests[2], END, "managed", Some(json!({"meeting_id":ID})));
    }

    #[tokio::test]
    async fn selected_limit_counts_distinct_ids_and_never_falls_back_to_suggested() {
        let (addr, _server, requests) = mock_server_with_requests(vec![
            success(json!({"invite_results":[]})),
            http_response(200, r#"{"code":0}"#),
        ])
        .await;
        let client = client_for(addr);
        let bot = &client.vc().bot;
        let users: Vec<_> = (0..201).map(|i| format!("ou_{i}")).collect();
        let mut ids: Vec<_> = users.iter().map(String::as_str).collect();
        for invalid in [
            &ids[..],
            &[],
            &[" "],
            &["ou_a", "on_user"],
            &["ou_"],
            &["ou_a,ou_b"],
            &["ou_a b"],
        ] {
            assert!(matches!(
                bot.invite(ID, BotInvite::Selected(invalid), &tenant())
                    .await,
                Err(LarkError::IllegalParam(_))
            ));
        }
        assert!(requests.lock().unwrap().is_empty());
        ids[200] = " ou_0 ";
        let data = bot
            .invite(ID, BotInvite::Selected(&ids), &tenant())
            .await
            .unwrap()
            .data
            .unwrap();
        assert!(data.invite_results.unwrap().is_empty());
        assert!(data.has_more.is_none());
        assert!(
            bot.invite("69999999", BotInvite::AllSuggested, &tenant())
                .await
                .unwrap()
                .data
                .is_none()
        );
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 2);
        let invitees: Vec<_> = ids[..200]
            .iter()
            .map(|id| json!({"id":id,"user_type":1}))
            .collect();
        check(
            &requests[0],
            INVITE,
            "tenant-token",
            Some(json!({"meeting_id":ID,"invite_type":2,"invitees":invitees})),
        );
    }

    async fn control_errors(
        client: &LarkClient,
        id: &str,
        option: &RequestOption,
    ) -> [LarkError; 2] {
        let bot = &client.vc().bot;
        [
            bot.invite(id, BotInvite::AllSuggested, option)
                .await
                .unwrap_err(),
            bot.end(id, option).await.unwrap_err(),
        ]
    }

    #[tokio::test]
    async fn invalid_meeting_ids_and_credentials_fail_before_io() {
        let (addr, _server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
        let client = client_for(addr);
        for invalid in [" ", "0", "-1", " 123456789 ", "12a", "9223372036854775808"] {
            for error in control_errors(&client, invalid, &tenant()).await {
                assert!(matches!(error, LarkError::IllegalParam(_)));
            }
        }
        let mut headers = http::HeaderMap::new();
        headers.insert("Authorization", "Bearer other".parse().unwrap());
        let managed = LarkClient::builder("app", "secret")
            .base_url(format!("http://{addr}"))
            .build()
            .unwrap();
        let overridden = LarkClient::builder("app", "secret")
            .base_url(format!("http://{addr}"))
            .default_headers(headers.clone())
            .build()
            .unwrap();
        for (client, option) in [
            (&client, RequestOption::default()),
            (
                &managed,
                RequestOption {
                    user_access_token: Some("user".into()),
                    ..Default::default()
                },
            ),
            (
                &managed,
                RequestOption {
                    app_access_token: Some("app".into()),
                    ..Default::default()
                },
            ),
            (
                &managed,
                RequestOption {
                    tenant_access_token: Some(" ".into()),
                    ..Default::default()
                },
            ),
            (
                &client,
                RequestOption {
                    user_access_token: Some("user".into()),
                    ..tenant()
                },
            ),
            (
                &client,
                RequestOption {
                    headers: Some(headers),
                    ..tenant()
                },
            ),
            (
                &client,
                RequestOption {
                    file_download: true,
                    ..tenant()
                },
            ),
            (&overridden, tenant()),
        ] {
            for error in control_errors(client, ID, &option).await {
                assert!(matches!(error, LarkError::IllegalParam(_)), "{error:?}");
            }
        }
        assert!(requests.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn writes_do_not_replay_redirects_timeouts_rate_limits_or_token_errors() {
        for (status, headers, body) in [
            (504, "", ""),
            (429, "", ""),
            (307, "Location: /redirected\r\n", ""),
            (
                200,
                "Content-Type: application/json\r\nX-Request-Id: safe-id\r\n",
                r#"{"code":99991663,"msg":"private-echo","data":false}"#,
            ),
        ] {
            let (addr, _server, requests) =
                mock_server_with_requests(vec![http_response_with_headers(status, headers, body)])
                    .await;
            let client = LarkClient::builder("app", "secret")
                .base_url(format!("http://{addr}"))
                .max_attempts(3)
                .build()
                .unwrap();
            for error in control_errors(&client, ID, &tenant()).await {
                assert!(!format!("{error} {error:?}").contains("private-"));
                match status {
                    504 => assert!(matches!(
                        error,
                        LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status {
                            status: 504,
                            ..
                        })
                    )),
                    429 => assert!(matches!(
                        error,
                        LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status {
                            status: 429,
                            ..
                        })
                    )),
                    307 => assert!(matches!(
                        error,
                        LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status {
                            status: 307,
                            ..
                        })
                    )),
                    _ => {
                        let LarkError::Api(e) = error else {
                            panic!("expected token rejection")
                        };
                        assert_eq!(e.code, 99991663);
                        assert_eq!(e.error.unwrap().log_id.as_deref(), Some("safe-id"));
                    }
                }
            }
            let requests = requests.lock().unwrap();
            assert_eq!(requests.len(), 2);
            assert!(requests[0].starts_with(INVITE) && requests[1].starts_with(END));
        }
    }

    #[tokio::test]
    async fn diagnostics_hide_meeting_and_participant_data_on_typed_and_raw_routes() {
        static LOGS: Mutex<Vec<u8>> = Mutex::new(Vec::new());
        let guard = tracing::subscriber::set_default(
            tracing_subscriber::fmt()
                .with_ansi(false)
                .with_max_level(tracing::Level::DEBUG)
                .with_writer(|| LOGS.make_writer())
                .finish(),
        );
        let (addr, _server, _) = mock_server_with_requests(vec![
            success(json!({"invite_results":[{"status":"private-invalid"}]})),
            http_response(403, r#"{"code":123,"msg":"private-echo"}"#),
        ])
        .await;
        let client = LarkClient::builder("app", "secret")
            .base_url(format!("http://{addr}"))
            .log_req_at_debug()
            .build()
            .unwrap();
        let bot = &client.vc().bot;
        let option = tenant();
        let error = bot
            .invite(ID, BotInvite::Selected(&["ou_private-user"]), &option)
            .await
            .unwrap_err();
        assert!(matches!(error, LarkError::Transport(_)));
        assert!(!format!("{error:?} {error}").contains("private-"));
        let error = bot.end(ID, &option).await.unwrap_err();
        assert!(!format!("{error:?} {error}").contains("private-"));
        for path in [
            "/gateway/open-apis/vc/v1/./bots/invite",
            "/gateway/open-apis/vc/v1/bots/private-path/%2e%2e/end/",
        ] {
            let mut raw = ApiReq::new(http::Method::POST, path);
            raw.body = Some(ReqBody::json(&json!({"meeting_id":"private-raw"})).unwrap());
            let error = client
                .raw_request_typed_with_token::<JsonValue>(raw, AccessTokenType::Tenant, &option)
                .await
                .unwrap_err();
            assert!(!format!("{error:?} {error}").contains("private-"));
        }
        drop(guard);
        let error = bot
            .leave(json!({"meeting_id":ID}), &option)
            .await
            .unwrap_err();
        assert!(matches!(error, LarkError::Api(e) if e.msg == "private-echo"));
        let captured = LOGS.lock().unwrap();
        let logs = String::from_utf8_lossy(&captured);
        assert_eq!(logs.matches("lark.request method=").count(), 4);
        assert!(logs.contains("/bots/invite") && logs.contains("/bots/end"));
        assert!(!logs.contains("private-") && !logs.contains(ID));
    }
}
