mod common;

use std::time::Duration;

use common::{http_response, mock_server_with_requests, read_request};
use larksuite_oapi_sdk_rs::service::wiki::{GrantMemberReqBody, RevokeMemberReqBody};
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use serde_json::{Value, json};

#[tokio::test]
async fn grant_sends_one_member_and_optional_notification_in_query() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(
            200,
            r#"{"code":0,"data":{"member":{"member_id":"ou_1","member_type":"openid","member_role":"member","type":"user","member_perm":"read"}}}"#,
        ),
        http_response(200, r#"{"code":0,"data":{}}"#),
        http_response(200, r#"{"code":0}"#),
    ])
    .await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .disable_token_cache()
        .build()
        .unwrap();
    let wiki = client.wiki_v2();
    let body = GrantMemberReqBody {
        member_id: "ou_1",
        member_type: "openid",
        member_role: "member",
    };
    let option = RequestOption {
        tenant_access_token: Some("wiki-tenant".into()),
        ..RequestOption::default()
    };

    let response = wiki
        .member
        .grant("space /1", &body, None, &option)
        .await
        .unwrap();
    assert!(response.success());
    let member = response.data.unwrap().member.unwrap();
    assert_eq!(member.member_id.as_deref(), Some("ou_1"));
    assert_eq!(member.member_type.as_deref(), Some("openid"));
    assert_eq!(member.member_role.as_deref(), Some("member"));
    assert_eq!(member.r#type.as_deref(), Some("user"));
    assert_eq!(member.member_perm.as_deref(), Some("read"));

    let response = wiki
        .member
        .grant("space /1", &body, Some(false), &option)
        .await
        .unwrap();
    assert!(response.success());
    assert!(response.data.unwrap().member.is_none());

    let response = wiki
        .member
        .grant("space /1", &body, Some(true), &option)
        .await
        .unwrap();
    assert!(response.success());
    assert!(response.data.is_none());

    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    for (request, query) in
        requests
            .iter()
            .zip(["", "?need_notification=false", "?need_notification=true"])
    {
        let (headers, body) = request.split_once("\r\n\r\n").unwrap();
        assert!(headers.starts_with(&format!(
            "POST /open-apis/wiki/v2/spaces/space%20%2F1/members{query} HTTP/1.1\r\n"
        )));
        assert!(headers.contains("authorization: Bearer wiki-tenant"));
        assert_eq!(
            serde_json::from_str::<Value>(body).unwrap(),
            json!({"member_id":"ou_1","member_type":"openid","member_role":"member"})
        );
    }
    server.abort();
}

#[tokio::test]
async fn revoke_encodes_path_and_sends_the_exact_role_in_json() {
    let (addr, server, requests) = mock_server_with_requests(vec![http_response(
        200,
        r#"{"code":0,"data":{"member":{"member_id":"od_/1?","member_role":"admin"}}}"#,
    )])
    .await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .build()
        .unwrap();
    let body = RevokeMemberReqBody {
        member_type: "opendepartmentid",
        member_role: "admin",
    };
    let option = RequestOption {
        user_access_token: Some("wiki-user".into()),
        ..RequestOption::default()
    };
    let response = client
        .wiki_v2()
        .member
        .revoke("space #1", "od_/1?", &body, &option)
        .await
        .unwrap();
    assert!(response.success());
    let member = response.data.unwrap().member.unwrap();
    assert_eq!(member.member_id.as_deref(), Some("od_/1?"));
    assert_eq!(member.member_role.as_deref(), Some("admin"));

    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    let (headers, body) = requests[0].split_once("\r\n\r\n").unwrap();
    assert!(headers.starts_with(
        "DELETE /open-apis/wiki/v2/spaces/space%20%231/members/od_%2F1%3F HTTP/1.1\r\n"
    ));
    assert!(headers.contains("authorization: Bearer wiki-user"));
    assert_eq!(
        serde_json::from_str::<Value>(body).unwrap(),
        json!({"member_type":"opendepartmentid","member_role":"admin"})
    );
    server.abort();
}

#[tokio::test]
async fn department_writes_require_a_nonblank_user_token() {
    let (addr, server, requests) =
        mock_server_with_requests(vec![http_response(200, r#"{"code":0}"#)]).await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .disable_token_cache()
        .build()
        .unwrap();
    let wiki = client.wiki_v2();
    let grant = GrantMemberReqBody {
        member_id: "od_1",
        member_type: "opendepartmentid",
        member_role: "member",
    };
    let revoke = RevokeMemberReqBody {
        member_type: grant.member_type,
        member_role: grant.member_role,
    };
    for user_access_token in [None, Some(" ".into())] {
        let option = RequestOption {
            user_access_token,
            tenant_access_token: Some("wiki-tenant".into()),
            ..RequestOption::default()
        };
        for result in [
            wiki.member.grant("space_1", &grant, None, &option).await,
            wiki.member
                .revoke("space_1", "od_1", &revoke, &option)
                .await,
        ] {
            let error = result.unwrap_err();
            assert!(matches!(
                error,
                LarkError::IllegalParam(message) if message.field == "user_access_token"
            ));
        }
    }
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

#[tokio::test]
async fn timed_out_writes_send_only_one_request() {
    let option = RequestOption {
        user_access_token: Some("wiki-user".into()),
        ..RequestOption::default()
    };
    for request_line in [
        "POST /open-apis/wiki/v2/spaces/space_1/members HTTP/1.1",
        "DELETE /open-apis/wiki/v2/spaces/space_1/members/ou_1 HTTP/1.1",
    ] {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let client = LarkClient::builder("app", "secret")
            .base_url(format!("http://{}", listener.local_addr().unwrap()))
            .max_attempts(3)
            .timeout(Duration::from_millis(200))
            .build()
            .unwrap();
        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let mut stream = tokio::io::BufReader::new(stream);
            let request = read_request(&mut stream).await.unwrap();
            assert_eq!(request.lines().next(), Some(request_line));
            // Keep the first connection open while checking for a retry.
            assert!(
                tokio::time::timeout(Duration::from_millis(500), listener.accept())
                    .await
                    .is_err()
            );
        });
        let wiki = client.wiki_v2();
        let result = if request_line.starts_with("POST") {
            let body = GrantMemberReqBody {
                member_id: "ou_1",
                member_type: "openid",
                member_role: "admin",
            };
            wiki.member.grant("space_1", &body, None, &option).await
        } else {
            let body = RevokeMemberReqBody {
                member_type: "openid",
                member_role: "admin",
            };
            wiki.member.revoke("space_1", "ou_1", &body, &option).await
        };
        let error = result.unwrap_err();
        assert!(
            matches!(
                error,
                LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Timeout { .. })
            ),
            "{error}"
        );
        server.await.unwrap();
    }
}
