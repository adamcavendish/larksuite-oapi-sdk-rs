use larksuite_oapi_sdk_rs::service::base::v3::{AttachmentCell, AttachmentToAppend, RecordFields};

use super::{LarkError, Method, check_redaction, check_request, client, json, tenant, user};
use crate::common::{
    http_response, http_response_with_headers, mock_server_with_requests, success,
};

#[tokio::test]
async fn attachments_keep_record_and_field_ids_file_order_and_download_metadata() {
    let metadata = json!({"attachments":{"rec1":{"fld_a":[
        {"file_token":"box-a","name":"a.png","size":42,"extra_info":"opaque","image_width":20,"image_height":10,"new":true},
        {"file_token":"box-b","size":"300","mime_type":"text/plain"}
    ]},"rec2":{"fld_b":[]}}});
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(504, ""),
        success(metadata.clone()),
        success(metadata),
        success(json!({"attachments":{"rec1":{"fld_a":[]}}})),
    ])
    .await;
    let sdk = client(addr);
    let records = sdk.base_v3().record;
    let result = records
        .get_attachments("b/?", "Table /#", &["rec1", "rec2"], &user())
        .await
        .unwrap();
    let map = result.data.unwrap().attachments.unwrap();
    let files = &map["rec1"]["fld_a"];
    assert_eq!(files[0].file_token.as_deref(), Some("box-a"));
    assert_eq!(files[0].extra_info.as_deref(), Some("opaque"));
    assert_eq!(files[0].size.as_ref().unwrap().as_u64(), Some(42));
    assert_eq!(files[0].extra["new"].as_bool(), Some(true));
    assert_eq!(files[1].size.as_ref().unwrap().as_str(), Some("300"));
    assert!(map["rec2"]["fld_b"].is_empty());
    let cell = AttachmentCell::new("rec1", "fld_a");
    let append = [
        AttachmentToAppend::new("box-a").image_size(20, 10),
        AttachmentToAppend::new("box-b"),
    ];
    let added = records
        .append_attachments("b", "t", cell, &append, &tenant())
        .await
        .unwrap();
    assert_eq!(
        added.data.unwrap().attachments.unwrap()["rec1"]["fld_a"].len(),
        2
    );
    let removed = records
        .remove_attachments("b", "t", cell, &["box-b", "box-a"], &user())
        .await
        .unwrap();
    assert!(removed.data.unwrap().attachments.unwrap()["rec1"]["fld_a"].is_empty());
    let req = requests.lock().unwrap();
    assert_eq!(req.len(), 4);
    for r in &req[..2] {
        check_request(
            r,
            "POST /open-apis/base/v3/bases/b%2F%3F/tables/Table%20%2F%23/get_attachments",
            "user",
            Some(json!({"record_id_list":["rec1","rec2"]})),
        );
    }
    check_request(
        &req[2],
        "POST /open-apis/base/v3/bases/b/tables/t/append_attachments",
        "tenant",
        Some(json!({
            "attachments":{"rec1":{"fld_a":[{"file_token":"box-a","image_width":20,"image_height":10},{"file_token":"box-b"}]}}
        })),
    );
    check_request(
        &req[3],
        "POST /open-apis/base/v3/bases/b/tables/t/remove_attachments",
        "user",
        Some(json!({
            "attachments":{"rec1":{"fld_a":[{"file_token":"box-b"},{"file_token":"box-a"}]}}
        })),
    );
    server.abort();
}

#[tokio::test]
async fn shared_records_and_forms_use_their_own_tokens_without_automatic_follow_up() {
    let question = json!({
        "id":"fld1", "title":"Rating", "type":"number", "required":true,
        "filter":{"conjunction":"or"}, "number":{"style":"integer"}
    });
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({
            "record_share_token":"shr1", "base_token":"b", "table_id":"t", "record_id":"rec1"
        })),
        http_response(504, ""),
        success(json!({"base_token":"b","questions":[question]})),
        success(json!({"record_id":"rec2","future":true})),
    ])
    .await;
    let sdk = client(addr);
    let base = sdk.base_v3();
    let meta = base
        .record
        .get_share_meta("shr/?", &tenant())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(meta.record_share_token.as_deref(), Some("shr1"));
    assert_eq!(meta.base_token.as_deref(), Some("b"));
    assert_eq!(meta.record_id.as_deref(), Some("rec1"));
    assert_eq!(meta.table_id.as_deref(), Some("t"));
    let detail = base
        .form
        .get_by_share_token("shr_form", &user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(detail.base_token.as_deref(), Some("b"));
    let questions = detail.questions.unwrap();
    assert_eq!(questions[0].required, Some(true));
    assert_eq!(questions[0].filter.as_ref().unwrap()["conjunction"], "or");
    assert_eq!(questions[0].extra["number"]["style"], "integer");
    assert_eq!(questions[0].question_type.as_deref(), Some("number"));
    let answers = RecordFields::from([
        (questions[0].title.clone().unwrap(), json!(5).into()),
        (
            "Files".into(),
            json!([{"file_token":"box","size":7,"name":"a.txt","mime_type":"text/plain"}]).into(),
        ),
        ("Notes".into(), json!(null).into()),
    ]);
    let submitted = base
        .form
        .submit("shr_form", &answers, &tenant())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(submitted.record_id.as_deref(), Some("rec2"));
    assert_eq!(submitted.extra["future"].as_bool(), Some(true));
    let req = requests.lock().unwrap();
    assert_eq!(req.len(), 4);
    check_request(
        &req[0],
        "GET /open-apis/base/v3/record_share/shr%2F%3F/meta",
        "tenant",
        None,
    );
    for r in &req[1..3] {
        check_request(
            r,
            "POST /open-apis/base/v3/bases/tables/forms/detail",
            "user",
            Some(json!({"share_token":"shr_form"})),
        );
    }
    check_request(
        &req[3],
        "POST /open-apis/base/v3/bases/tables/forms/submit",
        "tenant",
        Some(json!({"share_token":"shr_form",
        "content":{"Rating":5,"Notes":null,"Files":[{"file_token":"box","size":7,"name":"a.txt","mime_type":"text/plain"}]}})),
    );
    server.abort();
}

#[tokio::test]
async fn attachment_limits_apply_before_io_without_splitting_calls() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let sdk = client(addr);
    let base = sdk.base_v3();
    let records = &base.record;
    let opt = user();
    let cell = AttachmentCell::new("rec", "fld1");
    let tokens: Vec<_> = (0..51).map(|i| format!("tok{i}")).collect();
    let refs: Vec<_> = tokens.iter().map(String::as_str).collect();
    let files: Vec<_> = tokens.iter().map(AttachmentToAppend::new).collect();
    let invalid = AttachmentCell::new("rec", "Images");
    for err in [
        records
            .get_attachments("b", "t", &[], &opt)
            .await
            .unwrap_err(),
        records
            .get_attachments("b", "t", &refs[..11], &opt)
            .await
            .unwrap_err(),
        records
            .append_attachments("b", "t", cell, &files, &opt)
            .await
            .unwrap_err(),
        records
            .append_attachments(
                "b",
                "t",
                cell,
                &[AttachmentToAppend::new("f").image_size(0, 1)],
                &opt,
            )
            .await
            .unwrap_err(),
        records
            .append_attachments("b", "t", invalid, &files[..1], &opt)
            .await
            .unwrap_err(),
        records
            .remove_attachments("b", "t", cell, &refs, &opt)
            .await
            .unwrap_err(),
        records
            .remove_attachments("b", "t", cell, &["box", "box"], &opt)
            .await
            .unwrap_err(),
        records
            .remove_attachments("b", "t", cell, &[" "], &opt)
            .await
            .unwrap_err(),
        records.get_share_meta("..", &opt).await.unwrap_err(),
        base.form.get_by_share_token(" ", &opt).await.unwrap_err(),
        base.form
            .submit(
                "shr",
                &RecordFields::from([(" ".into(), json!(0).into())]),
                &opt,
            )
            .await
            .unwrap_err(),
    ] {
        assert!(matches!(err, LarkError::IllegalParam(_)));
    }
    assert!(requests.lock().unwrap().is_empty());
    records
        .get_attachments("b", "t", &refs[..10], &opt)
        .await
        .unwrap();
    records
        .append_attachments("b", "t", cell, &files[..50], &opt)
        .await
        .unwrap();
    records
        .remove_attachments("b", "t", cell, &refs[..50], &opt)
        .await
        .unwrap();
    assert_eq!(requests.lock().unwrap().len(), 3);
    server.abort();
}

#[tokio::test]
async fn form_and_cell_changes_never_replay_and_hide_rejected_answers() {
    for status in [504, 307, 200] {
        let (addr, server, requests) = mock_server_with_requests(vec![http_response_with_headers(
            status,
            "Content-Type: application/json\r\nLocation: /unexpected\r\n",
            r#"{"code":99991663,"msg":"private-data"}"#,
        )])
        .await;
        let sdk = client(addr);
        let base = sdk.base_v3();
        let cell = AttachmentCell::new("rec", "fld1");
        let opt = user();
        for err in [
            base.record
                .append_attachments(
                    "b",
                    "t",
                    cell,
                    &[AttachmentToAppend::new("private-file")],
                    &opt,
                )
                .await
                .unwrap_err(),
            base.record
                .remove_attachments("b", "t", cell, &["private-file"], &opt)
                .await
                .unwrap_err(),
            base.form
                .submit(
                    "shr",
                    &RecordFields::from([("Name".into(), json!("private-answer").into())]),
                    &opt,
                )
                .await
                .unwrap_err(),
        ] {
            assert!(!format!("{err:?}").contains("private-"));
            if status == 200 {
                assert!(matches!(err, LarkError::Api(api) if api.code == 99991663));
            }
        }
        assert_eq!(requests.lock().unwrap().len(), 3);
        server.abort();
    }
}

#[tokio::test]
async fn raw_attachment_and_share_routes_redact_tokens_and_answers() {
    check_redaction(&[
        (
            Method::POST,
            "bases/private-base/tables/open-apis/get_attachments",
        ),
        (
            Method::POST,
            "bases/private-base/tables/private-table/append_attachments",
        ),
        (
            Method::POST,
            "bases/private-base/tables/t/remove_attachments",
        ),
        (Method::POST, "bases/tables/forms/detail"),
        (Method::POST, "bases/tables/forms/submit"),
        (Method::GET, "record_share/private-token/%2e/meta"),
        (Method::GET, "record_share/open-apis/meta"),
    ])
    .await;
}
