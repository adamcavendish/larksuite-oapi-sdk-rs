//! Exercise the public typed resources against the Go service request contracts.

use larksuite_oapi_sdk_rs::service::go_compatibility::GoCompatibilityEndpoint;
use larksuite_oapi_sdk_rs::{
    AccessTokenType, ApiReq, LarkClient, LarkError, ReqBody, RequestOption, service,
};
use serde_json::json;

use crate::common::{self, check, http_response, mock_server_with_requests, success};

fn client(addr: std::net::SocketAddr) -> LarkClient {
    LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .max_attempts(2)
        .build()
        .unwrap()
}

fn user() -> RequestOption {
    RequestOption {
        user_access_token: Some("user".into()),
        ..Default::default()
    }
}

fn tenant() -> RequestOption {
    RequestOption {
        tenant_access_token: Some("tenant".into()),
        ..Default::default()
    }
}

#[tokio::test]
async fn aily_v1_requests() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = client(addr);
    client
        .aily()
        .agent_artifact()
        .get("agent_id-1", "agent_artifact_id-1", &user())
        .await
        .unwrap();
    let mut body = service::aily::v1::CreateAgentAgentChatReqBody::default();
    body.stream = Some(false);
    let mut message = service::aily::v1::AgentUserMessage::default();
    message.agent_attachment_ids = Some(vec!["attachment".into()]);
    body.user_message = Some(message);
    client
        .aily()
        .agent_chat()
        .create("agent_id-1", &body, &user())
        .await
        .unwrap();
    client
        .aily()
        .agent_chat()
        .get("agent_id-1", "agent_chat_id-1", &user())
        .await
        .unwrap();
    let mut body = service::aily::v1::CreateAgentAgentChatSessionReqBody::default();
    body.name = Some("sample".into());
    client
        .aily()
        .agent_session()
        .create("agent_id-1", &body, &user())
        .await
        .unwrap();
    client
        .aily()
        .agent_session()
        .delete("agent_id-1", "agent_chat_session_id-1", &user())
        .await
        .unwrap();
    client
        .aily()
        .agent_session()
        .get("agent_id-1", "agent_chat_session_id-1", &user())
        .await
        .unwrap();
    let mut query = service::aily::v1::ListAgentAgentChatSessionQuery::default();
    query.page_size = Some(20);
    client
        .aily()
        .agent_session()
        .list("agent_id-1", &query, &user())
        .await
        .unwrap();
    let mut body = service::aily::v1::CheckAgentAgentVisibilityReqBody::default();
    body.channel_type = Some("sample".into());
    client
        .aily()
        .agent_visibility()
        .check("agent_id-1", &body, &user())
        .await
        .unwrap();
    let mut query = service::aily::v1::ListTenantAppStatQuery::default();
    query.start_at = Some("test".into());
    client
        .aily()
        .tenant_app_stat()
        .list(&query, &tenant())
        .await
        .unwrap();
    server.abort();
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 9);
    check(
        &requests[0],
        "GET /open-apis/aily/v1/agents/agent_id-1/artifacts/agent_artifact_id-1",
        "user",
        None,
    );
    check(
        &requests[1],
        "POST /open-apis/aily/v1/agents/agent_id-1/chats",
        "user",
        Some(json!({"stream": false, "user_message":{"agent_attachment_ids":["attachment"]}})),
    );
    check(
        &requests[2],
        "GET /open-apis/aily/v1/agents/agent_id-1/chats/agent_chat_id-1",
        "user",
        None,
    );
    check(
        &requests[3],
        "POST /open-apis/aily/v1/agents/agent_id-1/sessions",
        "user",
        Some(json!({"name": "sample"})),
    );
    check(
        &requests[4],
        "DELETE /open-apis/aily/v1/agents/agent_id-1/sessions/agent_chat_session_id-1",
        "user",
        None,
    );
    check(
        &requests[5],
        "GET /open-apis/aily/v1/agents/agent_id-1/sessions/agent_chat_session_id-1",
        "user",
        None,
    );
    check(
        &requests[6],
        "GET /open-apis/aily/v1/agents/agent_id-1/sessions?page_size=20",
        "user",
        None,
    );
    check(
        &requests[7],
        "POST /open-apis/aily/v1/agents/agent_id-1/agent_visibility/check",
        "user",
        Some(json!({"channel_type": "sample"})),
    );
    check(
        &requests[8],
        "GET /open-apis/aily/v1/app_stats?start_at=test",
        "tenant",
        None,
    );
}

#[tokio::test]
async fn apaas_v1_requests() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = client(addr);
    let mut body = service::apaas::v1::QueryTenantAppMetricsReqBody::default();
    body.namespaces = Some(vec!["one".into()]);
    client
        .apaas()
        .tenant_app_metrics()
        .query(&body, &user())
        .await
        .unwrap();
    server.abort();
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    check(
        &requests[0],
        "POST /open-apis/apaas/v1/tenant_app_metrics/query",
        "user",
        Some(json!({"namespaces": ["one"]})),
    );
}

#[tokio::test]
async fn approval_v4_requests() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = client(addr);
    let mut query = service::approval::v4::ListDistrictQuery::default();
    query.page_size = Some(20);
    client
        .approval()
        .district()
        .list(&query, &user())
        .await
        .unwrap();
    let mut query = service::approval::v4::SearchDistrictQuery::default();
    query.locale = Some("test".into());
    let mut body = service::approval::v4::SearchDistrictReqBody::default();
    body.district_ids = Some(vec!["one".into()]);
    client
        .approval()
        .district()
        .search(&query, &body, &user())
        .await
        .unwrap();
    let mut body = service::approval::v4::AddCcInstanceReqBody::default();
    body.instance_code = Some("sample".into());
    client
        .approval()
        .instance
        .add_cc(Some("open_id"), &body, &user())
        .await
        .unwrap();
    let mut query = service::approval::v4::DetailInstanceQuery::default();
    query.instance_code = Some("test".into());
    client
        .approval()
        .instance
        .detail(&query, &user())
        .await
        .unwrap();
    let mut query = service::approval::v4::InitiatedInstanceQuery::default();
    query.page_size = Some(20);
    client
        .approval()
        .instance
        .initiated(&query, &user())
        .await
        .unwrap();
    let mut body = service::approval::v4::RecallInstanceReqBody::default();
    body.instance_code = Some("sample".into());
    client
        .approval()
        .instance
        .recall(&body, &user())
        .await
        .unwrap();
    let mut body = service::approval::v4::RemindInstanceReqBody::default();
    body.instance_code = Some("sample".into());
    client
        .approval()
        .instance
        .remind(&body, &user())
        .await
        .unwrap();
    let mut body = service::approval::v4::SubscriptionInstanceReqBody::default();
    body.subscription_type = Some("sample".into());
    client
        .approval()
        .instance
        .subscribe(&body, &user())
        .await
        .unwrap();
    client
        .approval()
        .instance
        .unsubscribe(Some("test"), &user())
        .await
        .unwrap();
    let mut body = service::approval::v4::AddSignTaskReqBody::default();
    body.instance_code = Some("sample".into());
    body.task_id = Some("task".into());
    client
        .approval()
        .task
        .add_sign(Some("open_id"), &body, &user())
        .await
        .unwrap();
    let mut body = service::approval::v4::ForwardTaskReqBody::default();
    body.instance_code = Some("sample".into());
    body.task_id = Some("task".into());
    body.transfer_user_id = Some("recipient".into());
    client
        .approval()
        .task
        .forward(Some("open_id"), &body, &user())
        .await
        .unwrap();
    let mut query = service::approval::v4::ListTaskQuery::default();
    query.page_size = Some(20);
    client.approval().task.list(&query, &user()).await.unwrap();
    let mut body = service::approval::v4::PassTaskReqBody::default();
    body.instance_code = Some("sample".into());
    body.task_id = Some("task".into());
    client.approval().task.pass(&body, &user()).await.unwrap();
    let mut body = service::approval::v4::RefuseTaskReqBody::default();
    body.instance_code = Some("sample".into());
    body.task_id = Some("task".into());
    client.approval().task.refuse(&body, &user()).await.unwrap();
    let mut body = service::approval::v4::RollbackTaskReqBody::default();
    body.instance_code = Some("sample".into());
    body.task_id = Some("task".into());
    client
        .approval()
        .task
        .rollback(&body, &user())
        .await
        .unwrap();
    let mut body = service::approval::v4::SubscriptionTaskReqBody::default();
    body.subscription_type = Some("sample".into());
    client
        .approval()
        .task
        .subscribe(&body, &user())
        .await
        .unwrap();
    client
        .approval()
        .task
        .unsubscribe(Some("test"), &user())
        .await
        .unwrap();
    server.abort();
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 17);
    check(
        &requests[0],
        "GET /open-apis/approval/v4/districts?page_size=20",
        "user",
        None,
    );
    check(
        &requests[1],
        "POST /open-apis/approval/v4/districts/search?locale=test",
        "user",
        Some(json!({"district_ids": ["one"]})),
    );
    check(
        &requests[2],
        "POST /open-apis/approval/v4/instances/add_cc?user_id_type=open_id",
        "user",
        Some(json!({"instance_code": "sample"})),
    );
    check(
        &requests[3],
        "GET /open-apis/approval/v4/instances/detail?instance_code=test",
        "user",
        None,
    );
    check(
        &requests[4],
        "GET /open-apis/approval/v4/instances/initiated?page_size=20",
        "user",
        None,
    );
    check(
        &requests[5],
        "POST /open-apis/approval/v4/instances/recall",
        "user",
        Some(json!({"instance_code": "sample"})),
    );
    check(
        &requests[6],
        "POST /open-apis/approval/v4/instances/remind",
        "user",
        Some(json!({"instance_code": "sample"})),
    );
    check(
        &requests[7],
        "POST /open-apis/approval/v4/instances/subscription",
        "user",
        Some(json!({"subscription_type": "sample"})),
    );
    check(
        &requests[8],
        "DELETE /open-apis/approval/v4/instances/subscription?subscription_type=test",
        "user",
        None,
    );
    check(
        &requests[9],
        "POST /open-apis/approval/v4/tasks/add_sign?user_id_type=open_id",
        "user",
        Some(json!({"task_id":"task","instance_code": "sample"})),
    );
    check(
        &requests[10],
        "POST /open-apis/approval/v4/tasks/forward?user_id_type=open_id",
        "user",
        Some(json!({"task_id":"task","transfer_user_id":"recipient","instance_code": "sample"})),
    );
    check(
        &requests[11],
        "GET /open-apis/approval/v4/tasks?page_size=20",
        "user",
        None,
    );
    check(
        &requests[12],
        "POST /open-apis/approval/v4/tasks/pass",
        "user",
        Some(json!({"task_id":"task","instance_code": "sample"})),
    );
    check(
        &requests[13],
        "POST /open-apis/approval/v4/tasks/refuse",
        "user",
        Some(json!({"task_id":"task","instance_code": "sample"})),
    );
    check(
        &requests[14],
        "POST /open-apis/approval/v4/tasks/rollback",
        "user",
        Some(json!({"task_id":"task","instance_code": "sample"})),
    );
    check(
        &requests[15],
        "POST /open-apis/approval/v4/tasks/subscription",
        "user",
        Some(json!({"subscription_type": "sample"})),
    );
    check(
        &requests[16],
        "DELETE /open-apis/approval/v4/tasks/subscription?subscription_type=test",
        "user",
        None,
    );
}

#[tokio::test]
async fn bitable_v1_requests() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = client(addr);
    client
        .bitable()
        .block_workflow()
        .list("app_token-1", &user())
        .await
        .unwrap();
    client
        .bitable()
        .field_group()
        .create("app_token-1", "table_id-1", &Default::default(), &user())
        .await
        .unwrap();
    let mut body = service::bitable::v1::UpgradeAppTableFormReqBody::default();
    body.form_name = Some("sample".into());
    client
        .bitable()
        .form
        .upgrade("app_token-1", "table_id-1", "form_id-1", &body, &user())
        .await
        .unwrap();
    server.abort();
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    check(
        &requests[0],
        "GET /open-apis/bitable/v1/apps/app_token-1/block_workflows",
        "user",
        None,
    );
    check(
        &requests[1],
        "POST /open-apis/bitable/v1/apps/app_token-1/tables/table_id-1/field_groups",
        "user",
        Some(json!({})),
    );
    check(
        &requests[2],
        "POST /open-apis/bitable/v1/apps/app_token-1/tables/table_id-1/forms/form_id-1/upgrade",
        "user",
        Some(json!({"form_name": "sample"})),
    );
}

#[tokio::test]
async fn contact_v3_requests() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = client(addr);
    let mut body = service::contact::v3::BasicBatchUserReqBody::default();
    body.user_ids = Some(vec!["one".into()]);
    client
        .contact()
        .user
        .basic_batch(Some("open_id"), &body, &user())
        .await
        .unwrap();
    server.abort();
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    check(
        &requests[0],
        "POST /open-apis/contact/v3/users/basic_batch?user_id_type=open_id",
        "user",
        Some(json!({"user_ids": ["one"]})),
    );
}

#[tokio::test]
async fn corehr_v2_requests() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = client(addr);
    let mut body = service::corehr::v2::QueryMultiTimelineCompanyReqBody::default();
    body.company_ids = Some(vec!["one".into()]);
    client
        .corehr_v2()
        .company
        .query_multi_timeline(&body, &tenant())
        .await
        .unwrap();
    let mut query = service::corehr::v2::QueryMultiTimelineCostCenterQuery::default();
    query.page_size = Some(20);
    let mut body = service::corehr::v2::QueryMultiTimelineCostCenterReqBody::default();
    body.cost_center_ids = Some(vec!["one".into()]);
    client
        .corehr_v2()
        .cost_center
        .query_multi_timeline(&query, &body, &tenant())
        .await
        .unwrap();
    let mut query = service::corehr::v2::TreeCostCenterQuery::default();
    query.page_size = Some(20);
    let mut body = service::corehr::v2::TreeCostCenterReqBody::default();
    body.need_inactive = Some(false);
    client
        .corehr_v2()
        .cost_center
        .tree(&query, &body, &user())
        .await
        .unwrap();
    let mut body = service::corehr::v2::CreateEmpCustomOrgEmployeeCustomOrgReqBody::default();
    body.user_id = Some("sample".into());
    client
        .corehr_v2()
        .employee_custom_org()
        .create(Some("open_id"), &body, &tenant())
        .await
        .unwrap();
    let mut body = service::corehr::v2::DelEmployeeCustomOrgReqBody::default();
    body.user_id = Some("sample".into());
    client
        .corehr_v2()
        .employee_custom_org()
        .delete(Some("open_id"), &body, &tenant())
        .await
        .unwrap();
    let mut body = service::corehr::v2::EditEmpCustomOrgEmployeeCustomOrgReqBody::default();
    body.user_id = Some("sample".into());
    client
        .corehr_v2()
        .employee_custom_org()
        .edit(Some("open_id"), &body, &tenant())
        .await
        .unwrap();
    let mut query = service::corehr::v2::EmploymentCustomOrgRecordEmployeeCustomOrgQuery::default();
    query.user_ids = Some(vec!["u1".into(), "u2".into()]);
    client
        .corehr_v2()
        .employee_custom_org()
        .list_records(&query, &tenant())
        .await
        .unwrap();
    let mut query = service::corehr::v2::QuerybyidEmployeeCustomOrgQuery::default();
    query.job_data_custom_org_id = Some("test".into());
    client
        .corehr_v2()
        .employee_custom_org()
        .get(&query, &tenant())
        .await
        .unwrap();
    let mut body = service::corehr::v2::QueryMultiTimelineLocationReqBody::default();
    body.location_ids = Some(vec!["one".into()]);
    client
        .corehr_v2()
        .location
        .query_multi_timeline(&body, &tenant())
        .await
        .unwrap();
    let mut body = service::corehr::v2::EditProbationReqBody::default();
    body.employment_id = Some("sample".into());
    client
        .corehr_v2()
        .probation
        .edit(Some("open_id"), &body, &tenant())
        .await
        .unwrap();
    let mut body = service::corehr::v2::QueryProcessFlowDataTemplateReq::default();
    body.flow_definition_id = Some("sample".into());
    client
        .corehr_v2()
        .flow_data_template()
        .create(Some("open_id"), &body, &tenant())
        .await
        .unwrap();
    let mut query = service::corehr::v2::CreateProcessStartQuery::default();
    query.user_id_type = Some("open_id".into());
    let mut body = service::corehr::v2::StartProcessParam::default();
    body.flow_definition_id = Some("sample".into());
    client
        .corehr_v2()
        .process_start()
        .create(&query, &body, &tenant())
        .await
        .unwrap();
    server.abort();
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 12);
    check(
        &requests[0],
        "POST /open-apis/corehr/v2/companies/query_multi_timeline",
        "tenant",
        Some(json!({"company_ids": ["one"]})),
    );
    check(
        &requests[1],
        "POST /open-apis/corehr/v2/cost_centers/query_multi_timeline?page_size=20",
        "tenant",
        Some(json!({"cost_center_ids": ["one"]})),
    );
    check(
        &requests[2],
        "POST /open-apis/corehr/v2/cost_centers/tree?page_size=20",
        "user",
        Some(json!({"need_inactive": false})),
    );
    check(
        &requests[3],
        "POST /open-apis/corehr/v2/custom_org/create_emp_custom_org?user_id_type=open_id",
        "tenant",
        Some(json!({"user_id": "sample"})),
    );
    check(
        &requests[4],
        "POST /open-apis/corehr/v2/custom_org/del?user_id_type=open_id",
        "tenant",
        Some(json!({"user_id": "sample"})),
    );
    check(
        &requests[5],
        "POST /open-apis/corehr/v2/custom_org/edit_emp_custom_org?user_id_type=open_id",
        "tenant",
        Some(json!({"user_id": "sample"})),
    );
    check(
        &requests[6],
        "GET /open-apis/corehr/v2/custom_org/employment_custom_org_record?user_ids=u1&user_ids=u2",
        "tenant",
        None,
    );
    check(
        &requests[7],
        "GET /open-apis/corehr/v2/custom_org/querybyid?job_data_custom_org_id=test",
        "tenant",
        None,
    );
    check(
        &requests[8],
        "POST /open-apis/corehr/v2/locations/query_multi_timeline",
        "tenant",
        Some(json!({"location_ids": ["one"]})),
    );
    check(
        &requests[9],
        "POST /open-apis/corehr/v2/probation/edit?user_id_type=open_id",
        "tenant",
        Some(json!({"employment_id": "sample"})),
    );
    check(
        &requests[10],
        "POST /open-apis/corehr/v2/query_flow_data_template?user_id_type=open_id",
        "tenant",
        Some(json!({"flow_definition_id": "sample"})),
    );
    check(
        &requests[11],
        "POST /open-apis/corehr/v2/process_start?user_id_type=open_id",
        "tenant",
        Some(json!({"flow_definition_id": "sample"})),
    );
}

#[tokio::test]
async fn drive_v1_requests() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = client(addr);
    let mut query = service::drive::v1::CreateFileCommentReplyQuery::default();
    query.file_type = Some("docx".into());
    let mut body = service::drive::v1::CreateFileCommentReplyReqBody::default();
    body.extra = Some("sample".into());
    client
        .drive()
        .file_comment_reply
        .create("file_token-1", "comment_id-1", &query, &body, &user())
        .await
        .unwrap();
    client
        .drive()
        .user()
        .unsubscribe(Some("test"), &user())
        .await
        .unwrap();
    let mut body = service::drive::v1::SubscriptionUserReqBody::default();
    body.event_type = Some("sample".into());
    client
        .drive()
        .user()
        .subscribe(&body, &user())
        .await
        .unwrap();
    client
        .drive()
        .user()
        .subscription_status(Some("test"), &user())
        .await
        .unwrap();
    server.abort();
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 4);
    check(
        &requests[0],
        "POST /open-apis/drive/v1/files/file_token-1/comments/comment_id-1/replies?file_type=docx",
        "user",
        Some(json!({"extra": "sample"})),
    );
    check(
        &requests[1],
        "DELETE /open-apis/drive/v1/user/remove_subscription?event_type=test",
        "user",
        None,
    );
    check(
        &requests[2],
        "POST /open-apis/drive/v1/user/subscription",
        "user",
        Some(json!({"event_type": "sample"})),
    );
    check(
        &requests[3],
        "GET /open-apis/drive/v1/user/subscription_status?event_type=test",
        "user",
        None,
    );
}

#[tokio::test]
async fn drive_v2_requests() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = client(addr);
    let mut body = service::drive::v2::UpdateReactionCommentReactionReqBody::default();
    body.notify = Some(false);
    client
        .drive_v2()
        .comment_reaction()
        .update_reaction("file_token-1", Some("docx"), &body, &user())
        .await
        .unwrap();
    server.abort();
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    check(
        &requests[0],
        "POST /open-apis/drive/v2/files/file_token-1/comments/reaction?file_type=docx",
        "user",
        Some(json!({"notify": false})),
    );
}

#[tokio::test]
async fn event_v1_requests() {
    let (addr, server, requests) =
        mock_server_with_requests(vec![success(json!({"online_instance_cnt":0}))]).await;
    let client = client(addr);
    assert_eq!(
        client
            .event()
            .connection()
            .get(&tenant())
            .await
            .unwrap()
            .data
            .unwrap()
            .online_instance_cnt,
        Some(0)
    );
    server.abort();
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    check(
        &requests[0],
        "GET /open-apis/event/v1/connection",
        "tenant",
        None,
    );
}

#[tokio::test]
async fn mail_v1_requests() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = client(addr);
    let mut body = service::mail::v1::SearchMultiEntityReqBody::default();
    body.query = Some("sample".into());
    client
        .mail()
        .multi_entity()
        .search(Some("open_id"), &body, &user())
        .await
        .unwrap();
    client
        .mail()
        .user_mailbox
        .accessible_mailboxes("user_mailbox_id-1", &user())
        .await
        .unwrap();
    client
        .mail()
        .user_mailbox
        .profile("user_mailbox_id-1", &user())
        .await
        .unwrap();
    let mut label = service::mail::LabelInput::default();
    label.name = Some("new".into());
    let mut body = service::mail::CreateUserMailboxLabelReqBody::default();
    body.label = Some(label);
    client
        .mail()
        .user_mailbox_label
        .create("user_mailbox_id-1", &body, &user())
        .await
        .unwrap();
    client
        .mail()
        .user_mailbox_label
        .delete("user_mailbox_id-1", "label_id-1", &user())
        .await
        .unwrap();
    let mut label = service::mail::LabelInput::default();
    label.name = Some("new".into());
    let mut body = service::mail::PatchUserMailboxLabelReqBody::default();
    body.label = Some(label);
    client
        .mail()
        .user_mailbox_label
        .patch("user_mailbox_id-1", "label_id-1", &body, &user())
        .await
        .unwrap();
    let mut query = service::mail::v1::ListThreadMessageUserMailboxMessageQuery::default();
    query.include_spam_trash = Some(false);
    client
        .mail()
        .user_mailbox_message
        .list_thread_message("user_mailbox_id-1", "thread_id-1", &query, &user())
        .await
        .unwrap();
    client
        .mail()
        .user_mailbox_setting
        .get_signatures("user_mailbox_id-1", &user())
        .await
        .unwrap();
    client
        .mail()
        .user_mailbox_setting
        .send_as("user_mailbox_id-1", &user())
        .await
        .unwrap();
    let mut template = service::mail::Template::default();
    template.name = Some("example".into());
    let mut create = service::mail::CreateUserMailboxTemplateReqBody::default();
    create.template = Some(template.clone());
    let mut update = service::mail::UpdateUserMailboxTemplateReqBody::default();
    update.template = Some(template);
    client
        .mail()
        .user_mailbox_template()
        .create("user_mailbox_id-1", &create, &user())
        .await
        .unwrap();
    client
        .mail()
        .user_mailbox_template()
        .delete("user_mailbox_id-1", "template_id-1", &user())
        .await
        .unwrap();
    client
        .mail()
        .user_mailbox_template()
        .get("user_mailbox_id-1", "template_id-1", &user())
        .await
        .unwrap();
    client
        .mail()
        .user_mailbox_template()
        .list("user_mailbox_id-1", &user())
        .await
        .unwrap();
    client
        .mail()
        .user_mailbox_template()
        .update("user_mailbox_id-1", "template_id-1", &update, &user())
        .await
        .unwrap();
    server.abort();
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 14);
    check(
        &requests[0],
        "POST /open-apis/mail/v1/multi_entity/search?user_id_type=open_id",
        "user",
        Some(json!({"query": "sample"})),
    );
    check(
        &requests[1],
        "GET /open-apis/mail/v1/user_mailboxes/user_mailbox_id-1/accessible_mailboxes",
        "user",
        None,
    );
    check(
        &requests[2],
        "GET /open-apis/mail/v1/user_mailboxes/user_mailbox_id-1/profile",
        "user",
        None,
    );
    check(
        &requests[3],
        "POST /open-apis/mail/v1/user_mailboxes/user_mailbox_id-1/labels",
        "user",
        Some(json!({"label":{"name":"new"}})),
    );
    check(
        &requests[4],
        "DELETE /open-apis/mail/v1/user_mailboxes/user_mailbox_id-1/labels/label_id-1",
        "user",
        None,
    );
    check(
        &requests[5],
        "PATCH /open-apis/mail/v1/user_mailboxes/user_mailbox_id-1/labels/label_id-1",
        "user",
        Some(json!({"label":{"name":"new"}})),
    );
    check(
        &requests[6],
        "GET /open-apis/mail/v1/user_mailboxes/user_mailbox_id-1/threads/thread_id-1/messages?include_spam_trash=false",
        "user",
        None,
    );
    check(
        &requests[7],
        "GET /open-apis/mail/v1/user_mailboxes/user_mailbox_id-1/settings/signatures",
        "user",
        None,
    );
    check(
        &requests[8],
        "GET /open-apis/mail/v1/user_mailboxes/user_mailbox_id-1/settings/send_as",
        "user",
        None,
    );
    check(
        &requests[9],
        "POST /open-apis/mail/v1/user_mailboxes/user_mailbox_id-1/templates",
        "user",
        Some(json!({"template":{"name":"example"}})),
    );
    check(
        &requests[10],
        "DELETE /open-apis/mail/v1/user_mailboxes/user_mailbox_id-1/templates/template_id-1",
        "user",
        None,
    );
    check(
        &requests[11],
        "GET /open-apis/mail/v1/user_mailboxes/user_mailbox_id-1/templates/template_id-1",
        "user",
        None,
    );
    check(
        &requests[12],
        "GET /open-apis/mail/v1/user_mailboxes/user_mailbox_id-1/templates",
        "user",
        None,
    );
    check(
        &requests[13],
        "PUT /open-apis/mail/v1/user_mailboxes/user_mailbox_id-1/templates/template_id-1",
        "user",
        Some(json!({"template":{"name":"example"}})),
    );
}

#[tokio::test]
async fn performance_v1_requests() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = client(addr);
    let mut body = service::performance::v1::QueryReviewDataReqBody::default();
    body.start_time = Some("sample".into());
    client
        .performance()
        .review_data()
        .query(Some("open_id"), &body, &user())
        .await
        .unwrap();
    let mut query = service::performance::v1::ListSemesterQuery::default();
    query.start_time = Some("test".into());
    client
        .performance()
        .semester()
        .list(&query, &tenant())
        .await
        .unwrap();
    let mut body = service::performance::v1::FindByPageStageTaskReqBody::default();
    body.semester_id = Some("sample".into());
    client
        .performance()
        .stage_task()
        .find_by_page(Some("open_id"), &body, &tenant())
        .await
        .unwrap();
    let mut body = service::performance::v1::FindByUserListStageTaskReqBody::default();
    body.semester_id = Some("sample".into());
    client
        .performance()
        .stage_task()
        .find_by_user_list(Some("open_id"), &body, &user())
        .await
        .unwrap();
    server.abort();
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 4);
    check(
        &requests[0],
        "POST /open-apis/performance/v1/review_datas/query?user_id_type=open_id",
        "user",
        Some(json!({"start_time": "sample"})),
    );
    check(
        &requests[1],
        "GET /open-apis/performance/v1/semesters?start_time=test",
        "tenant",
        None,
    );
    check(
        &requests[2],
        "POST /open-apis/performance/v1/stage_tasks/find_by_page?user_id_type=open_id",
        "tenant",
        Some(json!({"semester_id": "sample"})),
    );
    check(
        &requests[3],
        "POST /open-apis/performance/v1/stage_tasks/find_by_user_list?user_id_type=open_id",
        "user",
        Some(json!({"semester_id": "sample"})),
    );
}

#[tokio::test]
async fn security_and_compliance_v1_requests() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = client(addr);
    client
        .security_and_compliance()
        .multi_geo_entity()
        .get(&user())
        .await
        .unwrap();
    let mut body = service::security_and_compliance::v1::CancelUserMigrationReqBody::default();
    body.user_ids = Some(vec!["one".into()]);
    client
        .security_and_compliance()
        .user_migration()
        .cancel(Some("open_id"), &body, &user())
        .await
        .unwrap();
    let mut body = service::security_and_compliance::v1::CreateUserMigrationReqBody::default();
    body.user_ids = Some(vec!["one".into()]);
    body.dest_geo = Some("us".into());
    client
        .security_and_compliance()
        .user_migration()
        .create(Some("open_id"), &body, &user())
        .await
        .unwrap();
    client
        .security_and_compliance()
        .user_migration()
        .get("user_id-1", Some("open_id"), &user())
        .await
        .unwrap();
    let mut body = service::security_and_compliance::v1::SearchUserMigrationReqBody::default();
    body.user_ids = Some(vec!["one".into()]);
    client
        .security_and_compliance()
        .user_migration()
        .search(Some("open_id"), &body, &user())
        .await
        .unwrap();
    server.abort();
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 5);
    check(
        &requests[0],
        "GET /open-apis/security_and_compliance/v1/multi_geo_entity/tenant",
        "user",
        None,
    );
    check(
        &requests[1],
        "POST /open-apis/security_and_compliance/v1/user_migrations/cancel?user_id_type=open_id",
        "user",
        Some(json!({"user_ids": ["one"]})),
    );
    check(
        &requests[2],
        "POST /open-apis/security_and_compliance/v1/user_migrations?user_id_type=open_id",
        "user",
        Some(json!({"user_ids": ["one"],"dest_geo":"us"})),
    );
    check(
        &requests[3],
        "GET /open-apis/security_and_compliance/v1/user_migrations/user_id-1?user_id_type=open_id",
        "user",
        None,
    );
    check(
        &requests[4],
        "POST /open-apis/security_and_compliance/v1/user_migrations/search?user_id_type=open_id",
        "user",
        Some(json!({"user_ids": ["one"]})),
    );
}

#[tokio::test]
async fn spark_v1_requests() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = client(addr);
    let mut body = service::spark::v1::CreateAppReqBody::default();
    body.name = Some("sample".into());
    client
        .spark()
        .app
        .create_typed(&body, &user())
        .await
        .unwrap();
    client
        .spark()
        .app
        .get_app_visibility_typed("app_id-1", Some("open_id"), &user())
        .await
        .unwrap();
    let mut body = service::spark::v1::PatchAppReqBody::default();
    body.name = Some("sample".into());
    client
        .spark()
        .app
        .patch_typed("app_id-1", &body, &user())
        .await
        .unwrap();
    let mut body = service::spark::v1::UpdateAppVisibilityAppReqBody::default();
    body.require_login = Some(false);
    client
        .spark()
        .app
        .update_app_visibility_typed("app_id-1", Some("open_id"), &body, &user())
        .await
        .unwrap();
    client
        .spark()
        .app_enum
        .get_enum_detail_typed("app_id-1", "enum_name-1", Some("test"), &user())
        .await
        .unwrap();
    let mut query = service::spark::v1::GetEnumListAppEnumQuery::default();
    query.page_size = Some(20);
    client
        .spark()
        .app_enum
        .get_enum_list_typed("app_id-1", &query, &user())
        .await
        .unwrap();
    let mut body = service::spark::v1::UploadCompleteAppStorageReqBody::default();
    body.upload_id = Some("sample".into());
    client
        .spark()
        .app_storage
        .upload_complete_typed("app_id-1", &body, &user())
        .await
        .unwrap();
    let mut body = service::spark::v1::UploadInitializeAppStorageReqBody::default();
    body.file_name = Some("sample".into());
    client
        .spark()
        .app_storage
        .upload_initialize_typed("app_id-1", &body, &user())
        .await
        .unwrap();
    let mut query = service::spark::v1::BatchUpdateTableRecordsAppTableQuery::default();
    query.env = Some("test".into());
    let mut body = service::spark::v1::BatchUpdateTableRecordsAppTableReqBody::default();
    body.records = Some("[]".into());
    client
        .spark()
        .app_table
        .batch_update_table_records_typed("app_id-1", "table_name-1", &query, &body, &user())
        .await
        .unwrap();
    let mut query = service::spark::v1::DeleteTableRecordsAppTableQuery::default();
    query.filter = Some("active".into());
    client
        .spark()
        .app_table
        .delete_table_records_typed("app_id-1", "table_name-1", &query, &user())
        .await
        .unwrap();
    let mut query = service::spark::v1::GetTableRecordListAppTableQuery::default();
    query.page_size = Some(20);
    client
        .spark()
        .app_table
        .get_table_record_list_typed("app_id-1", "table_name-1", &query, &user())
        .await
        .unwrap();
    let mut query = service::spark::v1::PatchTableRecordsAppTableQuery::default();
    query.filter = Some("active".into());
    let mut body = service::spark::v1::PatchTableRecordsAppTableReqBody::default();
    body.record = Some("{}".into());
    client
        .spark()
        .app_table
        .patch_table_records_typed("app_id-1", "table_name-1", &query, &body, &user())
        .await
        .unwrap();
    let mut query = service::spark::v1::PostTableRecordsAppTableQuery::default();
    query.columns = Some("test".into());
    let mut body = service::spark::v1::PostTableRecordsAppTableReqBody::default();
    body.records = Some("[]".into());
    client
        .spark()
        .app_table
        .post_table_records_typed("app_id-1", "table_name-1", &query, &body, &user())
        .await
        .unwrap();
    let mut query = service::spark::v1::GetViewRecordListAppViewQuery::default();
    query.page_size = Some(20);
    client
        .spark()
        .app_view
        .get_view_record_list_typed("app_id-1", "view_name-1", &query, &user())
        .await
        .unwrap();
    let mut body = service::spark::v1::IdConvertDirectoryUserReqBody::default();
    body.id_convert_type = Some(1);
    client
        .spark()
        .directory_user
        .id_convert_typed(&body, &user())
        .await
        .unwrap();
    server.abort();
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 15);
    check(
        &requests[0],
        "POST /open-apis/spark/v1/apps",
        "user",
        Some(json!({"name": "sample"})),
    );
    check(
        &requests[1],
        "GET /open-apis/spark/v1/apps/app_id-1/access-scope?user_id_type=open_id",
        "user",
        None,
    );
    check(
        &requests[2],
        "PATCH /open-apis/spark/v1/apps/app_id-1",
        "user",
        Some(json!({"name": "sample"})),
    );
    check(
        &requests[3],
        "PUT /open-apis/spark/v1/apps/app_id-1/access-scope?user_id_type=open_id",
        "user",
        Some(json!({"require_login": false})),
    );
    check(
        &requests[4],
        "GET /open-apis/spark/v1/apps/app_id-1/enums/enum_name-1?env=test",
        "user",
        None,
    );
    check(
        &requests[5],
        "GET /open-apis/spark/v1/apps/app_id-1/enums?page_size=20",
        "user",
        None,
    );
    check(
        &requests[6],
        "POST /open-apis/spark/v1/apps/app_id-1/storage/upload/complete",
        "user",
        Some(json!({"upload_id": "sample"})),
    );
    check(
        &requests[7],
        "POST /open-apis/spark/v1/apps/app_id-1/storage/upload/initialize",
        "user",
        Some(json!({"file_name": "sample"})),
    );
    check(
        &requests[8],
        "PATCH /open-apis/spark/v1/apps/app_id-1/tables/table_name-1/records_batch_update?env=test",
        "user",
        Some(json!({"records": "[]"})),
    );
    check(
        &requests[9],
        "DELETE /open-apis/spark/v1/apps/app_id-1/tables/table_name-1/records?filter=active",
        "user",
        None,
    );
    check(
        &requests[10],
        "GET /open-apis/spark/v1/apps/app_id-1/tables/table_name-1/records?page_size=20",
        "user",
        None,
    );
    check(
        &requests[11],
        "PATCH /open-apis/spark/v1/apps/app_id-1/tables/table_name-1/records?filter=active",
        "user",
        Some(json!({"record": "{}"})),
    );
    check(
        &requests[12],
        "POST /open-apis/spark/v1/apps/app_id-1/tables/table_name-1/records?columns=test",
        "user",
        Some(json!({"records": "[]"})),
    );
    check(
        &requests[13],
        "GET /open-apis/spark/v1/apps/app_id-1/views/view_name-1/records?page_size=20",
        "user",
        None,
    );
    check(
        &requests[14],
        "POST /open-apis/spark/v1/directory/user/id_convert",
        "user",
        Some(json!({"id_convert_type": 1})),
    );
}

#[tokio::test]
async fn task_v2_requests() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = client(addr);
    let mut body = service::task::v2::SetAncestorTaskTaskReqBody::default();
    body.ancestor_guid = Some("sample".into());
    client
        .task_v2()
        .task
        .set_ancestor_task("task_guid-1", &body, &user())
        .await
        .unwrap();
    client
        .task_v2()
        .task
        .subscribe(Some("open_id"), &user())
        .await
        .unwrap();
    server.abort();
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    check(
        &requests[0],
        "POST /open-apis/task/v2/tasks/task_guid-1/set_ancestor_task",
        "user",
        Some(json!({"ancestor_guid": "sample"})),
    );
    check(
        &requests[1],
        "POST /open-apis/task/v2/task_v2/task_subscription?user_id_type=open_id",
        "user",
        None,
    );
}

#[tokio::test]
async fn multipart_requests_preserve_parts_and_path_segments() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"agent_attachment_id":"attachment"})),
        success(json!({"icon_url":"icon"})),
        success(json!({"url":"release"})),
        success(json!({"file_key":"key"})),
        success(json!({})),
    ])
    .await;
    let client = client(addr);
    let option = user();
    let attachment = client
        .aily()
        .agent_attachment()
        .create(
            "a/%中",
            service::aily::CreateAgentAgentAttachmentReqBody::Image(
                "test.png".into(),
                b"image-data".to_vec(),
            ),
            &option,
        )
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(
        attachment.agent_attachment_id.as_deref(),
        Some("attachment")
    );
    let file = || service::spark::SparkUploadFile {
        filename: "data.bin".into(),
        bytes: b"part-data".to_vec(),
    };
    let spark = client.spark();
    let icon = spark
        .app
        .icon_typed(file(), &option)
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(icon.icon_url.as_deref(), Some("icon"));
    let release = spark
        .app
        .upload_html_code_and_release_typed("app", file(), &option)
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(release.url.as_deref(), Some("release"));
    let upload = service::spark::UploadAppStorageReqBody {
        file: file(),
        check_sum: Some("a".repeat(64)),
    };
    let stored = spark
        .app_storage
        .upload_typed("app", upload, &option)
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(stored.file_key.as_deref(), Some("key"));
    let chunk = service::spark::UploadPartAppStorageReqBody {
        upload_id: "upload".into(),
        chunk_index: 1,
        file: file(),
        chunk_check_sum: "b".repeat(32),
    };
    spark
        .app_storage
        .upload_part_typed("app", chunk, &option)
        .await
        .unwrap();
    let no_digest = service::spark::UploadAppStorageReqBody {
        file: file(),
        check_sum: None,
    };
    spark
        .app_storage
        .upload_typed("app", no_digest, &option)
        .await
        .unwrap();
    server.abort();
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 6);
    assert!(!requests[5].contains("check_sum"));
    for (request, path) in requests.iter().zip([
        "aily/v1/agents/a%2F%25%E4%B8%AD/attachments",
        "spark/v1/icon",
        "spark/v1/apps/app/upload_and_release_html_code",
        "spark/v1/apps/app/storage/upload",
        "spark/v1/apps/app/storage/upload/part",
        "spark/v1/apps/app/storage/upload",
    ]) {
        assert!(request.starts_with(&format!("POST /open-apis/{path} HTTP/1.1")));
        assert!(request.contains("multipart/form-data"));
        assert!(request.contains("name=\"file\""));
        assert!(request.contains("authorization: Bearer user"));
    }
    assert!(requests[0].contains("image-data"));
    assert!(requests[0].contains("name=\"type\"\r\n\r\nimage"));
    assert!(requests[3].contains("name=\"file_name\"\r\n\r\ndata.bin"));
    assert!(requests[3].contains(&format!("name=\"check_sum\"\r\n\r\n{}", "a".repeat(64))));
    assert!(requests[4].contains("name=\"chunk_index\"\r\n\r\n1"));
    assert!(requests[4].contains(&format!(
        "name=\"chunk_check_sum\"\r\n\r\n{}",
        "b".repeat(32)
    )));
    assert!(requests[4].contains("part-data"));
}

#[tokio::test]
async fn password_update_is_tenant_only_redacted_and_never_replayed() {
    let (addr, server, requests) =
        mock_server_with_requests(vec![http_response(504, ""), success(json!({}))]).await;
    let client = client(addr);
    let password = client.passport().password();
    let mut body = service::passport::UpdatePasswordReqBody::default();
    body.user_id = Some("example-id".into());
    body.password = Some("test-only-value".into());
    body.require_reset = Some(false);
    assert!(!format!("{body:?}").contains("test-only-value"));
    assert!(matches!(
        password.update(None, &body, &user()).await,
        Err(LarkError::IllegalParam(_))
    ));
    let error = password
        .update(Some("open_id"), &body, &tenant())
        .await
        .unwrap_err();
    assert!(matches!(
        error,
        LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status { status: 504, .. })
    ));
    assert!(!format!("{error:?}").contains("test-only-value"));
    server.abort();
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    check(
        &requests[0],
        "PUT /open-apis/passport/v1/password?user_id_type=open_id",
        "tenant",
        Some(json!({"user_id":"example-id","password":"test-only-value","require_reset":false})),
    );
}

#[tokio::test]
async fn invalid_requests_never_reach_the_server() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = client(addr);
    let option = user();
    for id in ["", "  ", ".", ".."] {
        assert!(matches!(
            client
                .aily()
                .agent_session()
                .get(id, "session", &option)
                .await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    assert!(matches!(
        client
            .approval()
            .instance
            .recall(&Default::default(), &tenant())
            .await,
        Err(LarkError::IllegalParam(_))
    ));
    assert!(matches!(
        client
            .mail()
            .user_mailbox_label
            .create("me", &Default::default(), &option)
            .await,
        Err(LarkError::IllegalParam(_))
    ));
    assert!(matches!(
        client
            .spark()
            .app_table
            .delete_table_records_typed("app", "table", &Default::default(), &option)
            .await,
        Err(LarkError::IllegalParam(_))
    ));
    let mut body = service::aily::CreateAgentAgentChatReqBody::default();
    body.stream = Some(true);
    assert!(matches!(
        client
            .aily()
            .agent_chat()
            .create("agent", &body, &option)
            .await,
        Err(LarkError::IllegalParam(_))
    ));
    let mut query = service::approval::ListTaskQuery::default();
    for size in [0, 101] {
        query.page_size = Some(size);
        assert!(matches!(
            client.approval().task.list(&query, &option).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    server.abort();
    assert!(requests.lock().unwrap().is_empty());
}

#[test]
fn optional_request_fields_preserve_explicit_values() {
    let batch = service::mail::BatchGetUserMailboxMessageReqBody::new(&["message"]);
    assert_eq!(json!(batch), json!({"message_ids":["message"]}));
    assert_eq!(
        json!(batch.include_applink(false)),
        json!({"message_ids":["message"],"include_applink":false})
    );
    let mut headers = service::mail::MailHeader::default();
    headers.message_id = Some("message".into());
    let send = service::mail::SendUserMailboxMessageReqBody {
        headers: Some(headers),
        ..Default::default()
    };
    assert_eq!(json!(send), json!({"headers":{"message_id":"message"}}));
    let delete = service::contact::DeleteUserReqBody {
        agent_employee_acceptor_user_id: Some("recipient".into()),
        ..Default::default()
    };
    assert_eq!(
        json!(delete),
        json!({"agent_employee_acceptor_user_id":"recipient"})
    );
}

// An omitted field must stay absent. Explicit false, zero and empty lists
// must survive deserialization, including fields nested in existing models.
macro_rules! retains {
 ($ty:ty, $($field:ident = $value:expr),+ $(,)?) => {{
    let empty: $ty = serde_json::from_value(json!({})).unwrap();
    let model: $ty = serde_json::from_value(json!({$((stringify!($field)): $value),+})).unwrap();
    $(
      assert!(empty.$field.is_none());
      assert_eq!(json!(model.$field),json!($value), "{}", stringify!($field));
    )+
 }};
}

#[test]
fn approval_v4_model_fields() {
    retains!(
        service::approval::v4::ApprovalNode,
        empty_assignee_list = json!([]),
        empty_auto_pass = false
    );
    retains!(
        service::approval::v4::ListInstanceCommentRespData,
        has_more = false,
        page_token = "value"
    );
}

#[test]
fn contact_v3_model_fields() {
    retains!(service::contact::v3::User, is_agent = false);
}

#[test]
fn corehr_v2_model_fields() {
    retains!(
        service::corehr::v2::Employee,
        whether_returnee = false,
        whether_to_pay_social_security_elsewhere = false
    );
    retains!(
        service::corehr::v2::PersonInfo,
        city_of_birth_text = "value"
    );
    retains!(
        service::corehr::v2::PreHireOnboardingInfo,
        flow_type = json!({"enum_name":"onboarding","display":[]})
    );
    retains!(
        service::corehr::v2::PreHireProbationInfo,
        probation_unit = json!({"enum_name":"month","display":[]})
    );
    retains!(service::corehr::v2::SignatureFile, using_fields = json!([]));
    retains!(
        service::corehr::v2::TransferInfo,
        job_requirement_id = "value"
    );
}

#[test]
fn drive_v1_model_fields() {
    retains!(
        service::drive::v1::AuthPermissionMemberRespData,
        owner_id = "value"
    );
}

#[test]
fn mail_v1_model_fields() {
    retains!(service::mail::v1::MailSearchMeta, app_link = "value");
    retains!(service::mail::v1::Message, applink = "value");
}

#[test]
fn compensation_v1_model_fields() {
    retains!(
        service::compensation::v1::ArchiveDetail,
        currency_code = "value",
        currency_name = json!({})
    );
    retains!(
        service::compensation::v1::RecurringPayment,
        actual_suspension_date = "value",
        modify_time = "value"
    );
}

#[test]
fn corehr_v1_model_fields() {
    retains!(
        service::corehr::v1::JobData,
        social_security_city_china_only = "value"
    );
    retains!(
        service::corehr::v1::MatchCompensationStandardRespData,
        standard_name = json!({})
    );
    retains!(
        service::corehr::v1::TransferInfo,
        job_requirement_id = "value"
    );
}

#[test]
fn directory_v1_model_fields() {
    retains!(service::directory::v1::EmployeeBaseEntity, is_agent = false);
    retains!(
        service::directory::v1::OpenapiOptions,
        user_auth_type = "value",
        with_agent = false,
        with_agent_department = false
    );
}

#[test]
fn hire_v1_model_fields() {
    retains!(
        service::hire::v1::ApplicationOfferBasicInfo,
        company_main_body = json!({}),
        company_main_body_id = "value",
        contract_term_type = json!({}),
        contract_term_type_id = "value",
        contract_type = json!({}),
        contract_type_id = "value",
        cost_centers = json!([]),
        creator = json!({}),
        department = json!({}),
        employee_subtype = json!({}),
        employee_subtype_id = "value",
        employment_job = json!({}),
        job_grade = json!({}),
        leader = json!({}),
        nationality = json!({}),
        nationality_code = "value",
        owner = json!({}),
        pathway = json!({}),
        position = json!({}),
        provident_fund_city = json!({}),
        provident_fund_city_id = "value",
        social_security_city = json!({}),
        social_security_city_id = "value"
    );
    retains!(
        service::hire::v1::BackgroundCheckOrder,
        attachment_resume_id = "value",
        creator = json!({}),
        expected_entry_time = 4102444800_i64,
        location = json!({}),
        office_location = json!({}),
        office_location_code = "value"
    );
    retains!(
        service::hire::v1::BackgroundCheckOrderFeedbackInfo,
        information_disclosures = ["id"]
    );
    retains!(service::hire::v1::InterviewFeedbackForm, biz_id = "value");
    retains!(service::hire::v1::Job, brand = json!({}));
    retains!(service::hire::v1::JobDetailBasicInfo, brand = json!({}));
    retains!(
        service::hire::v1::JobRequirement,
        employee_subtype_id = "value"
    );
    retains!(
        service::hire::v1::JobRequirementDto,
        creator = json!({}),
        employee_subtype = json!({}),
        employee_subtype_id = "value",
        employment_job = json!({}),
        jobs = json!([]),
        position = json!({})
    );
    retains!(
        service::hire::v1::JobRequirementSimple,
        department = json!({}),
        employee_type = json!({}),
        employment_job = json!({}),
        position = json!({})
    );
    retains!(service::hire::v1::Offer, offer_usage_status = 0);
    retains!(
        service::hire::v1::OfferBasicInfo,
        company_main_body_id = "value",
        contract_term_type_id = "value",
        contract_type_id = "value",
        cost_centers = json!([]),
        employee_subtype_id = "value",
        nationality_code = "value",
        provident_fund_city_id = "value",
        social_security_city_id = "value"
    );
    retains!(
        service::hire::v1::OfferBasicInfoV2,
        company_main_body_id = "value",
        contract_term_type = json!({}),
        contract_term_type_id = "value",
        contract_type = json!({}),
        contract_type_id = "value",
        cost_centers = json!([]),
        employee_subtype = json!({}),
        employee_subtype_id = "value",
        employment_job = json!({}),
        job_grade = json!({}),
        nationality = json!({}),
        nationality_code = "value",
        pathway = json!({}),
        position = json!({}),
        provident_fund_city = json!({}),
        provident_fund_city_id = "value",
        social_security_city = json!({}),
        social_security_city_id = "value"
    );
    retains!(service::hire::v1::Test, reviewer_assignment_id = "value");
    retains!(
        service::hire::v1::TripartiteAgreementInfo,
        detail_url = "value"
    );
}

#[test]
fn hire_v2_model_fields() {
    retains!(
        service::hire::v2::CompositeTalent,
        top_degree_name = json!({})
    );
    retains!(
        service::hire::v2::CompositeTalentBasicInfo,
        creator = json!({}),
        creator_id = "value",
        current_location = json!({}),
        gender_name = json!({}),
        hometown_location = json!({}),
        hukou_location = json!({}),
        identification_type_name = json!({}),
        marital_status_name = json!({}),
        nationality = json!({}),
        preferred_locations = json!([])
    );
    retains!(
        service::hire::v2::CompositeTalentEducationInfo,
        academic_ranking_name = json!({}),
        degree_name = json!({}),
        education_type_name = json!({})
    );
    retains!(service::hire::v2::TalentNote, creator = json!({}));
}

#[test]
fn im_v1_model_fields() {
    retains!(service::im::v1::GetChatRespData, agent_count = "value");
    retains!(service::im::v1::ListMember, is_agent = false);
    retains!(
        service::im::v1::Message,
        chat_default_name = "value",
        chat_type = "value",
        sync_to_chat_info = json!({"related_message_id":"linked","thread_id":"thread","type":1})
    );
    retains!(
        service::im::v1::RestrictedModeSetting,
        white_list_setting = json!({})
    );
    retains!(service::im::v1::Sender, is_agent = false);
}

#[test]
fn search_v2_model_fields() {
    retains!(service::search::v2::DocFilter, secure_label_ids = ["id"]);
    retains!(service::search::v2::WikiFilter, secure_label_ids = ["id"]);
}

#[test]
fn vc_v1_model_fields() {
    retains!(
        service::vc::v1::Meeting,
        chat_id = "value",
        is_external_to_operator = false
    );
}

#[tokio::test]
async fn approval_recall_never_replays_through_any_request_api() {
    let timeout = http_response(504, "");
    let redirect = common::http_response_with_headers(307, "Location: /repeat\r\n", "");
    let (addr, server, requests) = mock_server_with_requests(vec![
        timeout.clone(),
        timeout.clone(),
        timeout,
        redirect.clone(),
        redirect.clone(),
        redirect,
    ])
    .await;
    let client = client(addr);
    let option = user();
    let mut body = service::approval::RecallInstanceReqBody::default();
    body.instance_code = Some("example".into());
    let mut raw = ApiReq::new(
        http::Method::POST,
        "/open-apis/approval/v4/instances/recall",
    );
    raw.body = Some(ReqBody::json(&body).unwrap());
    for status in [504, 307] {
        let empty: [(&str, &str); 0] = [];
        for err in [
            client
                .approval()
                .instance
                .recall(&body, &option)
                .await
                .unwrap_err(),
            client
                .raw_request_with_token(raw.clone(), AccessTokenType::User, &option)
                .await
                .unwrap_err(),
            client
                .go_compatibility()
                .request(
                    GoCompatibilityEndpoint::PostApprovalV4InstancesRecall,
                    empty,
                    empty,
                    raw.body.clone(),
                    &option,
                )
                .await
                .unwrap_err(),
        ] {
            if status == 504 {
                assert!(matches!(
                    err,
                    LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status {
                        status: 504,
                        ..
                    })
                ));
            } else {
                assert!(matches!(
                    err,
                    LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status {
                        status: 307,
                        ..
                    })
                ));
            }
        }
    }
    server.abort();
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 6);
    for request in requests.iter() {
        check(
            request,
            "POST /open-apis/approval/v4/instances/recall",
            "user",
            Some(json!({"instance_code":"example"})),
        );
    }
}

#[tokio::test]
async fn rejected_managed_password_update_retains_diagnostic_id_without_resubmission() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(
            200,
            r#"{"code":0,"tenant_access_token":"example","expire":7200}"#,
        ),
        common::http_response_with_headers(
            200,
            "Content-Type: application/json\r\nX-Request-Id: safe-id\r\n",
            r#"{"code":99991663,"msg":"private-echo","error":{"description":"private-details"}}"#,
        ),
        success(json!({})),
    ])
    .await;
    let client = client(addr);
    let mut body = service::passport::UpdatePasswordReqBody::default();
    body.user_id = Some("private-id".into());
    body.password = Some("private-example".into());
    let err = client
        .passport()
        .password()
        .update(None, &body, &Default::default())
        .await
        .unwrap_err();
    assert!(!format!("{err:?} {err}").contains("private-"));
    assert!(
        matches!(err, LarkError::Api(e) if e.code == 99991663 && e.error.as_ref().and_then(|v| v.log_id.as_deref()) == Some("safe-id"))
    );
    server.abort();
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    assert!(requests[0].contains("tenant_access_token"));
    assert!(requests[1].starts_with("PUT /open-apis/passport/v1/password "));
}

#[tokio::test]
async fn service_limits_reject_invalid_writes_before_io() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = client(addr);
    let option = user();
    let approval = client.approval();
    assert!(matches!(
        approval.instance.recall(&Default::default(), &option).await,
        Err(LarkError::IllegalParam(_))
    ));
    let mut reminder = service::approval::RemindInstanceReqBody::default();
    reminder.instance_code = Some("instance".into());
    reminder.comment = Some("字".repeat(501));
    assert!(matches!(
        approval.instance.remind(&reminder, &option).await,
        Err(LarkError::IllegalParam(_))
    ));
    let mut password = service::passport::UpdatePasswordReqBody::default();
    password.user_id = Some("person".into());
    for bad in ["a123456", "onlyletters", "12345678", "a       "] {
        password.password = Some(bad.into());
        assert!(matches!(
            client
                .passport()
                .password()
                .update(None, &password, &tenant())
                .await,
            Err(LarkError::IllegalParam(_))
        ));
    }

    let mut chat = service::aily::CreateAgentAgentChatReqBody::default();
    let mut message = service::aily::AgentUserMessage::default();
    message.content = Some(vec![Default::default(); 101]);
    chat.user_message = Some(message);
    assert!(matches!(
        client
            .aily()
            .agent_chat()
            .create("agent", &chat, &option)
            .await,
        Err(LarkError::IllegalParam(_))
    ));
    let mut migration = service::security_and_compliance::v1::CreateUserMigrationReqBody::default();
    migration.user_ids = Some(vec!["user".into()]);
    for bad in ["x", "abcdefghijk"] {
        migration.dest_geo = Some(bad.into());
        assert!(matches!(
            client
                .security_and_compliance()
                .user_migration()
                .create(None, &migration, &option)
                .await,
            Err(LarkError::IllegalParam(_))
        ));
    }

    let templates = client.mail().user_mailbox_template();
    for (name, subject, content) in [
        ("字".repeat(101), String::new(), String::new()),
        ("example".into(), "字".repeat(1001), String::new()),
        (
            "example".into(),
            String::new(),
            "字".repeat(1024 * 1024 + 1),
        ),
    ] {
        let mut template = service::mail::Template::default();
        template.name = Some(name);
        template.subject = Some(subject);
        template.template_content = Some(content);
        let mut create = service::mail::CreateUserMailboxTemplateReqBody::default();
        create.template = Some(template);
        assert!(matches!(
            templates.create("me", &create, &option).await,
            Err(LarkError::IllegalParam(_))
        ));
        let mut update = service::mail::UpdateUserMailboxTemplateReqBody::default();
        update.template = create.template;
        assert!(matches!(
            templates.update("me", "template", &update, &option).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    assert!(requests.lock().unwrap().is_empty());
    reminder.comment = Some("字".repeat(500));
    approval.instance.remind(&reminder, &option).await.unwrap();
    server.abort();
    assert_eq!(requests.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn spark_validates_encoded_arrays_ids_and_multipart_digests() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = client(addr);
    let spark = client.spark();
    let option = user();
    for invalid in [
        "[".to_owned(),
        "{}".to_owned(),
        "[1]".to_owned(),
        json!(vec![json!({}); 501]).to_string(),
    ] {
        let mut insert = service::spark::PostTableRecordsAppTableReqBody::default();
        insert.records = Some(invalid);
        assert!(matches!(
            spark
                .app_table
                .post_table_records_typed("app", "table", &Default::default(), &insert, &option)
                .await,
            Err(LarkError::IllegalParam(_))
        ));
        let mut update = service::spark::BatchUpdateTableRecordsAppTableReqBody::default();
        update.records = insert.records;
        assert!(matches!(
            spark
                .app_table
                .batch_update_table_records_typed(
                    "app",
                    "table",
                    &Default::default(),
                    &update,
                    &option
                )
                .await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    let mut convert = service::spark::IdConvertDirectoryUserReqBody::default();
    convert.ids = Some(vec!["id".into(); 101]);
    assert!(matches!(
        spark
            .directory_user
            .id_convert_typed(&convert, &option)
            .await,
        Err(LarkError::IllegalParam(_))
    ));
    let file = || service::spark::SparkUploadFile {
        filename: "test".into(),
        bytes: vec![1],
    };
    let upload = service::spark::UploadAppStorageReqBody {
        file: file(),
        check_sum: Some("z".repeat(64)),
    };
    assert!(matches!(
        spark.app_storage.upload_typed("app", upload, &option).await,
        Err(LarkError::IllegalParam(_))
    ));
    let part = service::spark::UploadPartAppStorageReqBody {
        file: file(),
        upload_id: "upload".into(),
        chunk_index: 1,
        chunk_check_sum: "a".repeat(31),
    };
    assert!(matches!(
        spark
            .app_storage
            .upload_part_typed("app", part, &option)
            .await,
        Err(LarkError::IllegalParam(_))
    ));
    assert!(requests.lock().unwrap().is_empty());
    let mut insert = service::spark::PostTableRecordsAppTableReqBody::default();
    insert.records = Some(json!(vec![json!({"value":false}); 500]).to_string());
    spark
        .app_table
        .post_table_records_typed("app", "table", &Default::default(), &insert, &option)
        .await
        .unwrap();
    server.abort();
    assert_eq!(requests.lock().unwrap().len(), 1);
}
