use larksuite_oapi_sdk_rs::req::{PathParams, QueryParams, ReqBody};
use larksuite_oapi_sdk_rs::{ApiReq, FormDataBuilder, FormDataValue, RequestOption};

#[test]
fn debug_omits_request_credentials_routes_and_multipart_bytes() {
    let mut headers = http::HeaderMap::new();
    headers.insert("authorization", "Bearer private-header".parse().unwrap());
    let options = RequestOption {
        tenant_key: Some("private-tenant".into()),
        tenant_access_token: Some("private-tenant-token".into()),
        user_access_token: Some("private-user-token".into()),
        app_access_token: Some("private-app-token".into()),
        app_ticket: Some("private-ticket".into()),
        request_id: Some("private-id".into()),
        headers: Some(headers),
        ..Default::default()
    };
    let form = FormDataBuilder::new()
        .field("private-name", "private-text")
        .file(
            "private-field",
            "private.txt",
            vec![251, 253, 255],
            None::<String>,
        );
    let fields = form.clone().build();
    let mut request = ApiReq::new(http::Method::POST, "/private-route");
    request.query_params.set("q", "private-query");
    request.path_params.set("id", "private-path");
    request.body = Some(form.clone().into_body());
    let json = ReqBody::json(&"private-json").unwrap();
    let encoded = ReqBody::UrlEncoded(vec![("code".into(), "private-code".into())]);
    let values: &[&dyn std::fmt::Debug] = &[
        &options,
        &request,
        &request.path_params,
        &request.query_params,
        &json,
        &encoded,
        &form,
        &fields[0],
        &fields[1].value,
    ];
    for value in values {
        for output in [format!("{value:?}"), format!("{value:#?}")] {
            assert!(!output.contains("private"), "{output}");
            assert!(
                !output.contains("251") && !output.contains(r"\xfb"),
                "{output}"
            );
        }
    }
    assert_eq!(
        options.user_access_token.as_deref(),
        Some("private-user-token")
    );
    assert_eq!(request.query_params.encode(), "q=private-query");
}

#[test]
fn query_params_encode_empty() {
    let qp = QueryParams::new();
    assert_eq!(qp.encode(), "");
}

#[test]
fn query_params_encode_single() {
    let mut qp = QueryParams::new();
    qp.set("page_size", "10");
    assert_eq!(qp.encode(), "page_size=10");
}

#[test]
fn query_params_encode_sorted() {
    let mut qp = QueryParams::new();
    qp.set("z_param", "last");
    qp.set("a_param", "first");
    qp.set("m_param", "middle");
    assert_eq!(qp.encode(), "a_param=first&m_param=middle&z_param=last");
}

#[test]
fn query_params_encode_special_chars() {
    let mut qp = QueryParams::new();
    qp.set("q", "hello world&foo=bar");
    assert_eq!(qp.encode(), "q=hello+world%26foo%3Dbar");
}

#[test]
fn query_params_multi_value() {
    let mut qp = QueryParams::new();
    qp.add("tag", "a");
    qp.add("tag", "b");
    let encoded = qp.encode();
    assert!(encoded.contains("tag=a"));
    assert!(encoded.contains("tag=b"));
}

#[test]
fn query_params_set_overwrites() {
    let mut qp = QueryParams::new();
    qp.set("key", "old");
    qp.set("key", "new");
    assert_eq!(qp.get("key"), Some("new"));
}

#[test]
fn path_params_set_and_get() {
    let mut pp = PathParams::new();
    assert_eq!(pp.get("id"), None);
    pp.set("id", "123");
    assert_eq!(pp.get("id"), Some("123"));
}

#[test]
fn path_params_overwrite() {
    let mut pp = PathParams::new();
    pp.set("id", "old");
    pp.set("id", "new");
    assert_eq!(pp.get("id"), Some("new"));
}

#[test]
fn query_params_get_existing_key() {
    let mut qp = QueryParams::new();
    qp.set("page_size", "20");
    assert_eq!(qp.get("page_size"), Some("20"));
}

#[test]
fn query_params_get_missing_key() {
    let qp = QueryParams::new();
    assert_eq!(qp.get("nonexistent"), None);
}

#[test]
fn req_body_json_from_struct() {
    #[derive(serde::Serialize)]
    struct Payload {
        name: String,
        count: u32,
    }
    let body = ReqBody::json(&Payload {
        name: "test".to_string(),
        count: 42,
    })
    .unwrap();
    match body {
        ReqBody::Json(v) => {
            assert_eq!(v["name"], "test");
            assert_eq!(v["count"], 42);
        }
        _ => panic!("expected Json variant"),
    }
}

#[test]
fn form_data_builder_empty() {
    let fields = FormDataBuilder::new().build();
    assert!(fields.is_empty());
}

#[test]
fn form_data_builder_fields_and_file() {
    let fields = FormDataBuilder::new()
        .field("name", "document.pdf")
        .file(
            "file",
            "doc.pdf",
            b"file content".to_vec(),
            Some("application/pdf"),
        )
        .build();
    assert_eq!(fields.len(), 2);
    assert_eq!(fields[0].name, "name");
    assert_eq!(fields[1].name, "file");
}

#[test]
fn form_data_builder_into_body() {
    let body = FormDataBuilder::new().field("key", "val").into_body();
    match body {
        ReqBody::FormData(fields) => assert_eq!(fields.len(), 1),
        _ => panic!("expected FormData variant"),
    }
}

#[test]
fn form_data_builder_file_without_content_type() {
    let fields = FormDataBuilder::new()
        .file("img", "photo.jpg", vec![0xFF, 0xD8], None::<String>)
        .build();
    assert_eq!(fields.len(), 1);
    match &fields[0].value {
        FormDataValue::File {
            content_type,
            filename,
            ..
        } => {
            assert!(content_type.is_none());
            assert_eq!(filename, "photo.jpg");
        }
        _ => panic!("expected File variant"),
    }
}

#[test]
fn form_data_builder_file_by_path_uses_file_name_and_contents() {
    let path = std::env::temp_dir().join(format!(
        "larksuite-oapi-sdk-rs-{}.txt",
        uuid::Uuid::new_v4()
    ));
    std::fs::write(&path, b"path content").unwrap();

    let fields = FormDataBuilder::new()
        .file_by_path("file", &path, Some("text/plain"))
        .unwrap()
        .build();
    std::fs::remove_file(&path).unwrap();

    assert_eq!(fields.len(), 1);
    match &fields[0].value {
        FormDataValue::File {
            content_type,
            filename,
            data,
        } => {
            assert_eq!(content_type.as_deref(), Some("text/plain"));
            assert_eq!(filename, path.file_name().unwrap().to_str().unwrap());
            assert_eq!(data.as_ref(), b"path content");
        }
        _ => panic!("expected File variant"),
    }
}

#[test]
fn multipart_fields_share_the_original_binary_allocation() {
    let bytes = vec![0xff, 0, 0x81];
    let original = bytes.as_ptr();
    let fields = FormDataBuilder::new()
        .file("file", "binary.dat", bytes, None::<String>)
        .build();
    let cloned = fields.clone();
    for field in [&fields[0], &cloned[0]] {
        let FormDataValue::File { data, .. } = &field.value else {
            panic!("expected binary file")
        };
        assert_eq!(data.as_ptr(), original);
        assert_eq!(data.as_ref(), [0xff, 0, 0x81]);
    }
}
