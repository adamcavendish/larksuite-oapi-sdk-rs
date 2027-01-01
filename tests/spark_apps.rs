mod common;

use std::collections::BTreeMap;

use common::{http_response, mock_server_with_requests};
use larksuite_oapi_sdk_rs::service::spark::v1::{ListAppQuery, SparkPageQuery};
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use serde_json::json;

fn client(addr: std::net::SocketAddr) -> LarkClient {
    LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .max_attempts(3)
        .build()
        .unwrap()
}

fn user_option() -> RequestOption {
    RequestOption {
        user_access_token: Some("apps-user".into()),
        ..Default::default()
    }
}

#[tokio::test]
async fn delete_preserves_recovery_states_and_encodes_the_target() {
    let data = [
        Some(json!({"in_trash": true, "future": {"state": "retained"}})),
        Some(json!({"in_trash": false})),
        Some(json!({"future": "no recovery indication"})),
        None,
    ];
    let (addr, handle, requests) = mock_server_with_requests(
        data.iter()
            .map(|data| match data {
                Some(data) => http_response(200, &json!({"code": 0, "data": data}).to_string()),
                None => http_response(200, r#"{"code":0}"#),
            })
            .collect(),
    )
    .await;
    let client = client(addr);

    for expected in &data {
        let response = client
            .spark()
            .app
            .delete(" app_a/b?x#y ", &user_option())
            .await
            .unwrap();
        assert_eq!(response.api_resp.status_code, 200);
        assert_eq!(
            response.data.as_ref().map(|data| data.as_value()),
            expected.as_ref()
        );
    }

    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), data.len());
    for request in requests.iter() {
        assert_eq!(
            request.lines().next().unwrap(),
            "DELETE /open-apis/spark/v1/apps/app_a%2Fb%3Fx%23y HTTP/1.1"
        );
        assert!(
            request
                .to_ascii_lowercase()
                .contains("authorization: bearer apps-user\r\n")
        );
        assert!(request.split_once("\r\n\r\n").unwrap().1.is_empty());
    }
    handle.abort();
}

#[tokio::test]
async fn delete_does_not_replay_an_ambiguous_timeout() {
    let (addr, handle, requests) = mock_server_with_requests(vec![
        http_response(504, "{}"),
        http_response(200, r#"{"code":0,"data":{"in_trash":true}}"#),
    ])
    .await;
    let error = client(addr)
        .spark()
        .app
        .delete("app_selected", &user_option())
        .await
        .unwrap_err();
    assert!(matches!(
        error,
        LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status { status: 504, .. })
    ));
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    assert!(requests[0].starts_with("DELETE /open-apis/spark/v1/apps/app_selected HTTP/1.1"));
    handle.abort();
}

#[tokio::test]
async fn delete_preserves_business_errors_including_not_found() {
    let codes = [40300, 40400, 40002, 3340300, 3340400, 3340002];
    let (addr, handle, requests) = mock_server_with_requests(
        codes
            .iter()
            .map(|code| {
                http_response(
                    200,
                    &json!({
                        "code": code,
                        "msg": "original platform message",
                        "error": {"log_id": "platform-log"}
                    })
                    .to_string(),
                )
            })
            .collect(),
    )
    .await;
    let client = client(addr);
    for code in codes {
        match client
            .spark()
            .app
            .delete("app_selected", &user_option())
            .await
            .unwrap_err()
        {
            LarkError::Api(error) => {
                assert_eq!(error.code, code);
                assert_eq!(error.msg, "original platform message");
                assert_eq!(error.error.unwrap().log_id.as_deref(), Some("platform-log"));
            }
            error => panic!("unexpected error: {error:?}"),
        }
    }
    assert_eq!(requests.lock().unwrap().len(), codes.len());
    handle.abort();
}

#[tokio::test]
async fn list_combines_server_filters_with_pagination_and_keeps_get_retries() {
    let data = json!({
        "items": [{
            "app_id": "app_owned",
            "owner_id": "ou_owner",
            "icon_url": "https://example.invalid/icon.png",
            "created_at": "2026-11-05T00:00:00Z",
            "future": {"enabled": true}
        }],
        "page_token": "next",
        "has_more": true,
        "future": "preserved"
    });
    let (addr, handle, requests) = mock_server_with_requests(vec![
        http_response(504, "{}"),
        http_response(200, &json!({"code": 0, "data": data}).to_string()),
    ])
    .await;
    let response = client(addr)
        .spark()
        .app
        .list_with_query(
            &ListAppQuery::new()
                .owner_id(" \t ou_owner \n")
                .keyword("审批 & +/?#")
                .ownership("all")
                .app_type("full_stack")
                .page_size(50)
                .page_token("cursor/+=& ?"),
            &user_option(),
        )
        .await
        .unwrap();
    assert_eq!(response.data.unwrap().as_value(), &data);

    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0].lines().next(), requests[1].lines().next());
    for request in requests.iter() {
        let target = request
            .lines()
            .next()
            .unwrap()
            .split_whitespace()
            .nth(1)
            .unwrap();
        let url = url::Url::parse(&format!("http://localhost{target}")).unwrap();
        assert_eq!(url.path(), "/open-apis/spark/v1/apps");
        assert_eq!(
            url.query_pairs().into_owned().collect::<BTreeMap<_, _>>(),
            BTreeMap::from([
                ("owner_id".into(), "ou_owner".into()),
                ("keyword".into(), "审批 & +/?#".into()),
                ("ownership".into(), "all".into()),
                ("app_type".into(), "full_stack".into()),
                ("page_size".into(), "50".into()),
                ("page_token".into(), "cursor/+=& ?".into()),
            ])
        );
        assert!(
            request
                .to_ascii_lowercase()
                .contains("authorization: bearer apps-user\r\n")
        );
        assert!(request.split_once("\r\n\r\n").unwrap().1.is_empty());
    }
    handle.abort();
}

#[tokio::test]
async fn list_omits_unset_filters_and_preserves_the_original_list_call() {
    let (addr, handle, requests) = mock_server_with_requests(vec![http_response(
        200,
        r#"{"code":0,"data":{"items":[],"has_more":false}}"#,
    )])
    .await;
    let client = client(addr);
    let user = user_option();
    let spark = client.spark();
    let response = spark
        .app
        .list_with_query(&ListAppQuery::new(), &user)
        .await
        .unwrap();
    assert_eq!(response.data.unwrap().as_value()["items"], json!([]));
    spark
        .app
        .list_with_query(
            &ListAppQuery::new()
                .owner_id(None)
                .page_size(10)
                .page_token("next"),
            &user,
        )
        .await
        .unwrap();
    spark
        .app
        .list(
            &SparkPageQuery::new().page_size(10).page_token("next"),
            &user,
        )
        .await
        .unwrap();
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    assert_eq!(
        requests[0].lines().next().unwrap(),
        "GET /open-apis/spark/v1/apps HTTP/1.1"
    );
    assert_eq!(requests[1].lines().next(), requests[2].lines().next());
    assert!(requests[1].contains("page_size=10"));
    assert!(requests[1].contains("page_token=next"));
    assert!(requests.iter().all(|request| !request.contains("owner_id")));
    handle.abort();
}

#[tokio::test]
async fn app_operations_reject_unsupported_credentials_without_io() {
    let (addr, handle, requests) =
        mock_server_with_requests(vec![http_response(200, r#"{"code":0}"#)]).await;
    let client = client(addr);
    for token in [None, Some(""), Some(" \t ")] {
        let option = RequestOption {
            user_access_token: token.map(Into::into),
            app_access_token: Some("must-not-use-app-token".into()),
            tenant_access_token: Some("must-not-use-tenant-token".into()),
            ..Default::default()
        };
        let spark = client.spark();
        assert!(matches!(
            spark.app.delete("app_selected", &option).await,
            Err(LarkError::IllegalParam(_))
        ));
        assert!(matches!(
            spark
                .app
                .list_with_query(&ListAppQuery::new(), &option)
                .await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    assert!(requests.lock().unwrap().is_empty());
    handle.abort();
}

#[tokio::test]
async fn explicit_invalid_owners_and_app_ids_are_rejected_without_io() {
    let (addr, handle, requests) =
        mock_server_with_requests(vec![http_response(200, r#"{"code":0}"#)]).await;
    let client = client(addr);
    let user = user_option();
    let spark = client.spark();
    for owner in ["", " \t ", "12345", "on_owner"] {
        assert!(matches!(
            spark
                .app
                .list_with_query(&ListAppQuery::new().owner_id(owner), &user)
                .await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    for app_id in ["", " \t ", "meta_token", "app", "APP_selected"] {
        assert!(matches!(
            spark.app.delete(app_id, &user).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    assert!(requests.lock().unwrap().is_empty());
    handle.abort();
}

mod env_var {
    use std::net::SocketAddr;
    use std::sync::{Mutex, Once};

    use larksuite_oapi_sdk_rs::service::spark::{ListEnvVarsQuery, SparkEnvironment};
    use larksuite_oapi_sdk_rs::{
        AccessTokenType, ApiReq, LarkClient, LarkError, ReqBody, RequestOption,
    };
    use serde_json::json;
    use tracing_subscriber::fmt::MakeWriter;

    use super::common::{
        check, http_response, http_response_with_headers, mock_server_with_requests, success,
    };
    use super::user_option;

    const SECRET: &str = "synthetic-sensitive-value";
    static LOGS: Mutex<Vec<u8>> = Mutex::new(Vec::new());

    fn client(addr: SocketAddr) -> LarkClient {
        static INIT: Once = Once::new();
        INIT.call_once(|| {
            tracing::subscriber::set_global_default(
                tracing_subscriber::fmt()
                    .with_ansi(false)
                    .with_max_level(tracing::Level::DEBUG)
                    .with_writer(|| LOGS.make_writer())
                    .finish(),
            )
            .unwrap();
        });
        LarkClient::builder("app", "secret")
            .base_url(format!("http://{addr}/gateway"))
            .max_attempts(3)
            .log_req_at_debug()
            .build()
            .unwrap()
    }

    fn check_logs(addr: SocketAddr, operation: &str) {
        let text = String::from_utf8_lossy(&LOGS.lock().unwrap()).into_owned();
        let url = format!("url=http://{addr}/open-apis/spark/v1/apps/:app_id/{operation}");
        for event in ["lark.request method=", "lark.response"] {
            assert!(
                text.lines()
                    .any(|line| line.contains(event) && line.contains(&url)),
                "missing {event} {url}"
            );
        }
        assert!(!text.contains(SECRET));
        assert!(!text.contains("private-"));
    }

    #[tokio::test]
    async fn list_retains_values_only_on_request_and_never_formats_them() {
        let response = success(json!({"envVars":[
        {"key":"TOKEN","value":SECRET,"env":"dev","extras":[{"value":SECRET}]},
        {"key":"EMPTY","value":""},{"key":"UNSET"}
    ],"nextPageToken":" opaque+/== ","hasMore":true}));
        let (addr, server, requests) =
            mock_server_with_requests(vec![response.clone(), response]).await;
        let client = client(addr);
        let vars = client.spark().env_var;
        let query = ListEnvVarsQuery::new(" private-app/路径 ");
        let page = vars.list(&query, &user_option()).await.unwrap();
        assert_eq!(page.items.len(), 3);
        assert_eq!(page.items[0].key, "TOKEN");
        assert_eq!(page.items[0].env.as_deref(), Some("dev"));
        assert_eq!(page.page_token.as_deref(), Some(" opaque+/== "));
        assert_eq!(page.has_more, Some(true));
        assert!(page.items.iter().all(|item| item.value().is_none()));
        let with_values = vars
            .list(&query.include_values(), &user_option())
            .await
            .unwrap();
        assert_eq!(with_values.items[0].value(), Some(SECRET));
        assert_eq!(with_values.items[1].value(), Some(""));
        assert_eq!(with_values.items[2].value(), None);
        for result in [page, with_values] {
            assert!(!format!("{result:?}").contains(SECRET));
            let serialized = serde_json::to_value(&result).unwrap();
            assert!(!serialized.to_string().contains(SECRET));
            assert_eq!(serialized["items"][0], json!({"key":"TOKEN","env":"dev"}));
        }
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 2);
        for request in requests.iter() {
            check(
                request,
                "POST /gateway/open-apis/spark/v1/apps/private-app%2F%E8%B7%AF%E5%BE%84/env_vars",
                "apps-user",
                Some(json!({"env":"dev","scene":2})),
            );
        }
        check_logs(addr, "env_vars");
        server.abort();
    }

    #[tokio::test]
    async fn online_reads_handle_maps_nested_pages_and_empty_results() {
        let nested = success(
            json!({"data":{"env_vars":{"Z":null,"A":SECRET},"has_more":false,"page_token":"cursor"}}),
        );
        let (addr, server, requests) = mock_server_with_requests(vec![
            nested.clone(),
            nested,
            success(json!({"items":[{"key":"APP_KEY","value":SECRET}]})),
            success(json!({"env_vars":[]})),
            success(json!({})),
        ])
        .await;
        let client = client(addr);
        let vars = client.spark().env_var;
        let query = ListEnvVarsQuery::new("app").env(SparkEnvironment::Online);
        let metadata = vars.list(&query, &user_option()).await.unwrap();
        assert!(metadata.items.iter().all(|item| item.value().is_none()));
        let query = query.include_values();
        let page = vars.list(&query, &user_option()).await.unwrap();
        assert_eq!(page.page_token.as_deref(), Some("cursor"));
        assert_eq!(page.has_more, Some(false));
        assert_eq!(page.items[0].key, "A");
        assert_eq!(page.items[0].value(), Some(SECRET));
        assert_eq!(page.items[1].key, "Z");
        assert_eq!(page.items[1].value(), None);
        let page = vars.list(&query, &user_option()).await.unwrap();
        assert_eq!(page.items[0].value(), Some(SECRET));
        for _ in 0..2 {
            assert!(
                vars.list(&query, &user_option())
                    .await
                    .unwrap()
                    .items
                    .is_empty()
            );
        }
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 5);
        for request in requests.iter() {
            check(
                request,
                "POST /gateway/open-apis/spark/v1/apps/app/env_vars",
                "apps-user",
                Some(json!({"env":"online","scene":2})),
            );
        }
        check_logs(addr, "env_vars");
        server.abort();
    }

    fn invalid_options() -> [RequestOption; 4] {
        let mut headers = http::HeaderMap::new();
        headers.insert("authorization", "Bearer override".parse().unwrap());
        [
            RequestOption {
                tenant_access_token: Some("tenant".into()),
                ..Default::default()
            },
            RequestOption {
                user_access_token: Some("  ".into()),
                ..Default::default()
            },
            RequestOption {
                file_download: true,
                ..user_option()
            },
            RequestOption {
                headers: Some(headers),
                ..user_option()
            },
        ]
    }

    #[tokio::test]
    async fn invalid_reads_fail_before_transport() {
        let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
        let client = client(addr);
        let vars = client.spark().env_var;
        for app in ["", "  ", ".", ".."] {
            assert!(matches!(
                vars.list(&ListEnvVarsQuery::new(app), &user_option()).await,
                Err(LarkError::IllegalParam(_))
            ));
        }
        for option in invalid_options() {
            assert!(matches!(
                vars.list(&ListEnvVarsQuery::new("app"), &option).await,
                Err(LarkError::IllegalParam(_))
            ));
        }
        assert!(requests.lock().unwrap().is_empty());
        server.abort();
    }

    #[tokio::test]
    async fn list_redacts_typed_and_raw_errors_and_preserves_diagnostics() {
        let (addr, server, requests) = mock_server_with_requests(vec![
            http_response_with_headers(
                200,
                "Content-Type: application/json\r\nX-Request-Id: safe-id\r\n",
                r#"{"code":400000072,"msg":"private-failure","data":{"env_vars":42}}"#,
            ),
            success(json!({"env_vars":[{"key":"TOKEN","value":{"nested":SECRET}}]})),
            http_response(403, "private-denial"),
            http_response(200, r#"{"code":123,"msg":"private-raw-error"}"#),
        ])
        .await;
        let client = client(addr);
        let vars = client.spark().env_var;
        let query = ListEnvVarsQuery::new("private-app").include_values();
        let err = vars.list(&query, &user_option()).await.unwrap_err();
        assert!(!format!("{err:?} {err}").contains("private-"));
        let LarkError::Api(e) = err else {
            panic!("expected platform error")
        };
        assert_eq!(e.code, 400000072);
        assert_eq!(e.error.unwrap().log_id.as_deref(), Some("safe-id"));
        for _ in 0..2 {
            let err = vars.list(&query, &user_option()).await.unwrap_err();
            assert!(matches!(err, LarkError::Transport(_)));
            assert!(!format!("{err:?} {err}").contains(SECRET));
            assert!(!format!("{err:?} {err}").contains("private-"));
        }
        let raw = ApiReq::new(
            http::Method::POST,
            "/open-apis/spark/v1/apps/ignored/%2e%2e/private-app/env_vars/?q=private-query",
        );
        let err = client
            .raw_request_typed_with_token::<serde_json::Value>(
                raw,
                AccessTokenType::User,
                &user_option(),
            )
            .await
            .unwrap_err();
        assert!(!format!("{err:?} {err}").contains("private-"));
        assert!(matches!(err, LarkError::Api(e) if e.code == 123));
        assert_eq!(requests.lock().unwrap().len(), 4);
        check_logs(addr, "env_vars");
        server.abort();
    }

    #[tokio::test]
    async fn writes_target_the_selected_environment_and_keep_only_reported_results() {
        let (addr, server, requests) = mock_server_with_requests(vec![
            success(json!({"action":"updated","value":SECRET,"extra":{"value":SECRET}})),
            success(json!({"deleted_keys":["B"],"value":SECRET})),
            http_response(200, r#"{"code":0}"#),
            success(json!({})),
            success(json!({"deletedKeys":[]})),
        ])
        .await;
        let client = client(addr);
        let vars = client.spark().env_var;
        let option = user_option();
        let app = " private-app/x ";
        let value = format!(" {SECRET}\n ");
        let result = vars
            .set(app, SparkEnvironment::Online, " _KEY1 ", &value, &option)
            .await
            .unwrap();
        assert_eq!(result.action.as_deref(), Some("updated"));
        assert!(!format!("{result:?}").contains(SECRET));
        let deleted = vars
            .delete(app, SparkEnvironment::Dev, &["B", " A ", " B "], &option)
            .await
            .unwrap();
        assert!(!format!("{deleted:?}").contains(SECRET));
        assert_eq!(deleted.deleted_keys.unwrap(), ["B"]);
        let limit = "é".repeat(2048);
        assert!(
            vars.set(app, SparkEnvironment::Dev, "A", &limit, &option)
                .await
                .unwrap()
                .action
                .is_none()
        );
        assert!(
            vars.delete(app, SparkEnvironment::Online, &["A"], &option)
                .await
                .unwrap()
                .deleted_keys
                .is_none()
        );
        assert!(
            vars.delete(app, SparkEnvironment::Dev, &["A"], &option)
                .await
                .unwrap()
                .deleted_keys
                .unwrap()
                .is_empty()
        );
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 5);
        let set = "POST /gateway/open-apis/spark/v1/apps/private-app%2Fx/create_or_update_env_var";
        let delete = "POST /gateway/open-apis/spark/v1/apps/private-app%2Fx/delete_env_vars";
        check(
            &requests[0],
            set,
            "apps-user",
            Some(json!({"env":"online","key":"_KEY1","value":value})),
        );
        check(
            &requests[1],
            delete,
            "apps-user",
            Some(json!({"env":"dev","keys":["B","A"]})),
        );
        check(
            &requests[2],
            set,
            "apps-user",
            Some(json!({"env":"dev","key":"A","value":limit})),
        );
        check(
            &requests[3],
            delete,
            "apps-user",
            Some(json!({"env":"online","keys":["A"]})),
        );
        check_logs(addr, "create_or_update_env_var");
        check_logs(addr, "delete_env_vars");
        server.abort();
    }

    #[tokio::test]
    async fn invalid_writes_reject_the_whole_request_before_io() {
        let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
        let client = client(addr);
        let vars = client.spark().env_var;
        let env = SparkEnvironment::Online;
        let option = user_option();
        for opts in invalid_options() {
            assert!(matches!(
                vars.set("app_x", env, "TOKEN", SECRET, &opts).await,
                Err(LarkError::IllegalParam(_))
            ));
            assert!(matches!(
                vars.delete("app_x", env, &["TOKEN"], &opts).await,
                Err(LarkError::IllegalParam(_))
            ));
        }
        for bad in ["", "..", ".", "  "] {
            assert!(matches!(
                vars.set(bad, env, "TOKEN", SECRET, &option).await,
                Err(LarkError::IllegalParam(_))
            ));
            assert!(matches!(
                vars.delete(bad, env, &["TOKEN"], &option).await,
                Err(LarkError::IllegalParam(_))
            ));
        }
        for bad in ["", "  ", "9X", "private-key", "A B", "A=B", "é"] {
            for err in [
                vars.set("app_x", env, bad, SECRET, &option)
                    .await
                    .unwrap_err(),
                vars.delete("app_x", env, &["OK", bad], &option)
                    .await
                    .unwrap_err(),
            ] {
                assert!(matches!(err, LarkError::IllegalParam(_)));
                assert!(!format!("{err:?} {err}").contains("private-"));
                assert!(!format!("{err:?} {err}").contains(SECRET));
            }
        }
        for bad in ["", &format!("{}a", "é".repeat(2048))] {
            assert!(matches!(
                vars.set("app_x", env, "KEY", bad, &option).await,
                Err(LarkError::IllegalParam(_))
            ));
        }
        assert!(matches!(
            vars.delete("app_x", env, &[], &option).await,
            Err(LarkError::IllegalParam(_))
        ));
        assert!(requests.lock().unwrap().is_empty());
        server.abort();
    }

    #[tokio::test]
    async fn writes_never_retry_redirect_or_resend_after_token_rejection() {
        let failures = [
            http_response_with_headers(
                504,
                "X-Request-Id: timeout-id\r\n",
                r#"{"code":50401,"msg":"private-error"}"#,
            ),
            http_response_with_headers(429, "X-Request-Id: limit-id\r\n", "private-limit"),
            http_response_with_headers(307, "Location: /redirected\r\n", "private-redirect"),
            http_response(
                200,
                r#"{"code":99991671,"msg":"private-token","error":{"log_id":"token-id"}}"#,
            ),
            http_response(
                200,
                r#"{"code":400000072,"msg":"private-error","error":{"log_id":"safe-id"},"data":{"action":false}}"#,
            ),
            success(json!({"action":{"value":SECRET},"deleted_keys":[{"value":SECRET}]})),
        ];
        let (addr, server, requests) = mock_server_with_requests(
            failures
                .iter()
                .flat_map(|s| [s.clone(), s.clone()])
                .collect(),
        )
        .await;
        let client = client(addr);
        let vars = client.spark().env_var;
        let env = SparkEnvironment::Online;
        let option = user_option();
        for (index, _) in failures.iter().enumerate() {
            for err in [
                vars.set("private-app", env, "TOKEN", SECRET, &option)
                    .await
                    .unwrap_err(),
                vars.delete("private-app", env, &["TOKEN"], &option)
                    .await
                    .unwrap_err(),
            ] {
                let text = format!("{err:?} {err}");
                assert!(!text.contains(SECRET) && !text.contains("private-"));
                match index {
                    0 => assert!(
                        err.status() == Some(504)
                            && err.log_id() == Some("timeout-id")
                            && err.api_code() == Some(50401)
                    ),
                    1 => assert!(err.status() == Some(429) && err.log_id() == Some("limit-id")),
                    2 | 5 => assert!(matches!(err, LarkError::Transport(_))),
                    3 | 4 => {
                        let LarkError::Api(error) = err else {
                            panic!("expected platform error")
                        };
                        let (code, id) = if index == 3 {
                            (99991671, "token-id")
                        } else {
                            (400000072, "safe-id")
                        };
                        assert_eq!(error.code, code);
                        assert_eq!(error.error.unwrap().log_id.as_deref(), Some(id));
                    }
                    _ => unreachable!(),
                }
            }
            assert_eq!(requests.lock().unwrap().len(), 2 * (index + 1));
        }
        check_logs(addr, "create_or_update_env_var");
        check_logs(addr, "delete_env_vars");
        server.abort();
    }

    #[tokio::test]
    async fn raw_write_diagnostics_hide_payloads_and_preserve_unrelated_errors() {
        let (addr, server, requests) = mock_server_with_requests(vec![
            http_response(200, r#"{"code":456,"msg":"private-error"}"#),
            http_response(200, r#"{"code":456,"msg":"private-error"}"#),
            http_response(200, r#"{"code":456,"msg":"ordinary error"}"#),
        ])
        .await;
        let client = client(addr);
        for operation in ["create_or_update_env_var", "delete_env_vars"] {
            let mut req = ApiReq::new(
                http::Method::POST,
                format!(
                    "/open-apis/spark/v1/apps/unused/../private-app/{operation}/?q=private-query"
                ),
            );
            req.body = Some(ReqBody::json(&json!({"value":SECRET})).unwrap());
            let err = client
                .raw_request_typed_with_token::<serde_json::Value>(
                    req,
                    AccessTokenType::User,
                    &user_option(),
                )
                .await
                .unwrap_err();
            assert!(!format!("{err:?} {err}").contains("private-"));
            assert!(matches!(err, LarkError::Api(e) if e.code == 456));
            check_logs(addr, operation);
        }
        let other = ApiReq::new(
            http::Method::POST,
            "/open-apis/spark/v1/apps/app/delete_env_vars_extra",
        );
        let err = client
            .raw_request_typed_with_token::<serde_json::Value>(
                other,
                AccessTokenType::User,
                &user_option(),
            )
            .await
            .unwrap_err();
        assert!(matches!(err, LarkError::Api(e) if e.msg == "ordinary error"));
        assert_eq!(requests.lock().unwrap().len(), 3);
        server.abort();
    }
}

mod roles {
    use std::sync::Mutex;

    use larksuite_oapi_sdk_rs::service::spark::{
        CreateRole, ListRolesQuery, RemoveRoleMembers, RoleMemberBatch, RoleMemberFilter as Filter,
        UpdateRole,
    };
    use larksuite_oapi_sdk_rs::{
        AccessTokenType, ApiReq, JsonValue, LarkClient, LarkError, ReqBody, RequestOption,
    };
    use serde_json::json;
    use tracing_subscriber::fmt::MakeWriter;

    use super::common::{
        check, http_response, http_response_with_headers, mock_server_with_requests, success,
    };
    use super::{client, user_option};

    #[tokio::test]
    async fn role_pages_use_limit_and_offset_and_leave_name_resolution_to_callers() {
        let role = json!({"role_id":"role-1","name":"Admin","description":"","member_count":0});
        let (addr, server, requests) = mock_server_with_requests(vec![
            success(json!({"items":[role,{"role_id":"r2","name":"Other"}],"has_more":true,"total":"21"})),
            success(json!({"items":[role],"has_more":false,"total":21})),
            success(json!({"role":role})),
            success(json!({"roles":[role]})),
            success(json!({"roles":[]})),
        ]).await;
        let client = client(addr);
        let roles = client.spark().role;
        let option = user_option();
        let query = ListRolesQuery::new("app_示例");
        let first = roles.list(&query, &option).await.unwrap();
        assert_eq!(first.total, 21);
        assert!(first.has_more);
        assert_eq!(first.next_offset, Some(20));
        assert_eq!(first.items[0].member_count, Some(0));
        assert_eq!(first.items[0].description.as_deref(), Some(""));
        assert_eq!(first.items[1].name, "Other");
        assert_eq!(first.items[1].member_count, None);
        assert_eq!(first.items[1].description, None);
        let query = query
            .offset(first.next_offset.unwrap())
            .limit(100)
            .name("A + B");
        let last = roles.list(&query, &option).await.unwrap();
        assert_eq!(last.next_offset, None);
        assert_eq!(last.items[0].name, "Admin");
        let detail = roles.get("app_a", "role-1", &option).await.unwrap();
        assert_eq!(detail, first.items[0]);
        assert_eq!(
            roles.list_for_user("app_a", "ou_1", &option).await.unwrap(),
            vec![detail]
        );
        assert!(
            roles
                .list_for_user("app_a", "ou_2", &option)
                .await
                .unwrap()
                .is_empty()
        );
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 5);
        check(
            &requests[0],
            "GET /open-apis/spark/v1/apps/app_%E7%A4%BA%E4%BE%8B/roles?limit=20&offset=0",
            "apps-user",
            None,
        );
        check(
            &requests[1],
            "GET /open-apis/spark/v1/apps/app_%E7%A4%BA%E4%BE%8B/roles?limit=100&name=A+%2B+B&offset=20",
            "apps-user",
            None,
        );
        check(
            &requests[2],
            "GET /open-apis/spark/v1/apps/app_a/roles/role-1",
            "apps-user",
            None,
        );
        for (request, user) in requests[3..].iter().zip(["ou_1", "ou_2"]) {
            check(
                request,
                "POST /open-apis/spark/v1/apps/app_a/user_role_list",
                "apps-user",
                Some(json!({"target_user_id":user})),
            );
        }
        server.abort();
    }

    #[tokio::test]
    async fn filtered_groups_distinguish_unknown_from_verified_empty() {
        let (addr, server, requests) = mock_server_with_requests(vec![
            success(json!({"users":["ou_1"],"departments":["od-1"],"chats":["oc_1"]})),
            success(json!({"users":["ou_1"],"chats":["oc_other"]})),
            success(json!({"departments":[]})),
            success(json!({})),
            success(json!({})),
        ])
        .await;
        let client = client(addr);
        let roles = client.spark().role;
        let option = user_option();
        let read = |filter| roles.list_members("app_a", "r", filter, &option);
        let all = read(Filter::All).await.unwrap();
        assert_eq!(all.users.unwrap(), ["ou_1"]);
        assert_eq!(all.departments.unwrap(), ["od-1"]);
        assert_eq!(all.chats.unwrap(), ["oc_1"]);
        let users = read(Filter::User).await.unwrap();
        assert_eq!(users.users.unwrap(), ["ou_1"]);
        assert!(users.chats.is_none() && users.departments.is_none());
        let departments = read(Filter::Department).await.unwrap();
        assert_eq!(departments.departments, Some(vec![]));
        assert!(departments.chats.is_none() && departments.users.is_none());
        let chats = read(Filter::Chat).await.unwrap();
        assert_eq!(chats.chats, Some(vec![]));
        assert!(chats.users.is_none() && chats.departments.is_none());
        let empty = read(Filter::All).await.unwrap();
        assert_eq!(empty.users, Some(vec![]));
        assert_eq!(empty.departments, Some(vec![]));
        assert_eq!(empty.chats, Some(vec![]));
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 5);
        for (request, suffix) in requests.iter().zip([
            "",
            "?member_type=user",
            "?member_type=department",
            "?member_type=chat",
            "",
        ]) {
            check(
                request,
                &format!("GET /open-apis/spark/v1/apps/app_a/roles/r/member_list{suffix}"),
                "apps-user",
                None,
            );
        }
        server.abort();
    }

    #[tokio::test]
    async fn chat_compatibility_lookup_is_opt_in_and_only_returns_chats() {
        for (status, code, msg) in [
            (200, 3344040, "type"),
            (400, 400004040, "parameter"),
            (200, 2, "Invalid MEMBER_TYPE"),
        ] {
            let (addr, server, requests) = mock_server_with_requests(vec![
                http_response(
                    status,
                    &json!({"code":code,"msg":msg,"data":false}).to_string(),
                ),
                success(json!({"users":["ou_unrequested"],"departments":[],"chats":["oc_1"]})),
            ])
            .await;
            let result = client(addr)
                .spark()
                .role
                .list_members("app_a", "r", Filter::ChatWithFallback, &user_option())
                .await
                .unwrap();
            assert_eq!(result.chats.unwrap(), ["oc_1"]);
            assert!(result.users.is_none() && result.departments.is_none());
            let requests = requests.lock().unwrap();
            assert_eq!(requests.len(), 2);
            check(
                &requests[0],
                "GET /open-apis/spark/v1/apps/app_a/roles/r/member_list?member_type=chat",
                "apps-user",
                None,
            );
            check(
                &requests[1],
                "GET /open-apis/spark/v1/apps/app_a/roles/r/member_list",
                "apps-user",
                None,
            );
            server.abort();
        }
    }

    #[tokio::test]
    async fn chat_fallback_never_loops_or_masks_unrelated_failures() {
        for (filter, status, code, msg, expected) in [
            (Filter::Chat, 200, 3344040, "unsupported", 1),
            (Filter::User, 200, 400004040, "unsupported", 1),
            (Filter::ChatWithFallback, 200, 2, "invalid role_id", 1),
            (Filter::ChatWithFallback, 403, 3344040, "denied", 1),
            (Filter::ChatWithFallback, 200, 99991663, "expired", 1),
            (Filter::ChatWithFallback, 200, 3344040, "unsupported", 2),
        ] {
            let (addr, server, requests) =
                mock_server_with_requests(vec![http_response_with_headers(
                    status,
                    "Content-Type: application/json\r\nX-Request-Id: safe-id\r\n",
                    &json!({"code":code,"msg":msg,"data":false}).to_string(),
                )])
                .await;
            let error = client(addr)
                .spark()
                .role
                .list_members("app_a", "r", filter, &user_option())
                .await
                .unwrap_err();
            let LarkError::Api(err) = error else {
                panic!("expected API error")
            };
            assert_eq!(err.code, code);
            assert_eq!(err.error.unwrap().log_id.as_deref(), Some("safe-id"));
            assert_eq!(requests.lock().unwrap().len(), expected);
            server.abort();
        }
    }

    #[tokio::test]
    async fn malformed_role_data_cannot_be_mistaken_for_an_empty_grant() {
        let pages = [
            json!({"items":[],"has_more":true}),
            json!({"items":[],"has_more":0,"total":1}),
            json!({"items":[],"has_more":false,"total":-1}),
            json!({"items":null,"has_more":false,"total":0}),
            json!({"items":[{"role_id":"1","name":" "}],"has_more":false,"total":1}),
        ];
        let details = [
            json!({"role":{"role_id":"wrong","name":"foo"}}),
            json!({"role":{"role_id":"r","name":"foo","description":false}}),
            json!({"role":{"role_id":"r"}}),
        ];
        let matches = [
            json!({}),
            json!({"roles":null}),
            json!({"roles":[{"name":"a"}]}),
        ];
        let groups = [
            json!(null),
            json!([]),
            json!({"other":1}),
            json!({"users":[]}),
            json!({"users":[],"departments":null,"chats":[]}),
            json!({"users":["ou_"],"departments":[],"chats":[]}),
            json!({"users":[],"departments":["oc_1"],"chats":[]}),
            json!({"users":[],"departments":[],"chats":[1]}),
        ];
        let responses = pages
            .iter()
            .chain(&details)
            .chain(&matches)
            .chain(&groups)
            .cloned()
            .map(success)
            .chain([
                success(json!({"users":[]})),
                http_response(200, r#"{"code":0}"#),
            ])
            .collect();
        let (addr, server, requests) = mock_server_with_requests(responses).await;
        let client = client(addr);
        let roles = client.spark().role;
        let option = user_option();
        for _ in &pages {
            roles
                .list(&ListRolesQuery::new("app_a"), &option)
                .await
                .unwrap_err();
        }
        for _ in &details {
            roles.get("app_a", "r", &option).await.unwrap_err();
        }
        for _ in &matches {
            roles
                .list_for_user("app_a", "ou_1", &option)
                .await
                .unwrap_err();
        }
        for _ in &groups {
            roles
                .list_members("app_a", "r", Filter::All, &option)
                .await
                .unwrap_err();
        }
        for _ in 0..2 {
            roles
                .list_members("app_a", "r", Filter::ChatWithFallback, &option)
                .await
                .unwrap_err();
        }
        assert_eq!(
            requests.lock().unwrap().len(),
            pages.len() + details.len() + matches.len() + groups.len() + 2
        );
        server.abort();
    }

    async fn errors(client: &LarkClient, app: &str, option: &RequestOption) -> [LarkError; 4] {
        let roles = client.spark().role;
        [
            roles
                .list(&ListRolesQuery::new(app).name("hidden-name"), option)
                .await
                .unwrap_err(),
            roles.get(app, "hidden-role", option).await.unwrap_err(),
            roles
                .list_members(app, "hidden-role", Filter::All, option)
                .await
                .unwrap_err(),
            roles
                .list_for_user(app, "ou_hidden-user", option)
                .await
                .unwrap_err(),
        ]
    }

    #[tokio::test]
    async fn invalid_credentials_ids_and_ranges_stop_before_io() {
        let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
        let client = client(addr);
        let mut headers = http::HeaderMap::new();
        headers.insert("Authorization", "Bearer wrong".parse().unwrap());
        let overridden = LarkClient::builder("app", "secret")
            .base_url(format!("http://{addr}"))
            .default_headers(headers.clone())
            .build()
            .unwrap();
        for (client, option) in [
            (&client, RequestOption::default()),
            (
                &client,
                RequestOption {
                    tenant_access_token: Some("tenant".into()),
                    ..Default::default()
                },
            ),
            (
                &client,
                RequestOption {
                    user_access_token: Some(" ".into()),
                    ..Default::default()
                },
            ),
            (
                &client,
                RequestOption {
                    headers: Some(headers),
                    ..user_option()
                },
            ),
            (
                &client,
                RequestOption {
                    file_download: true,
                    ..user_option()
                },
            ),
            (&overridden, user_option()),
        ] {
            for error in errors(client, "app_a", &option)
                .await
                .into_iter()
                .chain(write_errors(client, "app_a", "r", &option).await)
            {
                assert!(matches!(error, LarkError::IllegalParam(_)));
            }
        }
        let option = user_option();
        for app in [
            "", "cli_bad", "app_", "app_a/b", "app_a%2f", "app_a?x", "app_a b",
        ] {
            for error in errors(&client, app, &option)
                .await
                .into_iter()
                .chain(write_errors(&client, app, "r", &option).await)
            {
                assert!(matches!(error, LarkError::IllegalParam(_)));
            }
        }
        let roles = client.spark().role;
        let query = ListRolesQuery::new("app_a");
        for query in [
            query.limit(0),
            query.limit(101),
            query.offset(u64::MAX),
            query.name(" "),
        ] {
            assert!(matches!(
                roles.list(&query, &option).await,
                Err(LarkError::IllegalParam(_))
            ));
        }
        for id in ["", "..", "r/x", "bad%", &"x".repeat(65)] {
            for error in write_errors(&client, "app_a", id, &option).await {
                assert!(matches!(error, LarkError::IllegalParam(_)));
            }
            assert!(matches!(
                roles.get("app_a", id, &option).await,
                Err(LarkError::IllegalParam(_))
            ));
            assert!(matches!(
                roles.list_members("app_a", id, Filter::All, &option).await,
                Err(LarkError::IllegalParam(_))
            ));
        }
        for user in [
            "",
            "ou_",
            "email@example.org",
            "oc_chat",
            "ou_a b",
            "ou_1/2",
        ] {
            assert!(matches!(
                roles.list_for_user("app_a", user, &option).await,
                Err(LarkError::IllegalParam(_))
            ));
        }
        assert!(requests.lock().unwrap().is_empty());
        server.abort();
    }

    #[tokio::test]
    async fn role_diagnostics_redact_typed_and_raw_requests_and_echoes() {
        static LOGS: Mutex<Vec<u8>> = Mutex::new(Vec::new());
        let _guard = tracing::subscriber::set_default(
            tracing_subscriber::fmt()
                .with_ansi(false)
                .with_max_level(tracing::Level::DEBUG)
                .with_writer(|| LOGS.make_writer())
                .finish(),
        );
        let (addr, server, requests) = mock_server_with_requests(vec![
            success(json!({"items":"hidden-invalid"})),
            http_response(
                200,
                r#"{"code":3344035,"msg":"hidden-error","data":false,"error":{"log_id":"safe-id"}}"#,
            ),
        ])
        .await;
        let client = LarkClient::builder("app", "secret")
            .base_url(format!("http://{addr}"))
            .log_req_at_debug()
            .build()
            .unwrap();
        let option = user_option();
        let [page, detail, members, user] = errors(&client, "app_hidden-app", &option).await;
        assert!(!format!("{page:?} {page}").contains("hidden-"));
        let writes = write_errors(&client, "app_hidden-app", "hidden-role", &option).await;
        for error in [detail, members, user].into_iter().chain(writes) {
            assert!(!format!("{error:?} {error}").contains("hidden-"));
            let LarkError::Api(e) = error else {
                panic!("expected platform error")
            };
            assert_eq!(e.code, 3344035);
            assert_eq!(e.error.unwrap().log_id.as_deref(), Some("safe-id"));
        }
        for (method, path) in [
            (
                http::Method::GET,
                "/gateway/open-apis/spark/v1/apps/app_hidden-app/./roles/hidden-role/member_list",
            ),
            (
                http::Method::POST,
                "/gateway/open-apis/spark/v1/apps/app_hidden-app/extra/%2e%2e/user_role_list/",
            ),
            (
                http::Method::POST,
                "/gateway/open-apis/spark/v1/apps/app_hidden-app/roles/hidden-role/./member_add",
            ),
            (
                http::Method::POST,
                "/gateway/open-apis/spark/v1/apps/app_hidden-app/roles/hidden-role/x/%2e%2e/member_remove",
            ),
        ] {
            let mut req = ApiReq::new(method.clone(), path);
            if method == http::Method::POST {
                req.body = Some(ReqBody::json(&json!({"target_user_id":"ou_hidden-raw"})).unwrap());
            }
            let error = client
                .raw_request_typed_with_token::<JsonValue>(req, AccessTokenType::User, &option)
                .await
                .unwrap_err();
            assert!(!format!("{error:?} {error}").contains("hidden-"));
        }
        assert_eq!(requests.lock().unwrap().len(), 13);
        let captured = LOGS.lock().unwrap();
        let logs = String::from_utf8_lossy(&captured);
        assert!(logs.contains("/apps/:app_id/roles/:role_id/member_add"));
        assert!(logs.contains("/apps/:app_id/roles/:role_id/member_remove"));
        assert!(logs.contains("/apps/:app_id/roles/:role_id/member_list"));
        assert!(logs.contains("/apps/:app_id/user_role_list"));
        assert!(!logs.contains("hidden-"));
        server.abort();
    }

    #[tokio::test]
    async fn neighboring_routes_keep_their_original_error() {
        let (addr, server, _) =
            mock_server_with_requests(vec![http_response(200, r#"{"code":123,"msg":"original"}"#)])
                .await;
        let req = ApiReq::new(
            http::Method::GET,
            "/open-apis/spark/v1/apps/app_a/roles/r/other",
        );
        let error = client(addr)
            .raw_request_typed_with_token::<JsonValue>(req, AccessTokenType::User, &user_option())
            .await
            .unwrap_err();
        assert!(matches!(error, LarkError::Api(e) if e.msg == "original"));
        server.abort();
    }

    async fn write_errors(
        client: &LarkClient,
        app: &str,
        id: &str,
        option: &RequestOption,
    ) -> [LarkError; 5] {
        let roles = client.spark().role;
        let create = CreateRole::new("hidden-name").role_id(id);
        let update = UpdateRole::new().description("hidden-description");
        let batch = RoleMemberBatch::new().users(&["ou_hidden-member"]);
        [
            roles.create(app, &create, option).await.unwrap_err(),
            roles.update(app, id, &update, option).await.unwrap_err(),
            roles.delete(app, id, option).await.unwrap_err(),
            roles
                .add_members(app, id, &batch, option)
                .await
                .unwrap_err(),
            roles
                .remove_members(app, id, RemoveRoleMembers::Selected(batch), option)
                .await
                .unwrap_err(),
        ]
    }

    #[tokio::test]
    async fn role_writes_distinguish_omitted_fields_from_explicit_clears() {
        let (addr, server, requests) = mock_server_with_requests(vec![
            success(json!({"role":{"role_id":"assigned"}})),
            success(json!({
                "role":{"role_id":"r","name":"Admin","description":"","member_count":0,"future":1},
                "audit_id":"a"
            })),
            success(json!({"role":{"role_id":"r"}})),
            success(json!({"role":{"role_id":"r","description":""}})),
            success(json!({"role_id":"r","deleted":true,"audit_id":"d"})),
            success(json!({})),
        ])
        .await;
        let client = client(addr);
        let roles = client.spark().role;
        let option = user_option();
        let created = roles
            .create("app_a", &CreateRole::new(" Admin "), &option)
            .await
            .unwrap();
        assert_eq!(created.role_id, "assigned");
        assert_eq!(created.name, None);
        assert_eq!(created.description, None);
        let explicit = CreateRole::new("Admin").role_id("r").description("");
        let created = roles.create("app_a", &explicit, &option).await.unwrap();
        assert_eq!(created.name.as_deref(), Some("Admin"));
        assert_eq!(created.description.as_deref(), Some(""));
        assert_eq!(created.member_count, Some(0));
        assert_eq!(created.metadata["role"]["future"], 1);
        assert_eq!(created.metadata["audit_id"], "a");
        let renamed = roles
            .update("app_a", "r", &UpdateRole::new().name(" Reviewer "), &option)
            .await
            .unwrap();
        assert_eq!(renamed.role_id, "r");
        assert_eq!(renamed.name, None);
        let cleared = roles
            .update("app_a", "r", &UpdateRole::new().description(""), &option)
            .await
            .unwrap();
        assert_eq!(cleared.description.as_deref(), Some(""));
        let deletion = roles.delete("app_a", "r", &option).await.unwrap();
        assert_eq!(deletion.data["audit_id"], "d");
        let empty = roles.delete("app_a", "assigned", &option).await.unwrap();
        assert_eq!(empty.role_id, "assigned");
        assert_eq!(empty.data.as_value(), &json!({}));
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 6);
        let collection = "POST /open-apis/spark/v1/apps/app_a/roles";
        let item = "PATCH /open-apis/spark/v1/apps/app_a/roles/r";
        check(
            &requests[0],
            collection,
            "apps-user",
            Some(json!({"name":"Admin"})),
        );
        check(
            &requests[1],
            collection,
            "apps-user",
            Some(json!({"name":"Admin","role_id":"r","description":""})),
        );
        check(
            &requests[2],
            item,
            "apps-user",
            Some(json!({"name":"Reviewer"})),
        );
        check(
            &requests[3],
            item,
            "apps-user",
            Some(json!({"description":""})),
        );
        check(
            &requests[4],
            "DELETE /open-apis/spark/v1/apps/app_a/roles/r",
            "apps-user",
            None,
        );
        check(
            &requests[5],
            "DELETE /open-apis/spark/v1/apps/app_a/roles/assigned",
            "apps-user",
            None,
        );
        server.abort();
    }

    #[tokio::test]
    async fn member_writes_preserve_only_returned_groups_and_require_explicit_clear() {
        let (addr, server, requests) = mock_server_with_requests(vec![
            success(json!({"users":["ou_returned"],"chats":[],"audit_id":"one"})),
            success(json!({"status":"accepted","audit_id":"two"})),
            success(json!({"removed":true,"audit_id":"three"})),
            success(json!({})),
            http_response(200, r#"{"code":0}"#),
            success(json!(null)),
        ])
        .await;
        let client = client(addr);
        let roles = client.spark().role;
        let option = user_option();
        let batch = RoleMemberBatch::new()
            .users(&["ou_a", "ou_b"])
            .departments(&["od-d"])
            .chats(&["oc_c"]);
        let added = roles
            .add_members("app_a", "r", &batch, &option)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(added.members.users.unwrap(), ["ou_returned"]);
        assert_eq!(added.members.chats, Some(vec![]));
        assert!(added.members.departments.is_none());
        assert_eq!(added.metadata["audit_id"], "one");
        let selected = RemoveRoleMembers::Selected(RoleMemberBatch::new().departments(&["od-d"]));
        let removed = roles
            .remove_members("app_a", "r", selected, &option)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(removed.metadata["status"], "accepted");
        assert!(removed.members.departments.is_none());
        let cleared = roles
            .remove_members("app_a", "r", RemoveRoleMembers::All, &option)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(cleared.metadata["removed"], true);
        assert_eq!(cleared.metadata["audit_id"], "three");
        assert!(cleared.members.chats.is_none());
        let empty = roles
            .remove_members("app_a", "r", RemoveRoleMembers::All, &option)
            .await
            .unwrap()
            .unwrap();
        assert!(
            empty.members.users.is_none()
                && empty.members.departments.is_none()
                && empty.members.chats.is_none()
        );
        let users = ["ou_a"; 98];
        let max = batch.users(&users);
        assert!(
            roles
                .add_members("app_a", "r", &max, &option)
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            roles
                .remove_members("app_a", "r", selected, &option)
                .await
                .unwrap()
                .is_none()
        );
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 6);
        let add = "POST /open-apis/spark/v1/apps/app_a/roles/r/member_add";
        let remove = "POST /open-apis/spark/v1/apps/app_a/roles/r/member_remove";
        check(
            &requests[0],
            add,
            "apps-user",
            Some(json!({"users":["ou_a","ou_b"],"departments":["od-d"],"chats":["oc_c"]})),
        );
        for index in [1, 5] {
            check(
                &requests[index],
                remove,
                "apps-user",
                Some(json!({"departments":["od-d"]})),
            );
        }
        for index in [2, 3] {
            check(
                &requests[index],
                remove,
                "apps-user",
                Some(json!({"all":true})),
            );
        }
        check(
            &requests[4],
            add,
            "apps-user",
            Some(json!({"users":users.as_slice(),"departments":["od-d"],"chats":["oc_c"]})),
        );
        server.abort();
    }

    #[tokio::test]
    async fn invalid_role_writes_send_nothing_and_never_split_batches() {
        let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
        let client = client(addr);
        let roles = client.spark().role;
        let option = user_option();
        assert!(matches!(
            roles.create("app_a", &CreateRole::new("  "), &option).await,
            Err(LarkError::IllegalParam(_))
        ));
        for update in [
            UpdateRole::new(),
            UpdateRole::new().name(" ").description("valid"),
        ] {
            assert!(matches!(
                roles.update("app_a", "r", &update, &option).await,
                Err(LarkError::IllegalParam(_))
            ));
        }
        let batch = RoleMemberBatch::new();
        for invalid in [
            batch,
            batch.users(&[]),
            batch.users(&["ou_good", "oc_wrong"]),
            batch.users(&["ou_a,ou_b"]),
            batch.users(&["ou_"]),
            batch.chats(&["oc_a/b"]),
            batch.departments(&["ou_wrong"]),
            batch.chats(&["oc_a b"]),
            batch
                .users(&["ou_a"; 99])
                .departments(&["od-d"])
                .chats(&["oc_c"]),
        ] {
            assert!(matches!(
                roles.add_members("app_a", "r", &invalid, &option).await,
                Err(LarkError::IllegalParam(_))
            ));
            assert!(matches!(
                roles
                    .remove_members("app_a", "r", RemoveRoleMembers::Selected(invalid), &option)
                    .await,
                Err(LarkError::IllegalParam(_))
            ));
        }
        assert!(requests.lock().unwrap().is_empty());
        server.abort();
    }

    #[tokio::test]
    async fn inconsistent_or_missing_role_acknowledgements_fail_closed() {
        let bad_roles = [
            json!({}),
            json!({"role":null}),
            json!({"role":{"role_id":"wrong"}}),
            json!({"role":{"role_id":"r","name":" "}}),
            json!({"role":{"role_id":"r","description":null}}),
            json!({"role":{"role_id":"r","member_count":-1}}),
        ];
        let bad_deletes = [
            json!(null),
            json!([]),
            json!({"role_id":"r"}),
            json!({"deleted":true}),
            json!({"role_id":"r","deleted":false}),
            json!({"role_id":"other","deleted":true}),
        ];
        let bad_groups = [
            json!([]),
            json!({"users":null}),
            json!({"departments":["oc_wrong"]}),
            json!({"chats":[1]}),
            json!({"users":["ou_good"],"chats":["oc_"]}),
        ];
        let responses = bad_roles
            .iter()
            .chain(&bad_roles)
            .chain(&bad_deletes)
            .chain(&bad_groups)
            .chain(&bad_groups)
            .cloned()
            .map(success)
            .chain([http_response(200, r#"{"code":0}"#)])
            .collect();
        let (addr, server, requests) = mock_server_with_requests(responses).await;
        let client = client(addr);
        let roles = client.spark().role;
        let option = user_option();
        for _ in &bad_roles {
            roles
                .create("app_a", &CreateRole::new("A").role_id("r"), &option)
                .await
                .unwrap_err();
        }
        for _ in &bad_roles {
            roles
                .update("app_a", "r", &UpdateRole::new().name("A"), &option)
                .await
                .unwrap_err();
        }
        for _ in &bad_deletes {
            roles.delete("app_a", "r", &option).await.unwrap_err();
        }
        for _ in &bad_groups {
            roles
                .add_members(
                    "app_a",
                    "r",
                    &RoleMemberBatch::new().users(&["ou_a"]),
                    &option,
                )
                .await
                .unwrap_err();
        }
        for _ in &bad_groups {
            roles
                .remove_members("app_a", "r", RemoveRoleMembers::All, &option)
                .await
                .unwrap_err();
        }
        roles.delete("app_a", "r", &option).await.unwrap_err();
        assert_eq!(
            requests.lock().unwrap().len(),
            2 * bad_roles.len() + bad_deletes.len() + 2 * bad_groups.len() + 1
        );
        server.abort();
    }

    #[tokio::test]
    async fn role_writes_never_replay_on_redirect_timeout_rate_limit_or_rejection() {
        for (status, headers, body) in [
            (307, "Location: /unexpected\r\n", ""),
            (504, "", ""),
            (429, "", ""),
            (
                403,
                "Content-Type: application/json\r\nX-Request-Id: safe-id\r\n",
                r#"{"code":3344030,"msg":"hidden-denial","data":false}"#,
            ),
            (
                200,
                "Content-Type: application/json\r\nX-Request-Id: safe-id\r\n",
                r#"{"code":99991663,"msg":"hidden-token","data":false}"#,
            ),
        ] {
            let (addr, server, requests) =
                mock_server_with_requests(vec![http_response_with_headers(status, headers, body)])
                    .await;
            for error in write_errors(
                &client(addr),
                "app_hidden-app",
                "hidden-role",
                &user_option(),
            )
            .await
            {
                assert!(!format!("{error} {error:?}").contains("hidden-"));
                match status {
                    307 => assert!(matches!(
                        error,
                        LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status {
                            status: 307,
                            ..
                        })
                    )),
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
                    _ => {
                        let LarkError::Api(err) = error else {
                            panic!("expected platform error")
                        };
                        assert_eq!(err.code, if status == 403 { 3344030 } else { 99991663 });
                        assert_eq!(err.error.unwrap().log_id.as_deref(), Some("safe-id"));
                    }
                }
            }
            assert_eq!(requests.lock().unwrap().len(), 5);
            server.abort();
        }
    }
}

#[tokio::test]
async fn tenant_app_listing_preserves_queries_and_product_scope_remains_user_only() {
    use larksuite_oapi_sdk_rs::service::spark::{AvailableScopeMode, AvailableScopeUpdate};
    let (addr,server,requests) = mock_server_with_requests(vec![
        common::success(json!({"items":[]})),
        common::success(json!({"items":[]})),
        common::success(json!({"available_scope":"DENY_PART","department_ids":["dept"],"user_ids":["private-user"]})),
        http_response(200,r#"{"code":0}"#),
        http_response(200,r#"{"code":0}"#),
    ]).await;
    let api = client(addr);
    let spark = api.spark();
    let tenant = RequestOption {
        tenant_access_token: Some("tenant".into()),
        ..Default::default()
    };
    spark
        .app
        .list(&SparkPageQuery::new().page_size(2), &tenant)
        .await
        .unwrap();
    spark
        .app
        .list_with_query(
            &ListAppQuery::new().owner_id(" ou_owner ").page_token("x+/"),
            &tenant,
        )
        .await
        .unwrap();
    let scope = spark.app_available_scope;
    let partial = AvailableScopeUpdate::new(AvailableScopeMode::AllowPart)
        .department_ids(vec![])
        .user_ids(vec!["private-user".into()]);
    let all = AvailableScopeUpdate::new(AvailableScopeMode::DenyAll);
    assert!(scope.get(&tenant).await.is_err());
    assert!(scope.update(&partial, &tenant).await.is_err());
    assert!(
        scope
            .update(&all.clone().user_ids(vec!["user".into()]), &user_option())
            .await
            .is_err()
    );
    let permissions = scope.get(&user_option()).await.unwrap();
    assert!(!format!("{permissions:?} {partial:?}").contains("private-user"));
    let data = permissions.data.unwrap();
    assert_eq!(data.available_scope.as_deref(), Some("DENY_PART"));
    assert_eq!(data.department_ids.unwrap(), ["dept"]);
    scope.update(&partial, &user_option()).await.unwrap();
    scope.update(&all, &user_option()).await.unwrap();
    server.abort();
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 5);
    common::check(
        &requests[0],
        "GET /open-apis/spark/v1/apps?page_size=2",
        "tenant",
        None,
    );
    common::check(
        &requests[1],
        "GET /open-apis/spark/v1/apps?owner_id=ou_owner&page_token=x%2B%2F",
        "tenant",
        None,
    );
    common::check(
        &requests[2],
        "GET /open-apis/spark/v1/available_scope",
        "apps-user",
        None,
    );
    common::check(
        &requests[3],
        "PUT /open-apis/spark/v1/available_scope",
        "apps-user",
        Some(
            json!({"available_scope":"ALLOW_PART","department_ids":[],"user_ids":["private-user"]}),
        ),
    );
    common::check(
        &requests[4],
        "PUT /open-apis/spark/v1/available_scope",
        "apps-user",
        Some(json!({"available_scope":"DENY_ALL"})),
    );
}
