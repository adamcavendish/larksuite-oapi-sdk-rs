use super::prelude::*;
use larksuite_oapi_sdk_rs::LarkError;
use larksuite_oapi_sdk_rs::id::DocumentId;

fn tenant_option() -> RequestOption {
    RequestOption {
        tenant_access_token: Some("docx-tenant".into()),
        ..Default::default()
    }
}

// ── Docx ──

#[tokio::test]
async fn docx_get_document_smoke() {
    let body =
        r#"{"code":0,"msg":"ok","data":{"document":{"document_id":"doc-1","title":"My Doc"}}}"#;
    let (addr, _handle, requests) = mock_server_with_requests(vec![http_response(200, body)]).await;

    let client = client_for(addr);
    let resp = client
        .docx()
        .document
        .get("doc-1", &RequestOption::default())
        .await
        .unwrap();

    assert!(resp.success());
    let doc = resp.data.unwrap().document.unwrap();
    assert_eq!(
        doc.document_id.valid().map(DocumentId::as_str),
        Some("doc-1")
    );
    assert_eq!(doc.title.as_deref(), Some("My Doc"));
    let request = requests.lock().unwrap().join("\n");
    assert!(request.contains("GET /open-apis/docx/v1/documents/doc-1"));
}

#[tokio::test]
async fn docx_document_by_query_smoke() {
    let document_body =
        r#"{"code":0,"msg":"ok","data":{"document":{"document_id":"doc-1","title":"Spec"}}}"#;
    let convert_body = r#"{"code":0,"msg":"ok","data":{"blocks":[{"block_id":"block-1"}]}}"#;
    let raw_body = r#"{"code":0,"msg":"ok","data":{"content":"hello"}}"#;
    let (addr, _handle, requests) = mock_server_with_requests(vec![
        http_response(200, document_body),
        http_response(200, document_body),
        http_response(200, convert_body),
        http_response(200, raw_body),
    ])
    .await;

    let client = client_for(addr);
    let create_body = CreateDocumentReqBody {
        folder_token: Some("folder-1".into()),
        title: Some("Spec".into()),
    };
    let convert_req = ConvertDocumentReqBody {
        content: Some("hello".into()),
        ..Default::default()
    };

    client
        .docx()
        .document
        .create_by_query(
            &CreateDocumentQuery::new(&create_body),
            &RequestOption::default(),
        )
        .await
        .unwrap();
    let metadata = client
        .docx()
        .document
        .get_by_query(
            &GetDocxDocumentQuery::new("doc-1"),
            &RequestOption::default(),
        )
        .await
        .unwrap();
    client
        .docx()
        .document
        .convert_by_query(
            &ConvertDocumentQuery::new(&convert_req),
            &RequestOption::default(),
        )
        .await
        .unwrap();
    let document = metadata.data.unwrap().document.unwrap();
    let raw_content = client
        .docx()
        .document
        .raw_content_by_query(
            &GetDocumentRawContentQuery::new(document.document_id.require().unwrap()).lang(1),
            &tenant_option(),
        )
        .await
        .unwrap();

    assert_eq!(raw_content, "hello");
    let request = requests.lock().unwrap().join("\n");
    assert!(request.contains("POST /open-apis/docx/v1/documents "));
    assert!(request.contains("GET /open-apis/docx/v1/documents/doc-1 "));
    assert!(request.contains("POST /open-apis/docx/v1/documents/blocks/convert "));
    assert!(request.contains("GET /open-apis/docx/v1/documents/doc-1/raw_content?"));
    assert!(request.contains("lang=1"));
    assert!(request.contains(r#""folder_token":"folder-1""#));
    assert!(request.contains(r#""title":"Spec""#));
    assert!(request.contains(r#""content":"hello""#));
}

#[tokio::test]
async fn docx_document_raw_content_preserves_empty_text_language_and_identity() {
    let (addr, _server, requests) = mock_server_with_requests(vec![
        http_response(200, r#"{"code":0,"data":{"content":""}}"#),
        http_response(200, r#"{"code":0,"data":{"content":"  完整正文\n"}}"#),
    ])
    .await;
    let client = client_for(addr);
    let id: DocumentId = "a/b%20中".parse().unwrap();
    let document = client.docx().document;
    assert_eq!(
        document
            .raw_content(&id, None, &tenant_option())
            .await
            .unwrap(),
        ""
    );
    let user = RequestOption {
        user_access_token: Some("docx-user".into()),
        ..Default::default()
    };
    let result = document
        .raw_content_response_by_query(&GetDocumentRawContentQuery::new(&id).lang(0), &user)
        .await
        .unwrap();
    assert!(!format!("{result:?}").contains("完整正文"));
    assert_eq!(result.into_content().unwrap(), "  完整正文\n");
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    let path = "GET /open-apis/docx/v1/documents/a%2Fb%2520%E4%B8%AD/raw_content";
    assert!(requests[0].starts_with(&format!("{path} HTTP/")));
    assert!(requests[1].starts_with(&format!("{path}?lang=0 HTTP/")));
    assert!(requests[0].contains("authorization: Bearer docx-tenant\r\n"));
    assert!(requests[1].contains("authorization: Bearer docx-user\r\n"));
}

#[tokio::test]
async fn docx_document_raw_content_reports_missing_fields_and_rejections() {
    let id = "docx-private".parse().unwrap();
    for (body, field) in [
        (r#"{"code":0}"#, "data"),
        (r#"{"code":0,"data":null}"#, "data"),
        (r#"{"code":0,"data":{}}"#, "data.content"),
        (r#"{"code":0,"data":{"content":null}}"#, "data.content"),
    ] {
        let (addr, _server, requests) =
            mock_server_with_requests(vec![http_response_with_headers(
                200,
                "Content-Type: application/json\r\nX-Tt-Logid: docx-log\r\n",
                body,
            )])
            .await;
        let error = client_for(addr)
            .docx()
            .document
            .raw_content(&id, None, &tenant_option())
            .await
            .unwrap_err();
        assert!(
            matches!(&error,LarkError::MissingResponseField {field:actual,..} if *actual == field)
        );
        assert_eq!(error.status(), Some(200));
        assert_eq!(error.log_id(), Some("docx-log"));
        assert_eq!(
            error.submission_state(),
            larksuite_oapi_sdk_rs::SubmissionState::InvalidReceipt
        );
        assert!(!format!("{error:?}").contains("docx-private"));
        assert_eq!(requests.lock().unwrap().len(), 1);
    }
    let (addr, _server, requests) = mock_server_with_requests(vec![http_response_with_headers(
        200,
        "Content-Type: application/json\r\nX-Tt-Logid: docx-log\r\n",
        r#"{"code":1770001,"msg":"server diagnostic","data":false}"#,
    )])
    .await;
    let error = client_for(addr)
        .docx()
        .document
        .raw_content(&id, None, &tenant_option())
        .await
        .unwrap_err();
    assert_eq!(error.api_code(), Some(1770001));
    assert_eq!(error.status(), Some(200));
    assert_eq!(error.log_id(), Some("docx-log"));
    assert_eq!(requests.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn docx_document_raw_content_rejects_invalid_inputs_before_io() {
    let (addr, _server, requests) = mock_server_with_requests(vec![http_response(200, "{}")]).await;
    let client = client_for(addr);
    for value in ["", " ", ".", "..", "\t"] {
        assert!(value.parse::<DocumentId>().is_err());
    }
    let id = "valid".parse().unwrap();
    let mut headers = http::HeaderMap::new();
    headers.insert(
        http::header::AUTHORIZATION,
        http::HeaderValue::from_static("override"),
    );
    for option in [
        RequestOption::default(),
        RequestOption {
            file_download: true,
            ..tenant_option()
        },
        RequestOption {
            headers: Some(headers),
            ..tenant_option()
        },
        RequestOption {
            user_access_token: Some(" ".into()),
            ..tenant_option()
        },
    ] {
        assert!(
            client
                .docx()
                .document
                .raw_content(&id, None, &option)
                .await
                .is_err()
        );
    }
    assert!(requests.lock().unwrap().is_empty());
}
