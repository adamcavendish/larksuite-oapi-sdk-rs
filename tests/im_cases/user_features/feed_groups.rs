use super::{check, client_for, mock_server_with_requests, success, user};
use larksuite_oapi_sdk_rs::service::common::PageQuery;
use larksuite_oapi_sdk_rs::service::im::{
    CreateFeedGroup, FeedGroupListQuery, FeedGroupRule, FeedGroupRuleItem, UpdateFeedGroup,
};
use serde_json::json;

#[tokio::test]
async fn create_update_and_delete_groups_send_only_the_requested_changes() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"group_id":"ofg_1"})),
        success(json!({"group_id":"ofg_2"})),
        success(json!({})),
    ])
    .await;
    let client = client_for(addr);
    let groups = client.im().feed_groups();
    let option = user();
    let normal = CreateFeedGroup::normal("Team");
    let created = groups
        .create(&normal, None, &option)
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(created.group_id.as_deref(), Some("ofg_1"));
    let rules = [FeedGroupRule::new(
        "add",
        "match_all",
        vec![
            FeedGroupRuleItem::keyword("contain", "发布"),
            FeedGroupRuleItem::chat_type("is", "group"),
            FeedGroupRuleItem::chatter("is_not", "ou_a"),
        ],
    )];
    let auto = CreateFeedGroup::rule("Releases", &rules);
    groups
        .create(&auto, Some("open_id"), &option)
        .await
        .unwrap();
    let rename = UpdateFeedGroup::new().name("New");
    groups
        .update("ofg /?#", &rename, None, &option)
        .await
        .unwrap();
    let clear = UpdateFeedGroup::new().rules(&[]);
    groups.update("ofg_2", &clear, None, &option).await.unwrap();
    groups
        .update("ofg_2", &rename.rules(&rules), Some("open_id"), &option)
        .await
        .unwrap();
    groups.delete("ofg /?#", &option).await.unwrap();
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 6);
    let expected_rules = json!({"rules":[{
        "action":"add","condition":{"match_type":"match_all","condition_items":[
            {"type":"keyword","operator":"contain","keyword":"发布"},
            {"type":"chat_type","operator":"is","chat_type":"group"},
            {"type":"chatter","operator":"is_not","user_id":"ou_a"}
        ]}
    }]});
    check(
        &requests[0],
        "POST /open-apis/im/v1/groups",
        "im-user",
        Some(json!({
            "feed_group_creator":{"type":"normal","name":"Team"}
        })),
    );
    check(
        &requests[1],
        "POST /open-apis/im/v1/groups?user_id_type=open_id",
        "im-user",
        Some(json!({
            "feed_group_creator":{"type":"rule","name":"Releases","rules":expected_rules}
        })),
    );
    check(
        &requests[2],
        "PUT /open-apis/im/v1/groups/ofg%20%2F%3F%23",
        "im-user",
        Some(json!({
            "feed_group_updater":{"name":"New","update_fields":[1]}
        })),
    );
    check(
        &requests[3],
        "PUT /open-apis/im/v1/groups/ofg_2",
        "im-user",
        Some(json!({
            "feed_group_updater":{"rules":{"rules":[]},"update_fields":[2]}
        })),
    );
    check(
        &requests[4],
        "PUT /open-apis/im/v1/groups/ofg_2?user_id_type=open_id",
        "im-user",
        Some(json!({
            "feed_group_updater":{"name":"New","rules":expected_rules,"update_fields":[1,2]}
        })),
    );
    check(
        &requests[5],
        "DELETE /open-apis/im/v1/groups/ofg%20%2F%3F%23",
        "im-user",
        None,
    );
    server.abort();
}

#[tokio::test]
async fn group_pages_and_id_lookup_preserve_soft_deletes_and_rules() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"groups":[],"deleted_groups":[{"group_id":"gone"}],"has_more":true,"page_token":"a+/= ?#"})),
        success(json!({"groups":[{"group_id":"now","name":"New","type":"future"}],"has_more":false,"page_token":"last"})),
        success(json!({"groups":[{"group_id":"ofg","type":"rule","rules":{"rules":[{
            "action":"remove","condition":{"match_type":"match_any","condition_items":[
                {"type":"chatter","operator":"is","user_id":"on_1"},
                {"type":"future","operator":"future_op"}
            ]}
        }]}}],"deleted_groups":[{"group_id":"gone"}]})),
    ]).await;
    let client = client_for(addr);
    let groups = client.im().feed_groups();
    let option = user();
    let query = FeedGroupListQuery::new()
        .start_time(1767196800000)
        .end_time(1767196900000);
    let first = groups.list(&query, &option).await.unwrap().data.unwrap();
    assert!(first.groups.as_ref().unwrap().is_empty());
    assert_eq!(
        first.deleted_groups.as_ref().unwrap()[0]
            .group_id
            .as_deref(),
        Some("gone")
    );
    assert_eq!(first.next_page_token(), Some("a+/= ?#"));
    let next = query.page(query.page.page_token(first.next_page_token()));
    let last = groups.list(&next, &option).await.unwrap().data.unwrap();
    assert_eq!(last.next_page_token(), None);
    assert_eq!(last.groups.unwrap()[0].type_.as_deref(), Some("future"));
    let data = groups
        .batch_query(&["ofg", "gone"], Some("union_id"), &option)
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(
        data.deleted_groups.unwrap()[0].group_id.as_deref(),
        Some("gone")
    );
    let live = data.groups.unwrap();
    let rule = &live[0].rules.as_ref().unwrap().rules[0];
    assert_eq!(rule.action, "remove");
    assert_eq!(rule.condition.match_type, "match_any");
    assert_eq!(
        rule.condition.condition_items[0].user_id.as_deref(),
        Some("on_1")
    );
    assert_eq!(rule.condition.condition_items[1].operator, "future_op");

    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    check(
        &requests[0],
        "GET /open-apis/im/v1/groups?end_time=1767196900000&page_size=50&page_token=&start_time=1767196800000",
        "im-user",
        None,
    );
    check(
        &requests[1],
        "GET /open-apis/im/v1/groups?end_time=1767196900000&page_size=50&page_token=a%2B%2F%3D+%3F%23&start_time=1767196800000",
        "im-user",
        None,
    );
    check(
        &requests[2],
        "POST /open-apis/im/v1/groups/batch_query?user_id_type=union_id",
        "im-user",
        Some(json!({"group_ids":["ofg","gone"]})),
    );
    server.abort();
}

#[tokio::test]
async fn editing_a_rule_preserves_extensions_in_the_replacement_payload() {
    let mut rules = json!([{
        "action":"add", "priority":7,
        "condition":{
            "match_type":"match_all", "negate":false,
            "condition_items":[
                {"type":"keyword","operator":"contain","keyword":"old","locale":"zh-CN"},
                {"type":"future","operator":"future_op","future_value":{"tags":["a","b"],"limit":null}}
            ]
        }
    }]);
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"groups":[{"group_id":"ofg","rules":{"rules":rules}}]})),
        success(json!({})),
    ])
    .await;
    let client = client_for(addr);
    let groups = client.im().feed_groups();
    let option = user();
    let data = groups
        .batch_query(&["ofg"], None, &option)
        .await
        .unwrap()
        .data
        .unwrap();
    let mut edited = data.groups.unwrap().pop().unwrap().rules.unwrap().rules;
    edited[0].condition.condition_items[0].keyword = Some("new".into());
    let update = UpdateFeedGroup::new().rules(&edited);
    groups.update("ofg", &update, None, &option).await.unwrap();

    rules[0]["condition"]["condition_items"][0]["keyword"] = json!("new");
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    check(
        &requests[1],
        "PUT /open-apis/im/v1/groups/ofg",
        "im-user",
        Some(json!({
            "feed_group_updater":{"rules":{"rules":rules},"update_fields":[2]}
        })),
    );
    server.abort();
}

#[tokio::test]
async fn item_pages_omit_the_first_cursor_and_preserve_both_lists_without_chat_lookups() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({
            "items":[{"feed_id":"oc_a","feed_type":"chat","update_time":"1767196800000"}],
            "deleted_items":[{"feed_id":"oc_b","feed_type":"chat","update_time":"1767196800001"}],
            "has_more":true,"page_token":"x/y"
        })),
        success(json!({"items":[],"has_more":true,"page_token":""})),
        success(json!({"deleted_items":[{"feed_id":"oc_b"}],"has_more":true})),
    ])
    .await;
    let client = client_for(addr);
    let groups = client.im().feed_groups();
    let option = user();
    let query = FeedGroupListQuery::new()
        .page(PageQuery::new().page_size(4).page_token(""))
        .start_time(10);
    let first = groups
        .list_item("ofg/1", &query, &option)
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(
        first.items.as_ref().unwrap()[0].update_time.as_deref(),
        Some("1767196800000")
    );
    assert_eq!(
        first.deleted_items.as_ref().unwrap()[0].feed_id.as_deref(),
        Some("oc_b")
    );
    assert_eq!(first.next_page_token(), Some("x/y"));
    let next = query.page(query.page.page_token(first.next_page_token()));
    let last = groups
        .list_item("ofg/1", &next, &option)
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(last.next_page_token(), None);
    let lookup = groups
        .batch_query_item("ofg/1", &["oc_b".parse().unwrap()], &option)
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(lookup.next_page_token(), None);
    assert_eq!(
        lookup.deleted_items.unwrap()[0].feed_id.as_deref(),
        Some("oc_b")
    );
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    check(
        &requests[0],
        "GET /open-apis/im/v1/groups/ofg%2F1/list_item?page_size=4&start_time=10",
        "im-user",
        None,
    );
    check(
        &requests[1],
        "GET /open-apis/im/v1/groups/ofg%2F1/list_item?page_size=4&page_token=x%2Fy&start_time=10",
        "im-user",
        None,
    );
    check(
        &requests[2],
        "POST /open-apis/im/v1/groups/ofg%2F1/batch_query_item",
        "im-user",
        Some(json!({
            "items":[{"feed_id":"oc_b","feed_type":"chat"}]
        })),
    );
    server.abort();
}

#[tokio::test]
async fn chat_membership_writes_keep_item_errors_on_success() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({
        "failed_items":[{"item":{"feed_id":"invalid","feed_type":"chat"},
            "error_code":240001,"error_message":"feed_id is invalid"}]
    }))])
    .await;
    let client = client_for(addr);
    let groups = client.im().feed_groups();
    let option = user();
    let ids = ["oc_a", "invalid"].map(|id| id.parse().unwrap());
    for response in [
        groups.batch_add_item("ofg/1", &ids, &option).await.unwrap(),
        groups
            .batch_remove_item("ofg/1", &ids, &option)
            .await
            .unwrap(),
    ] {
        assert!(response.success());
        let failures = response.data.unwrap().failed_items.unwrap();
        assert_eq!(failures.len(), 1);
        assert_eq!(
            failures[0].item.as_ref().unwrap().feed_id.as_deref(),
            Some("invalid")
        );
        assert_eq!(failures[0].error_code, Some(240001));
        assert_eq!(
            failures[0].error_message.as_deref(),
            Some("feed_id is invalid")
        );
    }
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    for (request, method) in requests.iter().zip(["batch_add_item", "batch_remove_item"]) {
        check(
            request,
            &format!("POST /open-apis/im/v1/groups/ofg%2F1/{method}"),
            "im-user",
            Some(json!({
                "items":[{"feed_id":"oc_a","feed_type":"chat"},{"feed_id":"invalid","feed_type":"chat"}]
            })),
        );
    }
    server.abort();
}
