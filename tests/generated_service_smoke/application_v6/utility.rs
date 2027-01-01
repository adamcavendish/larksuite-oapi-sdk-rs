use std::time::Duration;

use larksuite_oapi_sdk_rs::service::application::v6::{
    GrantStatus, ScopeConclusion, ScopeIdentity,
    ScopeIdentity::{Tenant, User},
    ScopeMatch,
};
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};

use super::prelude::{
    AppBadge, ApplyScopeQuery, ListApplicationV6ScopeQuery, SetAppBadgeQuery, client_for,
    http_response, http_response_with_headers, mock_server_with_gated_body,
    mock_server_with_requests,
};

// ── Application v6 ──

#[tokio::test]
async fn application_v6_utility_by_query_smoke() {
    let body = r#"{"code":0,"msg":"ok"}"#;
    let (addr, _handle, requests) = mock_server_with_requests(vec![
        http_response(200, body),
        http_response(200, body),
        http_response(200, body),
    ])
    .await;

    let client = client_for(addr);
    let badge_body = AppBadge::default();
    client
        .application_v6()
        .app_badge
        .set_by_query(
            &SetAppBadgeQuery::new(&badge_body).user_id_type("open_id"),
            &RequestOption::default(),
        )
        .await
        .unwrap();
    client
        .application_v6()
        .scope
        .apply_by_query(&ApplyScopeQuery::new(), &RequestOption::default())
        .await
        .unwrap();
    client
        .application_v6()
        .scope
        .list_by_query(
            &ListApplicationV6ScopeQuery::new(),
            &crate::common::tenant_option(),
        )
        .await
        .unwrap();

    let request = requests.lock().unwrap().join("\n");
    assert!(request.contains("POST /open-apis/application/v6/app_badge/set?"));
    assert!(request.contains("user_id_type=open_id"));
    assert!(request.contains("POST /open-apis/application/v6/scopes/apply "));
    assert!(request.contains("GET /open-apis/application/v6/scopes "));
}

#[tokio::test]
async fn scope_grants_use_one_read_only_request_for_all_identities_and_checks() {
    let body = r#"{"code":0,"data":{"scopes":[
        {"scope_name":"send","scope_type":"user","grant_status":1},
        {"scope_name":"send","scope_type":"tenant","grant_status":2},
        {"scope_name":"read","scope_type":"user","grant_status":1},
        {"scope_name":"read","scope_type":"user","grant_status":1},
        {"scope_name":"future","scope_type":"tenant","grant_status":24},
        {"scope_name":"legacy","grant_status":1},
        {"scope_name":"other","scope_type":"future","grant_status":2},
        {"scope_name":"no-status","scope_type":"tenant"},
        {"scope_name":"private-unrequested","scope_type":"tenant","grant_status":1}
    ]}}"#;
    let (addr, _server, requests) = mock_server_with_requests(vec![http_response(200, body)]).await;
    let client = client_for(addr);
    let option = RequestOption {
        tenant_access_token: Some("private-tenant".into()),
        ..Default::default()
    };
    let response = client.application_v6().scope.list(&option).await.unwrap();
    let grants = response.grants().unwrap();
    let known = grants.check_many([(User, "send"), (User, "read")]);
    assert_eq!(known.all(), ScopeMatch::Satisfied);
    assert_eq!(known.any(), ScopeMatch::Satisfied);
    assert_eq!(
        grants.check(Tenant, "send").conclusion,
        ScopeConclusion::NotGranted
    );
    assert_eq!(
        grants.check(User, "send").conclusion,
        ScopeConclusion::Granted
    );
    assert_eq!(
        grants.check(User, "read").conclusion,
        ScopeConclusion::Granted
    );
    assert_eq!(
        grants.check(Tenant, "read").conclusion,
        ScopeConclusion::NotListed
    );
    assert_eq!(
        grants.check(Tenant, "legacy").conclusion,
        ScopeConclusion::UnknownIdentity
    );
    assert_eq!(
        grants.check(User, "other").conclusion,
        ScopeConclusion::UnknownIdentity
    );
    assert_eq!(
        grants.check(Tenant, "no-status").conclusion,
        ScopeConclusion::MissingStatus
    );
    assert_eq!(
        grants.check(Tenant, "future").conclusion,
        ScopeConclusion::UnknownStatus
    );
    let entries = response.data.as_ref().unwrap().scopes.as_deref().unwrap();
    assert_eq!(entries[4].grant(), Some(GrantStatus::Unknown(24)));
    assert_eq!(
        serde_json::to_value(&entries[4]).unwrap()["grant_status"],
        24
    );
    assert_eq!(entries[6].identity(), None);
    assert_eq!(
        serde_json::to_value(&entries[6]).unwrap()["scope_type"],
        "future"
    );
    let report = grants.check_many([(Tenant, "send"), (User, "read"), (Tenant, "future")]);
    assert_eq!(report.any(), ScopeMatch::Satisfied);
    assert_eq!(report.all(), ScopeMatch::Unsatisfied);
    assert_eq!(report.checks()[1].name, "read");
    assert!(!format!("{response:?} {report:?} {grants:?} {entries:?}").contains("private-"));
    for name in ["", "   ", " send"] {
        let invalid = grants.check_many([(User, name)]);
        assert_eq!(invalid.checks()[0].conclusion, ScopeConclusion::InvalidName);
        assert_eq!(invalid.any(), ScopeMatch::Unknown);
    }
    for (identity, name, any, all) in [
        (User, "read", ScopeMatch::Satisfied, ScopeMatch::Unknown),
        (Tenant, "send", ScopeMatch::Unknown, ScopeMatch::Unsatisfied),
        (Tenant, "read", ScopeMatch::Unknown, ScopeMatch::Unsatisfied),
    ] {
        let mixed = grants.check_many([(Tenant, "future"), (identity, name)]);
        assert_eq!(mixed.any(), any);
        assert_eq!(mixed.all(), all);
    }
    assert_eq!(grants.check_many([]).any(), ScopeMatch::Unknown);
    assert_eq!(grants.check_many([]).all(), ScopeMatch::Unknown);
    let sent = requests.lock().unwrap();
    assert_eq!(sent.len(), 1);
    crate::common::check(
        &sent[0],
        "GET /open-apis/application/v6/scopes",
        "private-tenant",
        None,
    );
}

#[tokio::test]
async fn incomplete_and_conflicting_scope_records_are_independent_of_order() {
    let mut records = vec![
        serde_json::json!({"scope_name":"send","scope_type":"tenant","grant_status":1}),
        serde_json::json!({"scope_name":"send","scope_type":"tenant","grant_status":2}),
        serde_json::json!({"scope_name":"send","scope_type":"user","grant_status":1}),
        serde_json::json!({"scope_type":"tenant","grant_status":2}),
        serde_json::json!({"scope_name":"mixed","scope_type":"user","grant_status":1}),
        serde_json::json!({"scope_name":"mixed","scope_type":"user","grant_status":77}),
        serde_json::json!({"scope_name":"partial","scope_type":"tenant","grant_status":1}),
        serde_json::json!({"scope_name":"partial","scope_type":"tenant"}),
    ];
    for _ in 0..2 {
        let response = crate::common::success(serde_json::json!({"scopes":records}));
        let (addr, _server, _) = mock_server_with_requests(vec![response]).await;
        let response = client_for(addr)
            .application_v6()
            .scope
            .list(&crate::common::tenant_option())
            .await
            .unwrap();
        let grants = response.grants().unwrap();
        let result = grants.check_many([
            (ScopeIdentity::Tenant, "send"),
            (ScopeIdentity::Tenant, "read"),
        ]);
        assert_eq!(result.checks()[0].conclusion, ScopeConclusion::Conflicting);
        assert_eq!(result.checks()[1].conclusion, ScopeConclusion::MissingName);
        assert_eq!(result.all(), ScopeMatch::Unknown);
        assert_eq!(result.any(), ScopeMatch::Unknown);
        assert_eq!(
            grants.check(ScopeIdentity::User, "send").conclusion,
            ScopeConclusion::Granted
        );
        assert_eq!(
            grants.check(ScopeIdentity::User, "mixed").conclusion,
            ScopeConclusion::UnknownStatus
        );
        assert_eq!(
            grants.check(ScopeIdentity::Tenant, "partial").conclusion,
            ScopeConclusion::MissingStatus
        );
        records.reverse();
    }
}

#[tokio::test]
async fn only_an_explicit_empty_scope_list_yields_a_negative_report() {
    let (addr, _server, requests) = mock_server_with_requests(vec![
        http_response(200, r#"{"code":0}"#),
        http_response(200, r#"{"code":0,"data":{}}"#),
        http_response(200, r#"{"code":0,"data":{"scopes":null}}"#),
        http_response(200, r#"{"code":0,"data":{"scopes":[]}}"#),
    ])
    .await;
    let client = client_for(addr);
    let app = client.application_v6();
    let option = crate::common::tenant_option();
    for expected in ["data", "data.scopes", "data.scopes"] {
        let response = app.scope.list(&option).await.unwrap();
        assert!(
            matches!(response.grants(), Err(LarkError::MissingResponseField { field, status: Some(200), .. }) if field == expected)
        );
    }
    let response = app.scope.list(&option).await.unwrap();
    let report = response
        .grants()
        .unwrap()
        .check_many([(ScopeIdentity::User, "read")]);
    assert_eq!(report.checks()[0].conclusion, ScopeConclusion::NotListed);
    assert_eq!(report.any(), ScopeMatch::Unsatisfied);
    assert_eq!(report.all(), ScopeMatch::Unsatisfied);
    let sent = requests.lock().unwrap();
    assert_eq!(sent.len(), 4);
    assert!(
        sent.iter()
            .all(|r| r.starts_with("GET /open-apis/application/v6/scopes "))
    );
}

#[tokio::test]
async fn scope_list_failures_keep_the_query_diagnostics_without_echoes() {
    let (addr, _server, requests) = mock_server_with_requests(
        [403, 200]
            .map(|status| {
                http_response_with_headers(
                    status,
                    "Content-Type: application/json\r\nX-Tt-Logid: safe-log\r\n",
                    r#"{"code":212100,"msg":"private-application","data":{"scopes":[]}}"#,
                )
            })
            .to_vec(),
    )
    .await;
    let client = client_for(addr);
    for status in [403, 200] {
        let error = client
            .application_v6()
            .scope
            .list(&crate::common::tenant_option())
            .await
            .unwrap_err();
        assert_eq!(error.api_code(), Some(212100));
        assert_eq!(error.status(), Some(status));
        assert_eq!(error.log_id(), Some("safe-log"));
        assert!(!format!("{error} {error:?}").contains("private-"));
    }
    assert_eq!(requests.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn scope_queries_require_a_tenant_and_a_complete_response() {
    let (addr, server, requests, _hold) = mock_server_with_gated_body(
        200,
        "Content-Type: application/json\r\n",
        r#"{"code":0,"data":{"scopes":["#,
        vec!["]}}"],
    )
    .await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .disable_token_cache()
        .max_attempts(1)
        .timeout(Duration::from_millis(350))
        .build()
        .unwrap();
    let app = client.application_v6();
    for option in [
        RequestOption::default(),
        RequestOption {
            user_access_token: Some("private-user".into()),
            ..Default::default()
        },
    ] {
        assert!(app.scope.list(&option).await.is_err());
    }
    assert!(requests.lock().unwrap().is_empty());
    let error = app
        .scope
        .list(&crate::common::tenant_option())
        .await
        .unwrap_err();
    assert!(error.is_timeout(), "{error:?}");
    server.abort();
    assert_eq!(requests.lock().unwrap().len(), 1);
}
