use super::{LarkError, SearchUserQuery, client_for, json, user};
use crate::common::{check, mock_server_with_requests, success};

const ROUTE: &str = "POST /open-apis/contact/v3/users/search";

#[tokio::test]
async fn search_keeps_metadata_and_notices_without_following_the_cursor() {
    let display = "<h>张三</h>\nMarketing\n\n[Contacted 2 days ago]";
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({
        "items": [
            {"id":"ou_a", "display_info":display, "meta_data":{
                "i18n_names":{"zh_cn":"张三","en_us":"Zhang San"},
                "mail_address":"a@example.org", "enterprise_mail_address":"b@example.org",
                "is_registered":true, "chat_id":"oc_1", "is_cross_tenant":false,
                "description":"Coffee ☕"
            }},
            {"id":"ou_b","meta_data":null}
        ],
        "notice":"Search terms were truncated", "has_more":true, "page_token":"opaque+/=="
    }))])
    .await;
    let client = client_for(addr);
    let query = SearchUserQuery::new()
        .query(" 张三 ")
        .user_ids(&["ou_a", "ou_b"])
        .has_contact(true)
        .is_resigned(false)
        .exclude_outer_contact(true)
        .has_enterprise_email(true)
        .page_size(25);
    let result = client.contact().user.search(&query, &user()).await.unwrap();
    let data = result.data.unwrap();
    assert_eq!(data.notice.as_deref(), Some("Search terms were truncated"));
    assert_eq!(data.has_more, Some(true));
    assert_eq!(data.page_token.as_deref(), Some("opaque+/=="));
    let items = data.items.unwrap();
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].id.as_deref(), Some("ou_a"));
    assert_eq!(items[0].display_info.as_deref(), Some(display));
    let meta = items[0].meta_data.as_ref().unwrap();
    let names = meta.i18n_names.as_ref().unwrap();
    assert_eq!(names["zh_cn"], "张三");
    assert_eq!(names["en_us"], "Zhang San");
    assert_eq!(meta.mail_address.as_deref(), Some("a@example.org"));
    assert_eq!(
        meta.enterprise_mail_address.as_deref(),
        Some("b@example.org")
    );
    assert_eq!(meta.is_registered, Some(true));
    assert_eq!(meta.chat_id.as_deref(), Some("oc_1"));
    assert_eq!(meta.is_cross_tenant, Some(false));
    assert_eq!(meta.description.as_deref(), Some("Coffee ☕"));
    assert!(items[1].meta_data.is_none() && items[1].display_info.is_none());
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    check(
        &requests[0],
        &format!("{ROUTE}?page_size=25"),
        "user",
        Some(json!({
            "query":"张三", "filter":{
                "user_ids":["ou_a","ou_b"],"has_contact":true, "is_resigned":false,
                "exclude_outer_contact":true,"has_enterprise_email":true
            }
        })),
    );
    server.abort();
}

#[tokio::test]
async fn keyword_and_filter_only_searches_omit_unset_fields() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"items":[],"has_more":false,"page_token":""})),
        success(json!({})),
        success(json!({})),
    ])
    .await;
    let client = client_for(addr);
    let users = client.contact().user;
    let keyword = "张".repeat(50);
    let query = SearchUserQuery::new().query(&keyword);
    let data = users.search(&query, &user()).await.unwrap().data.unwrap();
    assert!(data.items.unwrap().is_empty());
    assert_eq!(data.has_more, Some(false));
    assert_eq!(data.page_token.as_deref(), Some(""));
    assert!(data.notice.is_none());
    let filter = SearchUserQuery::new().has_contact(false).page_size(1);
    let data = users.search(&filter, &user()).await.unwrap().data.unwrap();
    assert!(data.items.is_none() && data.has_more.is_none());
    let ids = ["ou_a"; 100];
    users
        .search(
            &SearchUserQuery::new().user_ids(&ids).page_size(30),
            &user(),
        )
        .await
        .unwrap();
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    check(
        &requests[0],
        &format!("{ROUTE}?page_size=20"),
        "user",
        Some(json!({"query":keyword})),
    );
    check(
        &requests[1],
        &format!("{ROUTE}?page_size=1"),
        "user",
        Some(json!({"filter":{"has_contact":false}})),
    );
    check(
        &requests[2],
        &format!("{ROUTE}?page_size=30"),
        "user",
        Some(json!({"filter":{"user_ids":ids.as_slice()}})),
    );
    server.abort();
}

#[tokio::test]
async fn invalid_search_inputs_are_rejected_before_sending() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = client_for(addr);
    let users = client.contact().user;
    let keyword = "张".repeat(51);
    let query = SearchUserQuery::new().query("private-keyword");
    for invalid in [
        SearchUserQuery::new(),
        query.query("  "),
        query.query(&keyword),
        query.page_size(0),
        query.page_size(31),
        query.user_ids(&[]),
        query.user_ids(&["ou_1"; 101]),
        query.user_ids(&["ou_1", " "]),
        query.user_ids(&["oc_private-chat"]),
        query.user_ids(&["ou_"]),
    ] {
        let error = users.search(&invalid, &user()).await.unwrap_err();
        assert!(matches!(error, LarkError::IllegalParam(_)));
        assert!(!error.to_string().contains("private-"));
    }
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}
