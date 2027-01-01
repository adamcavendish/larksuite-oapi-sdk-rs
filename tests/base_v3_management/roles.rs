use super::*;
use larksuite_oapi_sdk_rs::service::base::v3::{BaseRoleConfig, BaseRoleType};

#[tokio::test]
async fn role_reads_accept_direct_and_nested_data_and_keep_future_fields() {
    let role = json!({
        "role_id":"rol_x","role_type":"system_role","role_name":"Admin",
        "base_rule_map":{"copy":false},"table_rule_map":{"Orders":{"perm":"read_only"}},
        "future":42
    });
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(504, ""),
        success(json!({"code":0,"data":[{"role_id":"rol_x"}]})),
        success(json!(json!({"code":0,"data":role.to_string()}).to_string())),
        success(role.clone()),
        success(json!([role])),
    ])
    .await;
    let sdk = client(addr);
    let roles = sdk.base_v3().role();
    let summaries = roles.list("b/?", &user()).await.unwrap().data.unwrap();
    assert_eq!(summaries[0].role_id.as_deref(), Some("rol_x"));
    assert!(summaries[0].rules.base_rule_map.is_none());
    for detail in [
        roles
            .get("b", "rol/#", &tenant())
            .await
            .unwrap()
            .data
            .unwrap(),
        roles
            .get("b", "rol_x", &user())
            .await
            .unwrap()
            .data
            .unwrap(),
        roles
            .list("b", &user())
            .await
            .unwrap()
            .data
            .unwrap()
            .remove(0),
    ] {
        assert_eq!(detail.role_type.as_deref(), Some("system_role"));
        assert_eq!(
            detail.rules.base_rule_map.unwrap().get("copy"),
            Some(&false)
        );
        assert_eq!(
            detail.rules.table_rule_map.unwrap()["Orders"]["perm"],
            "read_only"
        );
        assert_eq!(detail.extra["future"].as_i64(), Some(42));
        assert!(!detail.extra.contains_key("table_rule_map"));
    }
    let req = requests.lock().unwrap();
    assert_eq!(req.len(), 5);
    for r in &req[..2] {
        check_request(
            r,
            "GET /open-apis/base/v3/bases/b%2F%3F/roles",
            "user",
            None,
        );
    }
    check_request(
        &req[2],
        "GET /open-apis/base/v3/bases/b/roles/rol%2F%23",
        "tenant",
        None,
    );
    server.abort();
}

#[tokio::test]
async fn custom_roles_and_delta_updates_do_not_implicitly_toggle_permissions() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"code":0,"data":{"role_id":"rol1"}})),
        success(json!({"code":0,"message":"ok"})),
        success(Value::Null),
        success(json!("")),
        http_response(200, r#"{"code":0}"#),
    ])
    .await;
    let sdk = client(addr);
    let base = sdk.base_v3();
    let roles = base.role();
    let mut body = BaseRoleConfig::custom("Reviewer").permission("copy", false);
    body.rules.dashboard_rule_map =
        Some([("Finance".into(), json!({"perm":"read_only"}).into())].into());
    let created = roles
        .create("b", &body, &user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(created.role_id.as_deref(), Some("rol1"));
    let delta = BaseRoleConfig::new("Editor", BaseRoleType::Editor).permission("download", false);
    let updated = roles
        .update("b", "rol/editor", &delta, &tenant())
        .await
        .unwrap();
    assert!(updated.success() && updated.data.is_none());
    assert!(roles.delete("b", "rol1", &user()).await.unwrap().success());
    assert!(
        base.set_advanced_permissions("b", true, &tenant())
            .await
            .unwrap()
            .success()
    );
    assert!(
        base.set_advanced_permissions("b", false, &user())
            .await
            .unwrap()
            .success()
    );
    let req = requests.lock().unwrap();
    assert_eq!(req.len(), 5);
    check_request(
        &req[0],
        "POST /open-apis/base/v3/bases/b/roles",
        "user",
        Some(json!({
            "role_name":"Reviewer","role_type":"custom_role","base_rule_map":{"copy":false},
            "dashboard_rule_map":{"Finance":{"perm":"read_only"}}
        })),
    );
    check_request(
        &req[1],
        "PUT /open-apis/base/v3/bases/b/roles/rol%2Feditor",
        "tenant",
        Some(json!({
            "role_name":"Editor","role_type":"editor","base_rule_map":{"download":false}
        })),
    );
    check_request(
        &req[2],
        "DELETE /open-apis/base/v3/bases/b/roles/rol1",
        "user",
        None,
    );
    check_request(
        &req[3],
        "PUT /open-apis/base/v3/bases/b/advperm/enable?enable=true",
        "tenant",
        None,
    );
    check_request(
        &req[4],
        "PUT /open-apis/base/v3/bases/b/advperm/enable?enable=false",
        "user",
        None,
    );
    server.abort();
}

#[tokio::test]
async fn inner_rejections_are_errors_even_for_empty_responses() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response_with_headers(
            200,
            "Content-Type: application/json\r\nX-Request-Id: safe-id\r\n",
            r#"{"code":0,"data":"{\"code\":50001,\"message\":\"private-role\"}"}"#,
        ),
        success(json!({"code":190002,"data":{"role_id":"private-id"}})),
        http_response(
            200,
            r#"{"code":999,"msg":"private-error","data":"invalid"}"#,
        ),
        success(json!({"code":"private-bad-code","data":{}})),
        success(json!({"code":0,"data":"private-malformed"})),
    ])
    .await;
    let sdk = client(addr);
    let base = sdk.base_v3();
    let roles = base.role();
    let opt = tenant();
    for (err, expected) in [
        (roles.get("b", "id", &opt).await.unwrap_err(), 50001),
        (
            base.set_advanced_permissions("b", false, &opt)
                .await
                .unwrap_err(),
            190002,
        ),
        (roles.delete("b", "id", &opt).await.unwrap_err(), 999),
    ] {
        assert!(!format!("{err:?}").contains("private-"));
        let LarkError::Api(api) = err else {
            panic!("expected API error")
        };
        assert_eq!(api.code, expected);
        if expected == 50001 {
            assert_eq!(api.error.unwrap().log_id.as_deref(), Some("safe-id"));
        }
    }
    for _ in 0..2 {
        let err = roles.list("b", &opt).await.unwrap_err();
        assert!(matches!(
            err,
            LarkError::InvalidResponseField { field: "data", .. }
        ));
        assert!(!format!("{err:?}").contains("private-"));
    }
    assert_eq!(requests.lock().unwrap().len(), 5);
    server.abort();
}

#[tokio::test]
async fn role_validation_precedes_io_and_mutations_are_single_attempt() {
    let (addr, server, requests) = mock_server_with_requests(vec![http_response(504, "")]).await;
    let sdk = client(addr);
    let base = sdk.base_v3();
    let roles = base.role();
    let opt = user();
    let config = BaseRoleConfig::custom("Reviewer").permission("copy", true);
    let mut bad = config.clone();
    bad.rules.table_rule_map = Some([("Orders".into(), json!(true).into())].into());
    for err in [
        roles
            .create(
                "b",
                &BaseRoleConfig::new("Reader", BaseRoleType::Reader),
                &opt,
            )
            .await
            .unwrap_err(),
        roles
            .create("b", &BaseRoleConfig::custom(" "), &opt)
            .await
            .unwrap_err(),
        roles.update("b", "rol", &bad, &opt).await.unwrap_err(),
        roles.get("b", "..", &opt).await.unwrap_err(),
        roles.delete("b", " ", &opt).await.unwrap_err(),
        base.set_advanced_permissions(".", false, &opt)
            .await
            .unwrap_err(),
    ] {
        assert!(matches!(err, LarkError::IllegalParam(_)));
    }
    assert!(requests.lock().unwrap().is_empty());
    for err in [
        roles.create("b", &config, &opt).await.unwrap_err(),
        roles.update("b", "rol", &config, &opt).await.unwrap_err(),
        roles.delete("b", "rol", &opt).await.unwrap_err(),
        base.set_advanced_permissions("b", false, &opt)
            .await
            .unwrap_err(),
    ] {
        assert!(matches!(
            err,
            LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status { status: 504, .. })
        ));
    }
    assert_eq!(requests.lock().unwrap().len(), 4);
    server.abort();
}

#[tokio::test]
async fn raw_role_diagnostics_hide_role_configuration_and_identifiers() {
    check_redaction(&[
        (Method::GET, "bases/private-base/roles"),
        (Method::POST, "bases/private-base/roles"),
        (Method::GET, "bases/open-apis/roles/private-role"),
        (Method::PUT, "bases/private-base/roles/private-role"),
        (Method::DELETE, "bases/private-base/roles/open-apis"),
        (Method::PUT, "bases/private-base/advperm/enable"),
    ])
    .await;
}
