use super::prelude::*;

#[tokio::test]
async fn approval_instance_comment_list_by_query_smoke() {
    let first = r#"{"code":0,"msg":"ok","data":{"comments":[{"id":"comment-1"}],"has_more":true,"page_token":"next+/="}}"#;
    let last = r#"{"code":0,"msg":"ok","data":{"comments":[],"has_more":false,"page_token":""}}"#;
    let (addr, server, requests) =
        mock_server_with_requests(vec![http_response(200, first), http_response(200, last)]).await;
    let client = client_for(addr);
    let comments = client.approval().instance_comment;
    let option = RequestOption::default();
    let query = ListInstanceCommentQuery::new("inst-1")
        .user_id("ou-1")
        .user_id_type("open_id");
    let page = PageQuery::new().page_size(20);
    let first = comments
        .list_by_query(&query.page(page), &option)
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(first.has_more, Some(true));
    assert_eq!(first.comments[0].id.as_deref(), Some("comment-1"));
    let token = first.page_token.as_deref().unwrap();
    let last = comments
        .list_by_query(&query.page(page.page_token(token)), &option)
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(last.has_more, Some(false));
    assert_eq!(last.page_token.as_deref(), Some(""));
    assert!(last.comments.is_empty());
    server.abort();
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    for request in requests.iter() {
        assert!(request.contains("GET /open-apis/approval/v4/instances/inst-1/comments?"));
        assert!(request.contains("user_id=ou-1"));
        assert!(request.contains("user_id_type=open_id"));
        assert!(request.contains("page_size=20"));
    }
    assert!(!requests[0].contains("page_token="));
    assert!(requests[1].contains("page_token=next%2B%2F%3D"));
}
