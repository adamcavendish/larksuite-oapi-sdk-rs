mod common;

use std::net::SocketAddr;
use std::sync::{Mutex, Once};

use common::{
    check, http_response, http_response_with_headers, mock_server_with_requests, success,
};
use larksuite_oapi_sdk_rs::service::spark::{
    SparkAnalyticsDevice, SparkAnalyticsGranularity, SparkAnalyticsMetric, SparkAnalyticsQuery,
    SparkLogLevel, SparkLogSearchQuery, SparkMetric, SparkMetricInterval, SparkMetricsQuery,
    SparkResolveStackTraceRequest, SparkStackFrame, SparkTraceSearchQuery,
};
use larksuite_oapi_sdk_rs::{
    AccessTokenType, ApiReq, LarkClient, LarkError, ReqBody, RequestOption,
};
use serde_json::json;
use tracing_subscriber::fmt::MakeWriter;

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
        .base_url(format!("http://{addr}"))
        .log_req_at_debug()
        .build()
        .unwrap()
}

fn user() -> RequestOption {
    RequestOption {
        user_access_token: Some("spark-user".into()),
        ..Default::default()
    }
}

const START: i64 = 1_782_209_472_123_456_789;
const CURSOR: &str = " cursor +/== ";

#[tokio::test]
async fn log_search_keeps_exact_times_filters_and_opaque_cursor_in_json() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"logItems":[
            {"id":"LOG1","traceID":"trace-1","timestampNs":START.to_string(),
             "severityText":"ERROR","message":"timeout","durationMs":"99.5",
             "module":"frontend","user_id":"ou_1",
             "attributes":[{"key":"exception","value":{"reason":"slow"}}]},
            {"log_id":"LOG2","timestamp_ns":START + 1,"level":"WARN","body":{"text":"slow"}}
        ],"nextPageToken":CURSOR,"hasMore":true})),
        success(json!({"log_items":[],"page_token":"terminal","has_more":false})),
    ])
    .await;
    let client = client(addr);
    let app = client.spark().app;
    let query = SparkLogSearchQuery::new("app/a b")
        .start_timestamp_ns(START)
        .end_timestamp_ns(START + 1)
        .levels(&[SparkLogLevel::Warn, SparkLogLevel::Error])
        .keyword("timeout")
        .trace_ids(&["trace-1"])
        .user_ids(&["ou_1"])
        .modules(&["frontend"])
        .pages(&["/home"])
        .apis(&["/api/orders"])
        .min_duration_ms(0)
        .max_duration_ms(100)
        .page_size(2);
    let first = app
        .search_logs(&query, &user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(first.items.len(), 2);
    assert_eq!(first.items[0].log_id.as_deref(), Some("LOG1"));
    assert_eq!(first.items[0].trace_id.as_deref(), Some("trace-1"));
    assert_eq!(first.items[0].level(), Some("ERROR"));
    assert_eq!(first.items[0].message.as_deref(), Some("timeout"));
    assert_eq!(first.items[0].duration_ms, Some(99.5));
    assert_eq!(first.items[0].module.as_deref(), Some("frontend"));
    assert_eq!(first.items[0].user_id.as_deref(), Some("ou_1"));
    assert_eq!(
        first.items[0].timestamp_ns.as_deref(),
        Some("1782209472123456789")
    );
    assert_eq!(
        first.items[0].attributes.as_ref().unwrap()[0]["value"]["reason"],
        "slow"
    );
    assert_eq!(
        first.items[1].timestamp_ns.as_deref(),
        Some("1782209472123456790")
    );
    assert_eq!(first.items[1].level(), Some("WARN"));
    assert_eq!(first.items[1].body.as_ref().unwrap()["text"], "slow");
    assert_eq!(first.next_page_token(), Some(CURSOR));
    let last = app
        .search_logs(&query.page_token(first.next_page_token()), &user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert!(last.items.is_empty());
    assert_eq!(last.page_token.as_deref(), Some("terminal"));
    assert!(last.next_page_token().is_none());

    let mut body = json!({
        "app_env":"runtime","limit":2,
        "start_timestamp_ns":"1782209472123456789","end_timestamp_ns":"1782209472123456790",
        "filter":{"levels":["WARN","ERROR"],"keyword":"timeout","trace_ids":["trace-1"],
            "user_ids":["ou_1"],"modules":["frontend"],"pages":["/home"],"apis":["/api/orders"],
            "min_duration_ms":0,"max_duration_ms":100}
    });
    let route = "POST /open-apis/spark/v1/apps/app%2Fa%20b/search_logs";
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    check(&requests[0], route, "spark-user", Some(body.clone()));
    body["page_token"] = json!(CURSOR);
    check(&requests[1], route, "spark-user", Some(body));
    server.abort();
}

#[tokio::test]
async fn exact_log_lookup_reads_arrays_without_resolving_stacks() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(
            200,
            r#"{"code":0,"data":[{"logId":"L","level":"ERROR","attributes":{
            "commit_id":"c","source_map_file_prefix":"maps/",
            "frames":[{"file":"main.js","line":1,"column":2}]
        }}],"has_more":true,"next_page_token":"next"}"#,
        ),
        http_response(200, r#" [ {"log_id":"L","body":"text"} ]"#),
        success(json!({"items":[]})),
    ])
    .await;
    let client = client(addr);
    let app = client.spark().app;
    let query = SparkLogSearchQuery::new("app");
    let lookup = query.log_ids(&["L"]).page_size(1);
    let first = app
        .search_logs(&lookup, &user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(first.next_page_token(), Some("next"));
    assert_eq!(first.items[0].log_id.as_deref(), Some("L"));
    assert_eq!(
        first.items[0].attributes.as_ref().unwrap()["commit_id"],
        "c"
    );
    let bare = app
        .search_logs(&lookup, &user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(bare.items[0].body.as_ref().unwrap().as_str(), Some("text"));
    assert_eq!(bare.next_page_token(), None);
    app.search_logs(&query, &user()).await.unwrap();
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    let route = "POST /open-apis/spark/v1/apps/app/search_logs";
    check(
        &requests[0],
        route,
        "spark-user",
        Some(json!({"app_env":"runtime","limit":1,"filter":{"log_ids":["L"]}})),
    );
    check(
        &requests[2],
        route,
        "spark-user",
        Some(json!({"app_env":"runtime","limit":50})),
    );
    server.abort();
}

#[tokio::test]
async fn trace_search_keeps_summaries_and_individual_spans_in_server_order() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"traceItems":[{
            "traceID":"tr","startTimeNs":START.to_string(),"userID":"ou_1",
            "rootSpan":"gateway","durationMs":123.5,"spanCount":2,"status":"OK"
        }],"pageToken":CURSOR,"hasMore":true})),
        success(json!({"span_items":[
            {"traceId":"tr","spanId":"child","parentSpanId":"root","spanName":"handler"},
            {"trace_id":"tr","span_id":"root","name":"gateway"}
        ],"has_more":false})),
    ])
    .await;
    let client = client(addr);
    let app = client.spark().app;
    let query = SparkTraceSearchQuery::new("app")
        .trace_ids(&["tr"])
        .root_span("gateway")
        .user_ids(&["ou_1"])
        .start_timestamp_ns(START)
        .page_size(100);
    let first = app
        .search_traces(&query, &user())
        .await
        .unwrap()
        .data
        .unwrap();
    let item = &first.items[0];
    assert_eq!(item.trace_id.as_deref(), Some("tr"));
    assert_eq!(item.root_span.as_deref(), Some("gateway"));
    assert_eq!(item.user_id.as_deref(), Some("ou_1"));
    assert_eq!(item.duration_ms, Some(123.5));
    assert_eq!(item.span_count, Some(2));
    let next = query.page_token(first.next_page_token());
    let last = app
        .search_traces(&next, &user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(last.items.len(), 2);
    assert_eq!(last.items[0].parent_span_id, last.items[1].span_id);
    assert_eq!(last.items[0].name.as_deref(), Some("handler"));
    assert_eq!(last.next_page_token(), None);
    let mut body = json!({"app_env":"runtime","limit":100,"start_timestamp_ns":START.to_string(),
        "filter":{"keyword":"gateway","trace_ids":["tr"],"user_ids":["ou_1"]}});
    let route = "POST /open-apis/spark/v1/apps/app/search_traces";
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    check(&requests[0], route, "spark-user", Some(body.clone()));
    body["page_token"] = json!(CURSOR);
    check(&requests[1], route, "spark-user", Some(body));
    server.abort();
}

#[tokio::test]
async fn get_trace_accepts_direct_and_wrapped_details() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(
            json!({"traceDetail":{"traceID":"tr","isBreak":true,"spanItems":[{
                "traceID":"tr","spanID":"child","parentSpanID":"root","startTimeNs":START
            }]}}),
        ),
        success(
            json!({"is_break":false,"spans":[{"trace_id":"tr","name":"gateway",
            "start_time_unix_nano":START.to_string(),"endTimeUnixNano":START+1,
            "attributes":[{"key":"duration_ms","value":"0.01"}]}]}),
        ),
        success(json!({"trace":{"trace_id":"tr","spans":[]}})),
    ])
    .await;
    let client = client(addr);
    let app = client.spark().app;
    let option = user();
    let wrapped = app
        .get_trace("app", "tr", &option)
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(wrapped.trace_id.as_deref(), Some("tr"));
    assert_eq!(wrapped.is_break, Some(true));
    assert_eq!(wrapped.spans[0].span_id.as_deref(), Some("child"));
    assert_eq!(wrapped.spans[0].parent_span_id.as_deref(), Some("root"));
    let direct = app
        .get_trace("app", "tr", &option)
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(direct.is_break, Some(false));
    assert_eq!(direct.trace_id.as_deref(), Some("tr"));
    let span = &direct.spans[0];
    assert_eq!(span.start_time_ns.as_deref(), Some("1782209472123456789"));
    assert_eq!(span.end_time_ns.as_deref(), Some("1782209472123456790"));
    assert_eq!(span.attributes.as_ref().unwrap()[0]["value"], "0.01");
    let empty = app
        .get_trace("app", "tr", &option)
        .await
        .unwrap()
        .data
        .unwrap();
    assert!(empty.spans.is_empty());
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    for request in &*requests {
        check(
            request,
            "POST /open-apis/spark/v1/apps/app/trace",
            "spark-user",
            Some(json!({"trace_id":"tr","app_env":"runtime"})),
        );
    }
    server.abort();
}

#[tokio::test]
async fn invalid_filters_ids_and_credentials_fail_before_transport() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = client(addr);
    let app = client.spark().app;
    let logs = SparkLogSearchQuery::new("app");
    let traces = SparkTraceSearchQuery::new("app");
    let analytics = SparkAnalyticsQuery::new("app", &[SparkAnalyticsMetric::PageView], 1, 2);
    let metrics = SparkMetricsQuery::new("app", &[SparkMetric::CpuUsage], 1, 2);
    let frames = [SparkStackFrame::new("main.js", 1, 1)];
    let stack = SparkResolveStackTraceRequest::new("app", "c", "maps/", &frames);
    let mut headers = http::HeaderMap::new();
    headers.insert("authorization", "Bearer override".parse().unwrap());
    for option in [
        RequestOption::default(),
        RequestOption {
            tenant_access_token: Some("tenant".into()),
            ..Default::default()
        },
        RequestOption {
            user_access_token: Some(" ".into()),
            ..Default::default()
        },
        RequestOption {
            file_download: true,
            ..user()
        },
        RequestOption {
            headers: Some(headers),
            ..user()
        },
    ] {
        for err in [
            app.search_logs(&logs, &option).await.unwrap_err(),
            app.search_traces(&traces, &option).await.unwrap_err(),
            app.get_trace("app", "trace", &option).await.unwrap_err(),
            app.resolve_stack_trace(&stack, &option).await.unwrap_err(),
            app.query_metrics(&metrics, &option).await.unwrap_err(),
        ] {
            assert!(matches!(err, LarkError::IllegalParam(_)));
        }
        if option.tenant_access_token.is_none() {
            assert!(matches!(
                app.query_analytics(&analytics, &option).await,
                Err(LarkError::IllegalParam(_))
            ));
        }
    }
    let option = user();
    for err in [
        app.search_logs(&SparkLogSearchQuery::new(".."), &option)
            .await
            .unwrap_err(),
        app.search_logs(&logs.min_duration_ms(1).max_duration_ms(0), &option)
            .await
            .unwrap_err(),
        app.search_logs(&logs.page_size(0), &option)
            .await
            .unwrap_err(),
        app.search_traces(&traces.page_size(101), &option)
            .await
            .unwrap_err(),
        app.search_traces(&traces.start_timestamp_ns(10).end_timestamp_ns(9), &option)
            .await
            .unwrap_err(),
        app.search_traces(&SparkTraceSearchQuery::new(" "), &option)
            .await
            .unwrap_err(),
        app.get_trace("app", "  ", &option).await.unwrap_err(),
        app.get_trace(".", "tr", &option).await.unwrap_err(),
        app.query_metrics(&SparkMetricsQuery::new("app", &[], 1, 2), &option)
            .await
            .unwrap_err(),
        app.query_metrics(
            &SparkMetricsQuery::new("app", &[SparkMetric::CpuUsage], 2, 1),
            &option,
        )
        .await
        .unwrap_err(),
        app.query_metrics(
            &SparkMetricsQuery::new("..", &[SparkMetric::CpuUsage], 1, 2),
            &option,
        )
        .await
        .unwrap_err(),
    ] {
        assert!(matches!(err, LarkError::IllegalParam(_)));
    }
    for query in [
        SparkAnalyticsQuery::new(" ", &[SparkAnalyticsMetric::ActiveUser], 1, 2),
        SparkAnalyticsQuery::new("..", &[SparkAnalyticsMetric::PageView], 1, 2),
        SparkAnalyticsQuery::new("app", &[], 1, 2),
        SparkAnalyticsQuery::new("app", &[SparkAnalyticsMetric::NewUser], 2, 1),
    ] {
        assert!(matches!(
            app.query_analytics(&query, &option).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

#[tokio::test]
async fn runtime_diagnostics_hide_app_ids_filters_and_payloads_but_keep_error_ids() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"items":[{"message":"private-log"}]})),
        success(json!({"items":[{"root_span":"private-span"}]})),
        success(json!({"trace_detail":{"trace_id":"private-trace"}})),
        http_response_with_headers(
            200,
            "Content-Type: application/json\r\nX-Request-Id: safe-id\r\n",
            r#"{"code":123,"msg":"private-echo","data":[{"message":"private-data"}]}"#,
        ),
        http_response(403, r#"[{"message":"private-denied"}]"#),
        http_response(200, r#"{"code":0,"data":{"logItems":"private-log-error"}}"#),
        http_response(
            200,
            r#"{"code":0,"data":{"traceItems":"private-search-error"}}"#,
        ),
        http_response(200, r#"{"code":0,"data":{"spans":"private-detail-error"}}"#),
    ])
    .await;
    let client = client(addr);
    let app = client.spark().app;
    let option = user();
    let logs = SparkLogSearchQuery::new("private-app")
        .keyword("private-query")
        .page_token("private-token");
    let traces = SparkTraceSearchQuery::new("private-app").user_ids(&["private-user"]);
    assert_eq!(
        app.search_logs(&logs, &option)
            .await
            .unwrap()
            .data
            .unwrap()
            .items[0]
            .message
            .as_deref(),
        Some("private-log")
    );
    app.search_traces(&traces, &option).await.unwrap();
    app.get_trace("private-app", "private-trace", &option)
        .await
        .unwrap();
    let rejected = app.search_logs(&logs, &option).await.unwrap_err();
    assert!(!format!("{rejected:?}").contains("private-"));
    let LarkError::Api(error) = rejected else {
        panic!("expected business error")
    };
    assert_eq!(error.code, 123);
    assert_eq!(error.error.unwrap().log_id.as_deref(), Some("safe-id"));
    for error in [
        app.search_logs(&logs, &option).await.unwrap_err(),
        app.search_logs(&logs, &option).await.unwrap_err(),
        app.search_traces(&traces, &option).await.unwrap_err(),
        app.get_trace("private-app", "private-trace", &option)
            .await
            .unwrap_err(),
    ] {
        assert!(matches!(error, LarkError::Transport(_)));
        assert!(!format!("{error:?}").contains("private-"));
    }
    assert_eq!(requests.lock().unwrap().len(), 8);
    let text = String::from_utf8_lossy(&LOGS.lock().unwrap()).into_owned();
    for route in ["search_logs", "search_traces", "trace"] {
        let url = format!("url=http://{addr}/open-apis/spark/v1/apps/:app_id/{route}");
        for event in ["lark.request method=", "lark.response"] {
            assert!(
                text.lines()
                    .any(|line| line.contains(event) && line.contains(&url)),
                "missing {event} for {route}: {text}"
            );
        }
    }
    assert!(!text.contains("private-"));
    server.abort();
}

#[tokio::test]
async fn raw_runtime_paths_use_the_same_redaction_without_matching_other_operations() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(200, r#"{"code":123,"msg":"private-error"}"#),
        http_response(200, r#"{"code":456,"msg":"ordinary error"}"#),
    ])
    .await;
    let client = client(addr);
    let mut raw = ApiReq::new(
        http::Method::POST,
        "/open-apis/spark/v1/apps/private-path/%2e%2e/open-apis/trace/?x=private-query",
    );
    raw.body = Some(ReqBody::json(&json!({"trace_id":"private-id"})).unwrap());
    let err = client
        .raw_request_typed_with_token::<serde_json::Value>(raw, AccessTokenType::User, &user())
        .await
        .unwrap_err();
    assert!(!format!("{err:?}").contains("private-"));
    assert!(matches!(err, LarkError::Api(e) if e.code == 123));

    let other = ApiReq::new(
        http::Method::POST,
        "/open-apis/spark/v1/apps/app/trace_extra",
    );
    let err = client
        .raw_request_typed_with_token::<serde_json::Value>(other, AccessTokenType::User, &user())
        .await
        .unwrap_err();
    assert!(matches!(err, LarkError::Api(e) if e.code == 456 && e.msg == "ordinary error"));
    assert_eq!(requests.lock().unwrap().len(), 2);
    assert!(!String::from_utf8_lossy(&LOGS.lock().unwrap()).contains("private-"));
    server.abort();
}

#[tokio::test]
async fn resolves_only_the_supplied_frames_and_keeps_original_source_paths() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"source_stack":[
            {"file":"src/App.tsx","line":42,"column":7,"function":"render"},
            {"file_name":"src/request.ts","line":9,"column":88}
        ]})),
        success(json!({"sourceStack":[{"fileName":"src/index.ts","functionName":"main"}]})),
        success(json!({"frames":[]})),
    ])
    .await;
    let client = client(addr);
    let app = client.spark().app;
    let frames = [
        SparkStackFrame::new("https://cdn.example/main.js?key=x#part", 3348, 540585)
            .function("render"),
        SparkStackFrame::new("chunk.js#v1", 9, 88),
    ];
    let request =
        SparkResolveStackTraceRequest::new("app/a b", "commit_1", "client/assets/", &frames);
    let result = app
        .resolve_stack_trace(&request.tenant_id("110564"), &user())
        .await
        .unwrap();
    let stack = result.data.unwrap();
    assert_eq!(stack.frames.len(), 2);
    let first = &stack.frames[0];
    assert_eq!(first.file_name.as_deref(), Some("src/App.tsx"));
    assert_eq!((first.line, first.column), (Some(42), Some(7)));
    assert_eq!(first.function.as_deref(), Some("render"));
    assert_eq!(stack.frames[1].file_name.as_deref(), Some("src/request.ts"));
    assert!(stack.frames[1].function.is_none());

    let next = app
        .resolve_stack_trace(&request, &user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(next.frames[0].file_name.as_deref(), Some("src/index.ts"));
    assert_eq!(next.frames[0].function.as_deref(), Some("main"));
    let empty = app
        .resolve_stack_trace(&request, &user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert!(empty.frames.is_empty());

    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    let route = "POST /open-apis/spark/v1/apps/app%2Fa%20b/resolve_stack_trace";
    let mut body = json!({
        "commit_id":"commit_1", "source_map_file_prefix":"client/assets/",
        "frames":[
            {"file_name":"main.js","line":3348,"column":540585,"function":"render"},
            {"file_name":"chunk.js","line":9,"column":88}
        ]
    });
    check(&requests[1], route, "spark-user", Some(body.clone()));
    body["tenant_id"] = json!("110564");
    check(&requests[0], route, "spark-user", Some(body));
    server.abort();
}

#[tokio::test]
async fn invalid_source_map_metadata_or_frames_never_send_a_partial_stack() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = client(addr);
    let app = client.spark().app;
    let frame = SparkStackFrame::new("main.js", 1, 1);
    let frames = [frame];
    let missing_file = [frame, SparkStackFrame::new("assets/?token=x", 1, 2)];
    let missing_line = [SparkStackFrame::new("main.js", 0, 1)];
    let missing_column = [SparkStackFrame::new("main.js", 1, 0)];
    for request in [
        SparkResolveStackTraceRequest::new("..", "c", "maps/", &frames),
        SparkResolveStackTraceRequest::new("app", " ", "maps/", &frames),
        SparkResolveStackTraceRequest::new("app", "c", " ", &frames),
        SparkResolveStackTraceRequest::new("app", "c", "maps/", &[]),
        SparkResolveStackTraceRequest::new("app", "c", "maps/", &missing_file),
        SparkResolveStackTraceRequest::new("app", "c", "maps/", &missing_line),
        SparkResolveStackTraceRequest::new("app", "c", "maps/", &missing_column),
    ] {
        let error = app
            .resolve_stack_trace(&request, &user())
            .await
            .unwrap_err();
        assert!(matches!(error, LarkError::IllegalParam(_)));
    }
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

#[tokio::test]
async fn stack_diagnostics_hide_source_locations_and_preserve_platform_codes() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"source_stack":[{"file":"private-source.ts"}]})),
        http_response_with_headers(
            200,
            "Content-Type: application/json\r\nX-Request-Id: safe-stack-id\r\n",
            r#"{"code":999,"msg":"private-error","data":{"source_stack":"invalid"}}"#,
        ),
        http_response(
            200,
            r#"{"code":0,"data":{"source_stack":"private-malformed"}}"#,
        ),
        http_response(403, "private-denied"),
        http_response(200, r#"{"code":456,"msg":"private-raw-error"}"#),
    ])
    .await;
    let client = client(addr);
    let app = client.spark().app;
    let frames = [SparkStackFrame::new("private-main.js", 3, 1).function("private-function")];
    let request = SparkResolveStackTraceRequest::new(
        "private-app",
        "private-commit",
        "private-prefix",
        &frames,
    )
    .tenant_id("private-tenant");
    let response = app.resolve_stack_trace(&request, &user()).await.unwrap();
    assert_eq!(
        response.data.unwrap().frames[0].file_name.as_deref(),
        Some("private-source.ts")
    );
    let err = app
        .resolve_stack_trace(&request, &user())
        .await
        .unwrap_err();
    assert!(!format!("{err:?}").contains("private-"));
    let LarkError::Api(error) = err else {
        panic!("expected a platform error")
    };
    assert_eq!(error.code, 999);
    assert_eq!(
        error.error.unwrap().log_id.as_deref(),
        Some("safe-stack-id")
    );
    for _ in 0..2 {
        let err = app
            .resolve_stack_trace(&request, &user())
            .await
            .unwrap_err();
        assert!(matches!(err, LarkError::Transport(_)));
        assert!(!format!("{err:?}").contains("private-"));
    }

    let mut raw = ApiReq::new(
        http::Method::POST,
        "/open-apis/spark/v1/apps/private-id/resolve_stack_trace/?x=private-query",
    );
    raw.body = Some(ReqBody::json(&request).unwrap());
    let err = client
        .raw_request_typed_with_token::<serde_json::Value>(raw, AccessTokenType::User, &user())
        .await
        .unwrap_err();
    assert!(!format!("{err:?}").contains("private-"));
    assert!(matches!(err, LarkError::Api(e) if e.code == 456));
    assert_eq!(requests.lock().unwrap().len(), 5);
    let text = String::from_utf8_lossy(&LOGS.lock().unwrap()).into_owned();
    let url = format!("url=http://{addr}/open-apis/spark/v1/apps/:app_id/resolve_stack_trace");
    for event in ["lark.request method=", "lark.response"] {
        assert!(
            text.lines()
                .any(|line| line.contains(event) && line.contains(&url))
        );
    }
    assert!(!text.contains("private-"));
    server.abort();
}

#[tokio::test]
async fn metrics_use_seconds_and_keep_named_series_in_server_order() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({
        "series":[
            {"name":"client_api_request_error_count","points":[
                {"timestamp":1782208800,"value":2},
                {"timestamp":1782208860,"value":null}
            ]},
            {"metricName":"client_api_request_count","dimensions":{"page":"/home"},
             "dataPoints":[{"timestampSec":"1782208800","value":10}]}
        ]
    }))])
    .await;
    let client = client(addr);
    let query = SparkMetricsQuery::new(
        "app/a b",
        &[SparkMetric::RequestCount, SparkMetric::RequestErrorCount],
        1782208800,
        1782208860,
    )
    .pages(&["/home", "/orders"])
    .apis(&["/api/orders"]);
    let data = client
        .spark()
        .app
        .query_metrics(&query, &user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert!(data.points.is_empty());
    assert_eq!(data.series.len(), 2);
    let errors = &data.series[0];
    assert_eq!(
        errors.metric_name.as_deref(),
        Some("client_api_request_error_count")
    );
    assert_eq!(errors.points[0].timestamp, 1782208800);
    assert_eq!(errors.points[0].value.as_ref().unwrap().as_u64(), Some(2));
    assert!(errors.points[1].value.is_none());
    let total = &data.series[1];
    assert_eq!(
        total.metric_name.as_deref(),
        Some("client_api_request_count")
    );
    assert_eq!(total.dimensions.as_ref().unwrap()["page"], "/home");
    assert_eq!(total.points[0].timestamp, 1782208800);
    assert_eq!(total.points[0].value.as_ref().unwrap().as_u64(), Some(10));
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    check(
        &requests[0],
        "POST /open-apis/spark/v1/apps/app%2Fa%20b/query_metrics_data",
        "spark-user",
        Some(json!({
            "metric_names":["client_api_request_count","client_api_request_error_count"],
            "start_timestamp":"1782208800","end_timestamp":"1782208860",
            "down_sample":"1m","need_pack_lack_point":false,
            "filter":{"pages":["/home","/orders"],"apis":["/api/orders"]}
        })),
    );
    server.abort();
}

#[tokio::test]
async fn metrics_select_intervals_at_range_boundaries_and_allow_overrides() {
    let cases = [
        (0, "1m", None),
        (21600, "1m", None),
        (21601, "1h", None),
        (604800, "1h", None),
        (604801, "1d", None),
        (604801, "1m", Some(SparkMetricInterval::Minute)),
        (60, "1h", Some(SparkMetricInterval::Hour)),
        (60, "1d", Some(SparkMetricInterval::Day)),
    ];
    let (addr, server, requests) =
        mock_server_with_requests(vec![success(json!({})); cases.len()]).await;
    let client = client(addr);
    let app = client.spark().app;
    for (duration, _, interval) in cases {
        let mut query = SparkMetricsQuery::new(
            "app",
            &[SparkMetric::LatencyP50, SparkMetric::LatencyP99],
            100,
            100 + duration,
        );
        if let Some(interval) = interval {
            query = query.down_sample(interval);
        }
        let data = app
            .query_metrics(&query, &user())
            .await
            .unwrap()
            .data
            .unwrap();
        assert!(data.series.is_empty() && data.points.is_empty());
    }
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), cases.len());
    for (request, (duration, interval, _)) in requests.iter().zip(cases) {
        check(
            request,
            "POST /open-apis/spark/v1/apps/app/query_metrics_data",
            "spark-user",
            Some(json!({
                "metric_names":["client_api_request_latency_p50","client_api_request_latency_p99"],
                "start_timestamp":"100","end_timestamp":(100 + duration).to_string(),
                "need_pack_lack_point":false,"down_sample":interval
            })),
        );
    }
    server.abort();
}

#[tokio::test]
async fn metrics_keep_flat_readings_dimensions_and_gaps_without_zero_filling() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"points":[
            {"timestamp":123,"dimensions":{"page":"/home"},
             "values":[{"metric_name":"client_api_request_count","value":12}]},
            {"timestamp":123,"tags":[{"key":"page","value":"/settings"}],
             "valueMap":{"total":0,"error":null}}
        ]})),
        success(json!({"items":[{"ts":"123","values":[0.125]}]})),
        success(json!({"items":[{"label":"memory","data_points":[{"time":123,"value":12345}]}]})),
        success(json!({"dataPoints":[{"timestamp":123,"cpu":0.75}]})),
    ])
    .await;
    let client = client(addr);
    let app = client.spark().app;
    let query = SparkMetricsQuery::new(
        "app",
        &[SparkMetric::RequestCount, SparkMetric::RequestErrorCount],
        120,
        180,
    );
    let data = app
        .query_metrics(&query, &user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(data.points.len(), 2);
    assert!(data.series.is_empty());
    assert_eq!(data.points[0].dimensions.as_ref().unwrap()["page"], "/home");
    let readings = data.points[0].values.as_ref().unwrap();
    assert_eq!(readings.as_array().unwrap().len(), 1);
    assert_eq!(readings[0]["value"], 12);
    assert_eq!(
        data.points[1].dimensions.as_ref().unwrap()[0]["value"],
        "/settings"
    );
    assert_eq!(
        data.points[1].values.as_ref().unwrap().as_value(),
        &json!({"total":0,"error":null})
    );

    let cpu = SparkMetricsQuery::new("app", &[SparkMetric::CpuUsage], 120, 180).apis(&["/ping"]);
    let memory = SparkMetricsQuery::new("app", &[SparkMetric::MemoryUsage], 120, 180);
    let data = app
        .query_metrics(&cpu, &user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(data.points[0].timestamp, 123);
    assert_eq!(data.points[0].values.as_ref().unwrap()[0], 0.125);
    let data = app
        .query_metrics(&memory, &user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(data.series[0].label.as_deref(), Some("memory"));
    assert_eq!(
        data.series[0].points[0].value.as_ref().unwrap().as_u64(),
        Some(12345)
    );
    let data = app
        .query_metrics(&cpu, &user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(data.points[0].extra["cpu"].as_f64(), Some(0.75));
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 4);
    let route = "POST /open-apis/spark/v1/apps/app/query_metrics_data";
    check(
        &requests[1],
        route,
        "spark-user",
        Some(json!({
            "metric_names":["cpu_usage"],"start_timestamp":"120","end_timestamp":"180",
            "need_pack_lack_point":false,"down_sample":"1m","filter":{"apis":["/ping"]}
        })),
    );
    check(
        &requests[2],
        route,
        "spark-user",
        Some(json!({
            "metric_names":["mem_usage"],"start_timestamp":"120","end_timestamp":"180",
            "need_pack_lack_point":false,"down_sample":"1m"
        })),
    );
    server.abort();
}

#[tokio::test]
async fn metric_diagnostics_hide_filters_and_preserve_container_errors() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"points":[{"timestamp":123,"dimensions":{"api":"private-result"}}]})),
        http_response_with_headers(
            200,
            "Content-Type: application/json\r\nX-Request-Id: metric-id\r\n",
            r#"{"code":400002655,"msg":"private-container","data":{"series":"invalid"}}"#,
        ),
        http_response(
            200,
            r#"{"code":0,"data":{"points":[{"timestamp":"private-invalid"}]}}"#,
        ),
        http_response(403, "private-denied"),
        http_response(200, r#"{"code":456,"msg":"private-raw-error"}"#),
    ])
    .await;
    let client = client(addr);
    let app = client.spark().app;
    let query = SparkMetricsQuery::new("private-app", &[SparkMetric::LatencyP99], 120, 180)
        .pages(&["private-page"])
        .apis(&["private-api"]);
    let data = app
        .query_metrics(&query, &user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(
        data.points[0].dimensions.as_ref().unwrap()["api"],
        "private-result"
    );
    let err = app.query_metrics(&query, &user()).await.unwrap_err();
    assert!(!format!("{err:?}").contains("private-"));
    let LarkError::Api(error) = err else {
        panic!("expected platform error")
    };
    assert_eq!(error.code, 400002655);
    assert_eq!(error.error.unwrap().log_id.as_deref(), Some("metric-id"));
    for _ in 0..2 {
        let err = app.query_metrics(&query, &user()).await.unwrap_err();
        assert!(matches!(err, LarkError::Transport(_)));
        assert!(!format!("{err:?}").contains("private-"));
    }
    let mut raw = ApiReq::new(
        http::Method::POST,
        "/open-apis/spark/v1/apps/private-app/query_metrics_data/?x=private-query",
    );
    raw.body = Some(ReqBody::json(&json!({"filter":{"pages":["private-raw"]}})).unwrap());
    let err = client
        .raw_request_typed_with_token::<serde_json::Value>(raw, AccessTokenType::User, &user())
        .await
        .unwrap_err();
    assert!(!format!("{err:?}").contains("private-"));
    assert!(matches!(err, LarkError::Api(e) if e.code == 456));
    assert_eq!(requests.lock().unwrap().len(), 5);
    let text = String::from_utf8_lossy(&LOGS.lock().unwrap()).into_owned();
    let url = format!("url=http://{addr}/open-apis/spark/v1/apps/:app_id/query_metrics_data");
    for event in ["lark.request method=", "lark.response"] {
        assert!(
            text.lines()
                .any(|line| line.contains(event) && line.contains(&url))
        );
    }
    assert!(!text.contains("private-"));
    server.abort();
}

#[tokio::test]
async fn analytics_preserve_nanoseconds_and_server_order_for_user_series() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({
        "series": [
            {"metric_type":"TOTAL_USER","points":[
                {"timestamp_ns":1782209472123456790_i64,"value":20},
                {"timestamp_ns":"1782209472123456789","value":null}
            ]},
            {"metric_type":"ACTIVE_USER","dimensions":{"page":"/home"},
             "points":[{"timestamp_ns":START,"value":0}]},
            {"metric_type":"FUTURE_METRIC","points":[]}
        ]
    }))])
    .await;
    let client = client(addr);
    let query = SparkAnalyticsQuery::new(
        "app/a b",
        &[
            SparkAnalyticsMetric::ActiveUser,
            SparkAnalyticsMetric::NewUser,
            SparkAnalyticsMetric::TotalUser,
        ],
        START,
        START + 1,
    )
    .granularity(SparkAnalyticsGranularity::Week);
    let data = client
        .spark()
        .app
        .query_analytics(&query, &user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert!(data.points.is_empty());
    assert_eq!(data.series.len(), 3);
    let total = &data.series[0];
    assert_eq!(total.metric_type.as_deref(), Some("TOTAL_USER"));
    assert_eq!(total.points[0].timestamp_ns, START + 1);
    assert_eq!(total.points[0].value.as_ref().unwrap().as_u64(), Some(20));
    assert_eq!(total.points[1].timestamp_ns, START);
    assert!(total.points[1].value.is_none());
    let active = &data.series[1];
    assert_eq!(active.metric_type.as_deref(), Some("ACTIVE_USER"));
    assert_eq!(active.dimensions.as_ref().unwrap()["page"], "/home");
    assert_eq!(active.points[0].value.as_ref().unwrap().as_u64(), Some(0));
    assert_eq!(data.series[2].metric_type.as_deref(), Some("FUTURE_METRIC"));
    assert!(data.series[2].points.is_empty());
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    check(
        &requests[0],
        "POST /open-apis/spark/v1/apps/app%2Fa%20b/query_analytics_data",
        "spark-user",
        Some(json!({
            "metric_types":["ACTIVE_USER","NEW_USER","TOTAL_USER"],
            "start_timestamp_ns":"1782209472123456789",
            "end_timestamp_ns":"1782209472123456790",
            "time_aggregation_unit":"WEEK","need_pack_lack_point":false
        })),
    );
    server.abort();
}

#[tokio::test]
async fn analytics_filter_page_views_and_keep_flat_readings_without_filling_gaps() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"items":[
            {"timestamp_ns":"123","dimensions":{"page":"/orders"},
             "values":{"desktop":0,"mobile":null}},
            {"timestampNs":123,"tags":[{"key":"page","value":"/home"}],
             "valueMap":{"desktop":2},"other":3}
        ]})),
        success(json!({"items":[{"metricType":"PAGE_VIEW","dataPoints":[
            {"time_ns":"123","value":21}
        ]}]})),
        success(json!({"data_points":[{"ts":123,"values":[1,null,3]}]})),
        success(json!({})),
    ])
    .await;
    let client = client(addr);
    let app = client.spark().app;
    let query = SparkAnalyticsQuery::new("app", &[SparkAnalyticsMetric::PageView], 123, 123);
    let data = app
        .query_analytics(&query, &user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert!(data.series.is_empty());
    assert_eq!(data.points.len(), 2);
    assert_eq!(data.points[0].timestamp_ns, 123);
    assert_eq!(
        data.points[0].dimensions.as_ref().unwrap()["page"],
        "/orders"
    );
    assert_eq!(
        data.points[0].values.as_ref().unwrap().as_value(),
        &json!({"desktop":0,"mobile":null})
    );
    assert_eq!(
        data.points[1].dimensions.as_ref().unwrap()[0]["value"],
        "/home"
    );
    assert_eq!(
        data.points[1].values.as_ref().unwrap().as_value(),
        &json!({"desktop":2})
    );
    assert_eq!(data.points[1].extra["other"].as_u64(), Some(3));

    let desktop = query
        .page(" /orders ")
        .device_type(SparkAnalyticsDevice::Desktop)
        .granularity(SparkAnalyticsGranularity::Month);
    let data = app
        .query_analytics(&desktop, &user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(data.series[0].metric_type.as_deref(), Some("PAGE_VIEW"));
    assert_eq!(
        data.series[0].points[0].value.as_ref().unwrap().as_u64(),
        Some(21)
    );
    let mobile = query.page("  ").device_type(SparkAnalyticsDevice::Mobile);
    let data = app
        .query_analytics(&mobile, &user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(
        data.points[0].values.as_ref().unwrap().as_value(),
        &json!([1, null, 3])
    );
    let data = app
        .query_analytics(&query.page("/home"), &user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert!(data.series.is_empty() && data.points.is_empty());
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 4);
    for (request, (unit, filter)) in requests.iter().zip([
        ("DAY", None),
        (
            "MONTH",
            Some(json!({"page":"/orders","device_types":["desktop"]})),
        ),
        ("DAY", Some(json!({"device_types":["mobile"]}))),
        ("DAY", Some(json!({"page":"/home"}))),
    ]) {
        let mut body = json!({
            "metric_types":["PAGE_VIEW"], "start_timestamp_ns":"123","end_timestamp_ns":"123",
            "time_aggregation_unit":unit, "need_pack_lack_point":false
        });
        if let Some(filter) = filter {
            body["filter"] = filter;
        }
        check(
            request,
            "POST /open-apis/spark/v1/apps/app/query_analytics_data",
            "spark-user",
            Some(body),
        );
    }
    server.abort();
}

#[tokio::test]
async fn analytics_redact_typed_and_raw_requests_and_keep_error_ids() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"points":[{"timestamp_ns":123,"dimensions":{"page":"private-result"}}]})),
        http_response_with_headers(
            200,
            "Content-Type: application/json\r\nX-Request-Id: analytics-id\r\n",
            r#"{"code":400002655,"msg":"private-container","data":{"series":"invalid"}}"#,
        ),
        http_response(
            200,
            r#"{"code":0,"data":{"items":[{"timestamp_ns":"private-invalid"}]}}"#,
        ),
        http_response(403, "private-denied"),
        http_response(200, r#"{"code":456,"msg":"private-raw-error"}"#),
    ])
    .await;
    let client = client(addr);
    let app = client.spark().app;
    let query = SparkAnalyticsQuery::new("private-app", &[SparkAnalyticsMetric::PageView], 0, 123)
        .page("/private-page");
    let data = app
        .query_analytics(&query, &user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(
        data.points[0].dimensions.as_ref().unwrap()["page"],
        "private-result"
    );
    let err = app.query_analytics(&query, &user()).await.unwrap_err();
    assert!(!format!("{err:?} {err}").contains("private-"));
    let LarkError::Api(error) = err else {
        panic!("expected platform error")
    };
    assert_eq!(error.code, 400002655);
    assert_eq!(error.error.unwrap().log_id.as_deref(), Some("analytics-id"));
    for _ in 0..2 {
        let err = app.query_analytics(&query, &user()).await.unwrap_err();
        assert!(matches!(err, LarkError::Transport(_)));
        assert!(!format!("{err:?} {err}").contains("private-"));
    }
    let mut raw = ApiReq::new(
        http::Method::POST,
        "/gateway/open-apis/spark/v1/apps/ignored/%2e%2e/private-app/query_analytics_data/?x=private-query",
    );
    raw.body = Some(ReqBody::json(&json!({"filter":{"page":"private-raw"}})).unwrap());
    let err = client
        .raw_request_typed_with_token::<serde_json::Value>(raw, AccessTokenType::User, &user())
        .await
        .unwrap_err();
    assert!(!format!("{err:?} {err}").contains("private-"));
    assert!(matches!(err, LarkError::Api(e) if e.code == 456));
    assert_eq!(requests.lock().unwrap().len(), 5);
    let text = String::from_utf8_lossy(&LOGS.lock().unwrap()).into_owned();
    let url = format!("url=http://{addr}/open-apis/spark/v1/apps/:app_id/query_analytics_data");
    for event in ["lark.request method=", "lark.response"] {
        assert!(
            text.lines()
                .any(|line| line.contains(event) && line.contains(&url))
        );
    }
    assert!(!text.contains("private-"));
    server.abort();
}

mod cache {
    use larksuite_oapi_sdk_rs::service::spark::{SparkCacheKey, SparkEnvironment};
    use larksuite_oapi_sdk_rs::{
        AccessTokenType, ApiReq, LarkClient, LarkError, ReqBody, RequestOption,
    };
    use serde_json::json;

    use super::common::{
        check, http_response, http_response_with_headers, mock_server_with_requests, success,
    };
    use super::{LOGS, client, user};

    #[tokio::test]
    async fn lookup_preserves_key_and_value_bytes_and_distinguishes_misses() {
        let value = r#" { "name": "private-payload" } "#;
        let (addr, server, requests) = mock_server_with_requests(vec![
            success(json!({"env":"online","exists":" TrUe ","ttl_ms":"272000","value":value})),
            success(json!({"env":"dev","exists":true,"ttl_ms":0,"value":""})),
            success(json!({"exists":false,"ttl_ms":123,"value":"private-stale"})),
            success(json!({"exists":"false"})),
        ])
        .await;
        let sdk = client(addr);
        let cache = sdk.spark().cache;
        let key = SparkCacheKey::new("app/a %中", " user:+/中?&= ");
        let hit = cache.get(&key, &user()).await.unwrap();
        assert_eq!(hit.env.as_deref(), Some("online"));
        assert!(hit.exists);
        assert_eq!(hit.ttl_ms, Some(272000));
        assert_eq!(hit.value(), Some(value));
        assert!(!format!("{hit:?}").contains("private-"));
        assert_eq!(
            json!(hit),
            json!({"env":"online","exists":true,"ttl_ms":272000})
        );
        let empty = cache
            .get(&key.env(SparkEnvironment::Dev), &user())
            .await
            .unwrap();
        assert!(empty.exists);
        assert_eq!(empty.value(), Some(""));
        assert_eq!(empty.ttl_ms, Some(0));
        for _ in 0..2 {
            let miss = cache.get(&key, &user()).await.unwrap();
            assert!(!miss.exists);
            assert_eq!(miss.value(), None);
            assert_eq!(miss.ttl_ms, None);
        }
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 4);
        for (request, env) in requests.iter().zip(["", "env=dev&", "", ""]) {
            check(
                request,
                &format!(
                    "GET /open-apis/spark/v1/apps/app%2Fa%20%25%E4%B8%AD/cache?{env}key=+user%3A%2B%2F%E4%B8%AD%3F%26%3D+"
                ),
                "spark-user",
                None,
            );
        }
        assert!(!String::from_utf8_lossy(&LOGS.lock().unwrap()).contains("private-"));
        server.abort();
    }

    #[tokio::test]
    async fn deleting_one_key_and_clearing_an_environment_have_distinct_requests_and_counts() {
        let (addr, server, requests) = mock_server_with_requests(vec![
            success(json!({"env":"online","deleted_key_count":"1"})),
            success(json!({"env":"dev","deleted_key_count":0})),
            success(json!({"env":"dev","deleted_key_count":"128"})),
            success(json!({})),
        ])
        .await;
        let sdk = client(addr);
        let cache = sdk.spark().cache;
        let key = SparkCacheKey::new("app/a", " k:1& ");
        let deleted = cache
            .delete(&key.env(SparkEnvironment::Online), &user())
            .await
            .unwrap();
        assert_eq!(deleted.deleted_key_count, Some(1));
        assert_eq!(deleted.env.as_deref(), Some("online"));
        let absent = cache.delete(&key, &user()).await.unwrap();
        assert_eq!(absent.deleted_key_count, Some(0));
        assert_eq!(absent.env.as_deref(), Some("dev"));
        let cleared = cache
            .clear("app/a", Some(SparkEnvironment::Dev), &user())
            .await
            .unwrap();
        assert_eq!(cleared.deleted_key_count, Some(128));
        assert_eq!(cleared.env.as_deref(), Some("dev"));
        let unknown = cache.clear("app/a", None, &user()).await.unwrap();
        assert_eq!(unknown.deleted_key_count, None);
        assert_eq!(unknown.env, None);

        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 4);
        check(
            &requests[0],
            "DELETE /open-apis/spark/v1/apps/app%2Fa/cache?env=online&key=+k%3A1%26+",
            "spark-user",
            None,
        );
        check(
            &requests[1],
            "DELETE /open-apis/spark/v1/apps/app%2Fa/cache?key=+k%3A1%26+",
            "spark-user",
            None,
        );
        let clear = "POST /open-apis/spark/v1/apps/app%2Fa/cache/clear";
        check(
            &requests[2],
            clear,
            "spark-user",
            Some(json!({"env":"dev"})),
        );
        check(&requests[3], clear, "spark-user", Some(json!({})));
        server.abort();
    }

    #[tokio::test]
    async fn invalid_targets_and_credentials_never_reach_the_cache() {
        let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
        let sdk = client(addr);
        let mut headers = http::HeaderMap::new();
        headers.insert("Authorization", "Bearer override".parse().unwrap());
        let overridden = LarkClient::builder("app", "secret")
            .base_url(format!("http://{addr}"))
            .default_headers(headers.clone())
            .build()
            .unwrap();
        let key = SparkCacheKey::new("app_a", "key");
        for (client, option) in [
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
                    headers: Some(headers),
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
            (&overridden, user()),
        ] {
            let cache = client.spark().cache;
            assert!(matches!(
                cache.get(&key, &option).await,
                Err(LarkError::IllegalParam(_))
            ));
            assert!(matches!(
                cache.delete(&key, &option).await,
                Err(LarkError::IllegalParam(_))
            ));
            assert!(matches!(
                cache.clear("app_a", None, &option).await,
                Err(LarkError::IllegalParam(_))
            ));
        }
        let cache = sdk.spark().cache;
        for (app, name) in [
            (" ", "k"),
            (".", "k"),
            ("..", "k"),
            ("app_a", ""),
            ("app_a", "  "),
        ] {
            let key = SparkCacheKey::new(app, name);
            assert!(matches!(
                cache.get(&key, &user()).await,
                Err(LarkError::IllegalParam(_))
            ));
            assert!(matches!(
                cache.delete(&key, &user()).await,
                Err(LarkError::IllegalParam(_))
            ));
        }
        assert!(matches!(
            cache.clear("..", None, &user()).await,
            Err(LarkError::IllegalParam(_))
        ));
        assert!(requests.lock().unwrap().is_empty());
        server.abort();
    }

    #[tokio::test]
    async fn only_reads_retry_and_writes_never_follow_redirects_or_refresh_tokens() {
        let timeout = http_response_with_headers(
            504,
            "X-Request-Id: safe-timeout\r\n",
            r#"{"code":123,"msg":"private-timeout"}"#,
        );
        let redirect = http_response_with_headers(307, "Location: /redirected\r\n", "");
        let expired = http_response(
            200,
            r#"{"code":99991663,"msg":"private-expired","error":{"log_id":"safe-expired"}}"#,
        );
        let (addr, server, requests) = mock_server_with_requests(vec![
            timeout.clone(),
            success(json!({"exists":true,"value":"hit"})),
            timeout.clone(),
            redirect.clone(),
            expired.clone(),
            timeout,
            redirect,
            expired,
            success(json!({})),
        ])
        .await;
        let sdk = client(addr);
        let cache = sdk.spark().cache;
        let key = SparkCacheKey::new("private-app", "private-key");
        assert!(cache.get(&key, &user()).await.unwrap().exists);
        assert_eq!(requests.lock().unwrap().len(), 2);
        for clear in [false, true] {
            for status in [504, 307, 200] {
                let error = if clear {
                    cache
                        .clear("private-app", Some(SparkEnvironment::Dev), &user())
                        .await
                } else {
                    cache.delete(&key, &user()).await
                }
                .unwrap_err();
                assert!(!format!("{error:?} {error}").contains("private-"));
                match status {
                    504 => {
                        assert!(matches!(
                            error,
                            LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status {
                                status: 504,
                                ..
                            })
                        ));
                        assert!(error.to_string().contains("safe-timeout"));
                    }
                    307 => assert!(matches!(
                        error,
                        LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status {
                            status: 307,
                            ..
                        })
                    )),
                    _ => {
                        let LarkError::Api(error) = error else {
                            panic!("expected token rejection")
                        };
                        assert_eq!(error.code, 99991663);
                        assert_eq!(error.error.unwrap().log_id.as_deref(), Some("safe-expired"));
                    }
                }
            }
        }
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 8);
        assert!(
            requests[..2]
                .iter()
                .all(|request| request.starts_with("GET "))
        );
        assert!(
            requests[2..5]
                .iter()
                .all(|request| request.starts_with("DELETE "))
        );
        assert!(
            requests[5..]
                .iter()
                .all(|request| request.starts_with("POST "))
        );
        server.abort();
    }

    #[tokio::test]
    async fn malformed_data_is_not_a_miss_or_zero_removals() {
        let (addr, server, requests) = mock_server_with_requests(vec![
            success(json!(null)),
            success(json!({})),
            success(json!({"exists":"private-invalid"})),
            success(json!({"exists":true,"ttl_ms":"private-invalid"})),
            success(json!({"deleted_key_count":-1})),
            success(json!({"deleted_key_count":"private-invalid"})),
        ])
        .await;
        let sdk = client(addr);
        let cache = sdk.spark().cache;
        let key = SparkCacheKey::new("app_x", "key");
        let mut errors = Vec::new();
        for _ in 0..4 {
            errors.push(cache.get(&key, &user()).await.unwrap_err());
        }
        errors.push(cache.delete(&key, &user()).await.unwrap_err());
        errors.push(cache.clear("app_x", None, &user()).await.unwrap_err());
        for error in errors {
            assert!(matches!(
                error,
                LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::InvalidResponse { .. })
                    | LarkError::MissingResponseField { .. }
                    | LarkError::InvalidResponseField { .. }
            ));
            assert!(!format!("{error:?} {error}").contains("private-"));
        }
        assert_eq!(requests.lock().unwrap().len(), 6);
        server.abort();
    }

    #[tokio::test]
    async fn typed_and_raw_diagnostics_omit_cache_data_and_preserve_rejection_ids() {
        let rejection = http_response_with_headers(
            403,
            "X-Request-Id: safe-id\r\n",
            r#"{"code":400002655,"msg":"private-echo","data":{"value":"private-secret"}}"#,
        );
        let mut responses = vec![rejection; 6];
        responses.push(http_response(200, r#"{"code":456,"msg":"ordinary error"}"#));
        let (addr, server, requests) = mock_server_with_requests(responses).await;
        let sdk = client(addr);
        let cache = sdk.spark().cache;
        let key = SparkCacheKey::new("private-app", "private-key");
        let mut errors = vec![
            cache.get(&key, &user()).await.unwrap_err(),
            cache.delete(&key, &user()).await.unwrap_err(),
            cache.clear("private-app", None, &user()).await.unwrap_err(),
        ];
        for (method, path) in [
            (
                http::Method::GET,
                "/gateway/open-apis/spark/v1/apps/private-app/./cache?key=private-key",
            ),
            (
                http::Method::DELETE,
                "/gateway/open-apis/spark/v1/apps/private-app/cache/?key=private-key",
            ),
            (
                http::Method::POST,
                "/gateway/open-apis/spark/v1/apps/private-app/cache/extra/%2e%2e/clear",
            ),
        ] {
            let mut raw = ApiReq::new(method, path);
            if raw.http_method == http::Method::POST {
                raw.body = Some(ReqBody::json(&json!({"env":"private-input"})).unwrap());
            }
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
            let LarkError::Api(error) = error else {
                panic!("expected rejection")
            };
            assert_eq!(error.code, 400002655);
            assert_eq!(error.error.unwrap().log_id.as_deref(), Some("safe-id"));
        }
        let other = ApiReq::new(
            http::Method::GET,
            "/open-apis/spark/v1/apps/neighbor/cache_info",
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
        assert_eq!(requests.lock().unwrap().len(), 7);
        let logs = String::from_utf8_lossy(&LOGS.lock().unwrap()).into_owned();
        assert!(logs.contains("/open-apis/spark/v1/apps/:app_id/cache/clear"));
        assert!(logs.contains("/neighbor/cache_info"));
        assert!(!logs.contains("private-"));
        server.abort();
    }
}

#[tokio::test]
async fn app_usage_uses_seconds_and_query_analytics_keeps_nanoseconds_for_tenants() {
    use larksuite_oapi_sdk_rs::service::spark::SparkUsageRange;
    let (addr,server,requests)=mock_server_with_requests(vec![
        success(json!({"active_users":{"value":"10","prev_value":"20","diff":"-10","ratio":-0.5},"signups":{"value":"0"}})),
        success(json!({"total":1.75,"total_enterprise":1,"total_personal":0.75,"points":[
            {"timestamp":"1717286400","credit_usage":1.75,"credit_usage_enterprise":1,"credit_usage_personal":0.75}]})),
        success(json!({"points":[]})),
    ]).await;
    let api = client(addr);
    let app = api.spark().app;
    let tenant = RequestOption {
        tenant_access_token: Some("tenant".into()),
        ..Default::default()
    };
    let range = SparkUsageRange::new(1717286400, 1717372800);
    assert!(app.analytics_overview("..", range, &user()).await.is_err());
    assert!(
        app.credit_usage("app", SparkUsageRange::new(10, 9), &tenant)
            .await
            .is_err()
    );
    let overview = app
        .analytics_overview("a/b%中", range, &user())
        .await
        .unwrap()
        .data
        .unwrap();
    let users = overview.active_users.unwrap();
    assert_eq!(users.value.as_deref(), Some("10"));
    assert_eq!(users.prev_value.as_deref(), Some("20"));
    assert_eq!(users.diff.as_deref(), Some("-10"));
    assert_eq!(users.ratio, Some(-0.5));
    assert!(overview.page_views.is_none());
    let credits = app
        .credit_usage("a/b", SparkUsageRange::new(0, 0), &tenant)
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(credits.total, Some(1.75));
    assert_eq!(credits.total_enterprise, Some(1.0));
    let days = credits.points.unwrap();
    assert_eq!(days[0].timestamp.as_deref(), Some("1717286400"));
    assert_eq!(days[0].credit_usage_personal, Some(0.75));
    let query = SparkAnalyticsQuery::new(
        "a/b",
        &[SparkAnalyticsMetric::PageView],
        1_000_000_000,
        2_000_000_000,
    );
    app.query_analytics(&query, &tenant).await.unwrap();
    server.abort();
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    check(
        &requests[0],
        "GET /open-apis/spark/v1/apps/a%2Fb%25%E4%B8%AD/analytics/overview?end_time=1717372800&start_time=1717286400",
        "spark-user",
        None,
    );
    check(
        &requests[1],
        "GET /open-apis/spark/v1/apps/a%2Fb/credit_usage?end_time=0&start_time=0",
        "tenant",
        None,
    );
    check(
        &requests[2],
        "POST /open-apis/spark/v1/apps/a%2Fb/query_analytics_data",
        "tenant",
        Some(
            json!({"metric_types":["PAGE_VIEW"],"start_timestamp_ns":"1000000000","end_timestamp_ns":"2000000000","time_aggregation_unit":"DAY","need_pack_lack_point":false}),
        ),
    );
}
