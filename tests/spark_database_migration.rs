mod common;

use common::{http_response, mock_server_with_requests};
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};

fn client(addr: std::net::SocketAddr) -> LarkClient {
    LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .disable_token_cache()
        .max_attempts(1)
        .build()
        .unwrap()
}

fn user() -> RequestOption {
    RequestOption {
        user_access_token: Some("migration-user".into()),
        ..Default::default()
    }
}

#[tokio::test]
async fn database_migration_preserves_preview_apply_and_status_contracts() {
    let responses = [
        serde_json::json!({
            "from": "dev",
            "to": "online",
            "changes": [{"type": "add_column", "future": true}]
        }),
        serde_json::json!({
            "from": "dev",
            "to": "online",
            "task_id": "task/a b",
            "future": {"accepted": true}
        }),
        serde_json::json!({
            "task_id": "task/a b",
            "status": "applied",
            "changes_applied": 1,
            "future": {"completed_at": "later"}
        }),
    ];
    let (addr, handle, requests) = mock_server_with_requests(
        responses
            .iter()
            .map(|data| http_response(200, &format!(r#"{{"code":0,"data":{data}}}"#)))
            .collect(),
    )
    .await;
    let client = client(addr);
    let option = user();

    let preview = client
        .spark()
        .app
        .preview_db_migration("app/a b", &option)
        .await
        .unwrap();
    assert_eq!(preview.data.unwrap().as_value(), &responses[0]);

    let apply = client
        .spark()
        .app
        .apply_db_migration("app/a b", &option)
        .await
        .unwrap();
    assert_eq!(apply.data.unwrap().as_value(), &responses[1]);

    let status = client
        .spark()
        .app
        .get_db_migration_status("app/a b", "task/a b", &option)
        .await
        .unwrap();
    assert_eq!(status.data.unwrap().as_value(), &responses[2]);

    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    for request in requests.iter() {
        assert!(
            request
                .to_ascii_lowercase()
                .contains("authorization: bearer migration-user\r\n")
        );
    }
    assert_eq!(
        requests[0].lines().next().unwrap(),
        "POST /open-apis/spark/v1/apps/app%2Fa%20b/db/env_migrate HTTP/1.1"
    );
    assert_eq!(
        requests[1].lines().next().unwrap(),
        "POST /open-apis/spark/v1/apps/app%2Fa%20b/db/env_migrate HTTP/1.1"
    );
    assert_eq!(
        requests[2].lines().next().unwrap(),
        "GET /open-apis/spark/v1/apps/app%2Fa%20b/db/env_migrate_status?task_id=task%2Fa+b HTTP/1.1"
    );
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(requests[0].split_once("\r\n\r\n").unwrap().1)
            .unwrap(),
        serde_json::json!({"dry_run": true})
    );
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(requests[1].split_once("\r\n\r\n").unwrap().1)
            .unwrap(),
        serde_json::json!({"dry_run": false})
    );
    assert!(requests[2].split_once("\r\n\r\n").unwrap().1.is_empty());
    handle.abort();
}

#[tokio::test]
async fn database_migration_preserves_platform_errors() {
    let (addr, handle, requests) = mock_server_with_requests(vec![http_response(
        200,
        r#"{"code":99991672,"msg":"migration locked"}"#,
    )])
    .await;
    let error = client(addr)
        .spark()
        .app
        .apply_db_migration("app", &user())
        .await
        .unwrap_err();
    assert!(matches!(
        error,
        LarkError::Api(ref error) if error.code == 99991672 && error.msg == "migration locked"
    ));
    assert_eq!(requests.lock().unwrap().len(), 1);
    handle.abort();
}

#[tokio::test]
async fn database_migration_preserves_synchronous_apply_responses() {
    let data = serde_json::json!({
        "from": "dev",
        "to": "online",
        "status": "applied",
        "changes_applied": 2,
        "future": {"completed_at": "now"}
    });
    let (addr, handle, requests) = mock_server_with_requests(vec![http_response(
        200,
        &format!(r#"{{"code":0,"data":{data}}}"#),
    )])
    .await;
    let response = client(addr)
        .spark()
        .app
        .apply_db_migration("app", &user())
        .await
        .unwrap();
    assert_eq!(response.data.unwrap().as_value(), &data);
    assert_eq!(requests.lock().unwrap().len(), 1);
    handle.abort();
}

#[tokio::test]
async fn database_migration_apply_does_not_retry_server_timeouts() {
    let (addr, handle, requests) =
        mock_server_with_requests(vec![http_response(504, r#"{"code":0}"#)]).await;
    let error = client(addr)
        .spark()
        .app
        .apply_db_migration("app", &user())
        .await
        .unwrap_err();
    assert!(matches!(
        error,
        LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status { status: 504, .. })
    ));
    assert_eq!(requests.lock().unwrap().len(), 1);
    handle.abort();
}

#[tokio::test]
async fn database_migration_rejects_invalid_credentials_and_task_ids_without_io() {
    let (addr, handle, requests) =
        mock_server_with_requests(vec![http_response(200, r#"{"code":0,"data":{}}"#)]).await;
    let client = client(addr);
    for token in [None, Some(""), Some(" \t ")] {
        let option = RequestOption {
            user_access_token: token.map(Into::into),
            tenant_access_token: Some("tenant-must-not-be-used".into()),
            ..Default::default()
        };
        let error = client
            .spark()
            .app
            .preview_db_migration("app", &option)
            .await
            .unwrap_err();
        assert!(matches!(error, LarkError::IllegalParam(_)));
    }
    for task_id in ["", " \t "] {
        let error = client
            .spark()
            .app
            .get_db_migration_status("app", task_id, &user())
            .await
            .unwrap_err();
        assert!(matches!(error, LarkError::IllegalParam(_)));
    }
    assert!(requests.lock().unwrap().is_empty());
    handle.abort();
}

mod recovery {
    use larksuite_oapi_sdk_rs::service::spark::{DbRecoveryRequest, SparkEnvironment};
    use larksuite_oapi_sdk_rs::{AccessTokenType, ApiReq, LarkClient, LarkError, RequestOption};
    use serde_json::json;
    use tracing_subscriber::fmt::MakeWriter;

    use super::user;
    use crate::common::{
        check, http_response, http_response_with_headers, mock_server_with_requests, success,
    };

    const TARGET: &str = "2026-04-15T02:00:00Z";
    const TOKEN: &str = "migration-user";

    // Allow a second attempt so both GET retries and single-attempt POSTs are observable.
    fn client(addr: std::net::SocketAddr) -> LarkClient {
        LarkClient::builder("app", "secret")
            .base_url(format!("http://{addr}"))
            .max_attempts(2)
            .build()
            .unwrap()
    }

    #[tokio::test]
    async fn dev_creation_sends_only_the_explicit_copy_choice() {
        let (addr, server, requests) = mock_server_with_requests(vec![
            success(
                json!({"status":"initialized","environments":["dev","online"],"data_synced":false}),
            ),
            success(json!({"status":"initialized"})),
        ])
        .await;
        let sdk = client(addr);
        let app = sdk.spark().app;
        for copy in [false, true] {
            let created = app
                .create_db_dev_environment("a/%表", copy, &user())
                .await
                .unwrap();
            assert_eq!(created.status, "initialized");
            if copy {
                assert_eq!(created.data_synced, None);
                assert_eq!(created.environments, None);
            } else {
                assert_eq!(created.data_synced, Some(false));
                assert_eq!(created.environments.unwrap(), ["dev", "online"]);
            }
        }
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 2);
        for (req, copy) in requests.iter().zip([false, true]) {
            check(
                req,
                "POST /open-apis/spark/v1/apps/a%2F%25%E8%A1%A8/db_dev_init",
                TOKEN,
                Some(json!({"sync_data":copy})),
            );
        }
        server.abort();
    }

    #[tokio::test]
    async fn preview_and_apply_share_a_fixed_instant_but_use_distinct_status_queries() {
        let (addr, server, requests) = mock_server_with_requests(vec![
            success(json!({"preview_request_id":"private-id/+ ?"})),
            success(
                json!({"preview_status":"success","tables_affected":1,"estimated_seconds":0,
                "changes":[{"table":"private-orders","action":"restore_table","dropped_at":TARGET},
                           {"table":"private-orders","inserted":0,"deleted":2}]}),
            ),
            success(json!({"status":"running"})),
            success(json!({"status":"success","restore_time_sec":0})),
            success(json!({"status":"no_changes"})),
        ])
        .await;
        let sdk = client(addr);
        let app = sdk.spark().app;
        let env = SparkEnvironment::Dev;
        let request = DbRecoveryRequest::new("app/a", "2026-04-15T10:00:00+08:00")
            .unwrap()
            .env(env);
        let preview = app.preview_db_recovery(&request, &user()).await.unwrap();
        assert_eq!(preview.preview_request_id, "private-id/+ ?");
        assert!(!format!("{preview:?}").contains("private-"));
        let diff = app
            .get_db_recovery_preview_status(
                "app/a",
                &preview.preview_request_id,
                Some(env),
                &user(),
            )
            .await
            .unwrap();
        assert_eq!(diff.preview_status, "success");
        assert_eq!(diff.estimated_seconds, Some(0));
        assert_eq!(diff.tables_affected, Some(1));
        assert!(!format!("{diff:?}").contains("private-"));
        let changes = diff.changes.unwrap();
        assert_eq!(changes.len(), 2);
        assert_eq!(changes[0].action.as_deref(), Some("restore_table"));
        assert_eq!(changes[0].dropped_at.as_deref(), Some(TARGET));
        assert_eq!(changes[0].inserted, None);
        assert_eq!(changes[1].inserted, Some(0));
        assert_eq!(changes[1].deleted, Some(2));
        assert_eq!(changes[1].table, "private-orders");
        let restore = app.apply_db_recovery(&request, &user()).await.unwrap();
        assert_eq!(restore.status, "running");
        assert_eq!(restore.restore_time_sec, None);
        let status = app
            .get_db_recovery_apply_status("app/a", Some(env), &user())
            .await
            .unwrap();
        assert_eq!(status.status, "success");
        assert_eq!(status.restore_time_sec, Some(0));
        let auto = DbRecoveryRequest::new("app/a", TARGET).unwrap();
        assert_eq!(
            app.apply_db_recovery(&auto, &user()).await.unwrap().status,
            "no_changes"
        );
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 5);
        let submit = "POST /open-apis/spark/v1/apps/app%2Fa/db/env_recovery?env=dev";
        check(
            &requests[0],
            submit,
            TOKEN,
            Some(json!({"target":TARGET,"dry_run":true})),
        );
        check(
            &requests[1],
            "GET /open-apis/spark/v1/apps/app%2Fa/db/env_recovery_diff_status?env=dev&preview_request_id=private-id%2F%2B+%3F",
            TOKEN,
            None,
        );
        check(
            &requests[2],
            submit,
            TOKEN,
            Some(json!({"target":TARGET,"dry_run":false})),
        );
        check(
            &requests[3],
            "GET /open-apis/spark/v1/apps/app%2Fa/db/env_recovery_apply_status?env=dev",
            TOKEN,
            None,
        );
        check(
            &requests[4],
            "POST /open-apis/spark/v1/apps/app%2Fa/db/env_recovery",
            TOKEN,
            Some(json!({"target":TARGET,"dry_run":false})),
        );
        server.abort();
    }

    #[tokio::test]
    async fn status_reads_retry_and_preserve_failures_and_unknown_states() {
        let timeout = http_response(504, "{}");
        let (addr, server, requests) = mock_server_with_requests(vec![
            timeout.clone(),
            success(json!({"preview_status":"failed","error_message":"private-preview"})),
            timeout,
            success(json!({"status":"future","error_message":"private-restore"})),
        ])
        .await;
        let sdk = client(addr);
        let app = sdk.spark().app;
        let diff = app
            .get_db_recovery_preview_status("app", "p", None, &user())
            .await
            .unwrap();
        assert_eq!(diff.preview_status, "failed");
        assert_eq!(diff.error_message.as_deref(), Some("private-preview"));
        assert!(diff.changes.is_none());
        assert_eq!(diff.estimated_seconds, None);
        let status = app
            .get_db_recovery_apply_status("app", Some(SparkEnvironment::Online), &user())
            .await
            .unwrap();
        assert_eq!(status.status, "future");
        assert_eq!(status.error_message.as_deref(), Some("private-restore"));
        assert!(!format!("{diff:?} {status:?}").contains("private-"));
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 4);
        for req in &requests[..2] {
            check(
                req,
                "GET /open-apis/spark/v1/apps/app/db/env_recovery_diff_status?preview_request_id=p",
                TOKEN,
                None,
            );
        }
        for req in &requests[2..] {
            check(
                req,
                "GET /open-apis/spark/v1/apps/app/db/env_recovery_apply_status?env=online",
                TOKEN,
                None,
            );
        }
        server.abort();
    }

    #[tokio::test]
    async fn invalid_recovery_inputs_and_authentication_fail_before_io() {
        let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
        let sdk = client(addr);
        let mut headers = http::HeaderMap::new();
        headers.insert("authorization", "Bearer override".parse().unwrap());
        let overridden = LarkClient::builder("app", "secret")
            .base_url(format!("http://{addr}"))
            .default_headers(headers.clone())
            .build()
            .unwrap();
        let request = DbRecoveryRequest::new("app", TARGET).unwrap();
        for (sdk, opt) in [
            (&sdk, RequestOption::default()),
            (
                &sdk,
                RequestOption {
                    tenant_access_token: Some("tenant".into()),
                    ..Default::default()
                },
            ),
            (
                &sdk,
                RequestOption {
                    user_access_token: Some(" ".into()),
                    ..user()
                },
            ),
            (
                &sdk,
                RequestOption {
                    file_download: true,
                    ..user()
                },
            ),
            (
                &sdk,
                RequestOption {
                    headers: Some(headers),
                    ..user()
                },
            ),
            (&overridden, user()),
        ] {
            let app = sdk.spark().app;
            assert!(matches!(
                app.create_db_dev_environment("app", true, &opt).await,
                Err(LarkError::IllegalParam(_))
            ));
            assert!(matches!(
                app.preview_db_recovery(&request, &opt).await,
                Err(LarkError::IllegalParam(_))
            ));
            assert!(matches!(
                app.apply_db_recovery(&request, &opt).await,
                Err(LarkError::IllegalParam(_))
            ));
            assert!(matches!(
                app.get_db_recovery_preview_status("app", "p", None, &opt)
                    .await,
                Err(LarkError::IllegalParam(_))
            ));
            assert!(matches!(
                app.get_db_recovery_apply_status("app", None, &opt).await,
                Err(LarkError::IllegalParam(_))
            ));
        }
        let app = sdk.spark().app;
        for id in [" ", ".", ".."] {
            assert!(DbRecoveryRequest::new(id, TARGET).is_err());
            assert!(
                app.create_db_dev_environment(id, false, &user())
                    .await
                    .is_err()
            );
            assert!(
                app.get_db_recovery_preview_status(id, "p", None, &user())
                    .await
                    .is_err()
            );
            assert!(
                app.get_db_recovery_apply_status(id, None, &user())
                    .await
                    .is_err()
            );
        }
        for target in [
            "",
            "2h",
            "2026-02-30T10:00:00Z",
            "2026-04-15T10:00:00",
            "2026-04-15T10:00:00.4Z",
        ] {
            assert!(matches!(
                DbRecoveryRequest::new("app", target),
                Err(LarkError::IllegalParam(_))
            ));
        }
        assert!(
            app.get_db_recovery_preview_status("app", " ", None, &user())
                .await
                .is_err()
        );
        assert!(requests.lock().unwrap().is_empty());
        server.abort();
    }

    #[tokio::test]
    async fn creation_preview_and_restore_are_single_attempt_submissions() {
        let failures = [
            http_response(504, "{}"),
            http_response_with_headers(307, "Location: /redirected\r\n", ""),
            http_response(
                200,
                r#"{"code":99991663,"msg":"private-expired","error":{"log_id":"safe-id"}}"#,
            ),
        ];
        let (addr, server, requests) =
            mock_server_with_requests(failures.into_iter().cycle().take(9).collect()).await;
        let sdk = client(addr);
        let app = sdk.spark().app;
        let request = DbRecoveryRequest::new("app", TARGET).unwrap();
        for operation in 0..3 {
            for failure in 0..3 {
                let error = match operation {
                    0 => app
                        .create_db_dev_environment("app", false, &user())
                        .await
                        .unwrap_err(),
                    1 => app
                        .preview_db_recovery(&request, &user())
                        .await
                        .unwrap_err(),
                    _ => app.apply_db_recovery(&request, &user()).await.unwrap_err(),
                };
                assert_eq!(requests.lock().unwrap().len(), operation * 3 + failure + 1);
                assert!(!format!("{error:?} {error}").contains("private-"));
                match failure {
                    0 => assert!(matches!(
                        error,
                        LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status {
                            status: 504,
                            ..
                        })
                    )),
                    1 => assert!(matches!(
                        error,
                        LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status {
                            status: 307,
                            ..
                        })
                    )),
                    _ => assert!(
                        matches!(error,LarkError::Api(e) if e.code == 99991663 && e.error.as_ref().unwrap().log_id.as_deref() == Some("safe-id"))
                    ),
                }
            }
        }
        server.abort();
    }

    #[tokio::test]
    async fn missing_receipts_and_malformed_status_are_sanitized() {
        let (addr, server, requests) = mock_server_with_requests(vec![
            success(json!({"preview_request_id":" "})),
            success(json!({})),
            success(json!({"preview_status":"success","changes":[{"table":"private-x","inserted":"private-x"}]})),
            success(json!({"status":null})),
        ]).await;
        let sdk = client(addr);
        let app = sdk.spark().app;
        let request = DbRecoveryRequest::new("app", TARGET).unwrap();
        for error in [
            app.preview_db_recovery(&request, &user())
                .await
                .unwrap_err(),
            app.preview_db_recovery(&request, &user())
                .await
                .unwrap_err(),
            app.get_db_recovery_preview_status("app", "p", None, &user())
                .await
                .unwrap_err(),
            app.get_db_recovery_apply_status("app", None, &user())
                .await
                .unwrap_err(),
        ] {
            assert!(matches!(error, LarkError::Transport(_)));
            assert!(!format!("{error:?} {error}").contains("private-"));
        }
        assert_eq!(requests.lock().unwrap().len(), 4);
        server.abort();
    }

    #[tokio::test]
    async fn database_diagnostics_protect_typed_and_raw_requests() {
        static LOGS: std::sync::Mutex<Vec<u8>> = std::sync::Mutex::new(Vec::new());
        let _guard = tracing::subscriber::set_default(
            tracing_subscriber::fmt()
                .with_ansi(false)
                .with_max_level(tracing::Level::DEBUG)
                .with_writer(|| LOGS.make_writer())
                .finish(),
        );
        let rejection = http_response(
            200,
            r#"{"code":400002655,"msg":"private-message","error":{"log_id":"safe-id"}}"#,
        );
        let mut responses = vec![rejection; 5];
        responses.push(http_response(200, r#"{"code":42,"msg":"ordinary error"}"#));
        let (addr, server, requests) = mock_server_with_requests(responses).await;
        let sdk = LarkClient::builder("app", "secret")
            .base_url(format!("http://{addr}"))
            .log_req_at_debug()
            .build()
            .unwrap();
        let request = DbRecoveryRequest::new("private-app", TARGET).unwrap();
        let mut errors = vec![
            sdk.spark()
                .app
                .apply_db_recovery(&request, &user())
                .await
                .unwrap_err(),
        ];
        for (method, route) in [
            (http::Method::POST, "./db_dev_init"),
            (http::Method::POST, "db/extra/%2e%2e/env_recovery"),
            (
                http::Method::GET,
                "db/env_recovery_diff_status?preview_request_id=private-id",
            ),
            (http::Method::GET, "db/env_recovery_apply_status/"),
        ] {
            let raw = ApiReq::new(
                method,
                format!("/gateway/open-apis/spark/v1/apps/private-app/{route}"),
            );
            errors.push(
                sdk.raw_request_typed_with_token::<serde_json::Value>(
                    raw,
                    AccessTokenType::User,
                    &user(),
                )
                .await
                .unwrap_err(),
            );
        }
        for error in errors {
            assert!(!format!("{error:?} {error}").contains("private-"));
            let LarkError::Api(e) = error else {
                panic!("expected platform rejection")
            };
            assert_eq!(e.code, 400002655);
            assert_eq!(e.error.unwrap().log_id.as_deref(), Some("safe-id"));
        }
        let other = ApiReq::new(
            http::Method::GET,
            "/open-apis/spark/v1/apps/neighbor/db/env_recovery_other",
        );
        let error = sdk
            .raw_request_typed_with_token::<serde_json::Value>(
                other,
                AccessTokenType::User,
                &user(),
            )
            .await
            .unwrap_err();
        assert!(matches!(error,LarkError::Api(e) if e.msg == "ordinary error"));
        assert_eq!(requests.lock().unwrap().len(), 6);
        let logs = String::from_utf8_lossy(&LOGS.lock().unwrap()).into_owned();
        assert!(logs.contains("/open-apis/spark/v1/apps/:app_id/db/env_recovery"));
        assert!(logs.contains("/neighbor/db/env_recovery_other"));
        assert!(!logs.contains("private-"));
        assert!(!logs.contains(TARGET));
        server.abort();
    }
}
