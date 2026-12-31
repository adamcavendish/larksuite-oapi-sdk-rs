# Typed service operations

Use the methods below with a user or tenant token as indicated. Each path
is relative to `client`. A resource with parentheses is an accessor.
The [Go SDK](https://github.com/larksuite/oapi-sdk-go/tree/c0b5b498/service)
defines the request and response fields for these operations.
The raw API and compatibility bridge remain available.

## Calling a resource

Use a tenant token for connection status. A zero count is a valid observation.
With a user token, list only the approval tasks visible to that user.

```rust,no_run
use larksuite_oapi_sdk_rs::service::approval::v4::ListTaskQuery;
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};

# async fn example(client: &LarkClient, tenant: &RequestOption, user: &RequestOption) -> Result<(), LarkError> {
let status = client.event().connection().get(tenant).await?;
let _online = status.data.and_then(|data| data.online_instance_cnt);

let mut query = ListTaskQuery::default();
query.page_size = Some(10);
let page = client.approval().task.list(&query, user).await?;
if let Some(data) = page.data
    && data.has_more == Some(true)
    && let Some(token) = data.page_token.filter(|token| !token.is_empty())
{
    query.page_token = Some(token);
    let _next_page = client.approval().task.list(&query, user).await?;
}
# Ok(())
# }
```

For approval comments, read `comments`, `has_more` and `page_token` from
`instance_comment.list_by_query`. Pass the unmodified cursor to
`PageQuery::page_token` only when more results are available. The last
page can contain an empty cursor. Search filters for documents and wikis
both accept `secure_label_ids`. For IM messages, `sync_to_chat_info` links
a thread reply with its chat copy using the same type as receive events.

For these routes, typed, raw and compatibility requests share the same
retry and diagnostic policies. Non-GET requests make one attempt and do
not follow redirects. After a timeout, verify the result before repeating
an operation. GETs allow retries of the same request. Use the service version module in the
table heading to import query and body types, for example
`service::corehr::v2::StartProcessParam`.

## aily/v1

Chat creation returns JSON. Send a user message and omit `stream` or set
it to false. For attachments choose a file, image, Feishu document URL
or Base URL. Binary uploads consume the supplied buffer.

| Rust method | HTTP operation | Token |
| --- | --- | --- |
| `aily().agent_artifact().get` | `GET /open-apis/aily/v1/agents/:agent_id/artifacts/:agent_artifact_id` | User or Tenant |
| `aily().agent_attachment().create` | `POST /open-apis/aily/v1/agents/:agent_id/attachments` | User or Tenant |
| `aily().agent_chat().create` | `POST /open-apis/aily/v1/agents/:agent_id/chats` | User or Tenant |
| `aily().agent_chat().get` | `GET /open-apis/aily/v1/agents/:agent_id/chats/:agent_chat_id` | User or Tenant |
| `aily().agent_session().create` | `POST /open-apis/aily/v1/agents/:agent_id/sessions` | User or Tenant |
| `aily().agent_session().delete` | `DELETE /open-apis/aily/v1/agents/:agent_id/sessions/:agent_chat_session_id` | User or Tenant |
| `aily().agent_session().get` | `GET /open-apis/aily/v1/agents/:agent_id/sessions/:agent_chat_session_id` | User or Tenant |
| `aily().agent_session().list` | `GET /open-apis/aily/v1/agents/:agent_id/sessions` | User or Tenant |
| `aily().agent_visibility().check` | `POST /open-apis/aily/v1/agents/:agent_id/agent_visibility/check` | User |
| `aily().tenant_app_stat().list` | `GET /open-apis/aily/v1/app_stats` | Tenant |

## apaas/v1

| Rust method | HTTP operation | Token |
| --- | --- | --- |
| `apaas().tenant_app_metrics().query` | `POST /open-apis/apaas/v1/tenant_app_metrics/query` | User |

## approval/v4

| Rust method | HTTP operation | Token |
| --- | --- | --- |
| `approval().district().list` | `GET /open-apis/approval/v4/districts` | User or Tenant |
| `approval().district().search` | `POST /open-apis/approval/v4/districts/search` | User or Tenant |
| `approval().instance.add_cc` | `POST /open-apis/approval/v4/instances/add_cc` | User |
| `approval().instance.detail` | `GET /open-apis/approval/v4/instances/detail` | User |
| `approval().instance.initiated` | `GET /open-apis/approval/v4/instances/initiated` | User |
| `approval().instance.recall` | `POST /open-apis/approval/v4/instances/recall` | User |
| `approval().instance.remind` | `POST /open-apis/approval/v4/instances/remind` | User |
| `approval().instance.subscribe` | `POST /open-apis/approval/v4/instances/subscription` | User |
| `approval().instance.unsubscribe` | `DELETE /open-apis/approval/v4/instances/subscription` | User |
| `approval().task.add_sign` | `POST /open-apis/approval/v4/tasks/add_sign` | User |
| `approval().task.forward` | `POST /open-apis/approval/v4/tasks/forward` | User |
| `approval().task.list` | `GET /open-apis/approval/v4/tasks` | User |
| `approval().task.pass` | `POST /open-apis/approval/v4/tasks/pass` | User |
| `approval().task.refuse` | `POST /open-apis/approval/v4/tasks/refuse` | User |
| `approval().task.rollback` | `POST /open-apis/approval/v4/tasks/rollback` | User |
| `approval().task.subscribe` | `POST /open-apis/approval/v4/tasks/subscription` | User |
| `approval().task.unsubscribe` | `DELETE /open-apis/approval/v4/tasks/subscription` | User |

## bitable/v1

| Rust method | HTTP operation | Token |
| --- | --- | --- |
| `bitable().block_workflow().list` | `GET /open-apis/bitable/v1/apps/:app_token/block_workflows` | Tenant or User |
| `bitable().field_group().create` | `POST /open-apis/bitable/v1/apps/:app_token/tables/:table_id/field_groups` | User or Tenant |
| `bitable().form.upgrade` | `POST /open-apis/bitable/v1/apps/:app_token/tables/:table_id/forms/:form_id/upgrade` | User or Tenant |

## board/v1

Batch deletion sends DELETE with the node IDs in a JSON body. Read
`previous_revision` and `client_token` from the result.

| Rust method | HTTP operation | Token |
| --- | --- | --- |
| `board().whiteboard_node.batch_delete_by_query` | `DELETE /open-apis/board/v1/whiteboards/:whiteboard_id/nodes/batch_delete` | User or Tenant |

## contact/v3

| Rust method | HTTP operation | Token |
| --- | --- | --- |
| `contact().user.basic_batch` | `POST /open-apis/contact/v3/users/basic_batch` | User or Tenant |

## corehr/v2

| Rust method | HTTP operation | Token |
| --- | --- | --- |
| `corehr_v2().company.query_multi_timeline` | `POST /open-apis/corehr/v2/companies/query_multi_timeline` | Tenant |
| `corehr_v2().cost_center.query_multi_timeline` | `POST /open-apis/corehr/v2/cost_centers/query_multi_timeline` | Tenant |
| `corehr_v2().cost_center.tree` | `POST /open-apis/corehr/v2/cost_centers/tree` | Tenant or User |
| `corehr_v2().employee_custom_org().create` | `POST /open-apis/corehr/v2/custom_org/create_emp_custom_org` | Tenant |
| `corehr_v2().employee_custom_org().delete` | `POST /open-apis/corehr/v2/custom_org/del` | Tenant |
| `corehr_v2().employee_custom_org().edit` | `POST /open-apis/corehr/v2/custom_org/edit_emp_custom_org` | Tenant |
| `corehr_v2().employee_custom_org().list_records` | `GET /open-apis/corehr/v2/custom_org/employment_custom_org_record` | Tenant |
| `corehr_v2().employee_custom_org().get` | `GET /open-apis/corehr/v2/custom_org/querybyid` | Tenant |
| `corehr_v2().location.query_multi_timeline` | `POST /open-apis/corehr/v2/locations/query_multi_timeline` | Tenant |
| `corehr_v2().probation.edit` | `POST /open-apis/corehr/v2/probation/edit` | Tenant |
| `corehr_v2().flow_data_template().create` | `POST /open-apis/corehr/v2/query_flow_data_template` | Tenant |
| `corehr_v2().process_start().create` | `POST /open-apis/corehr/v2/process_start` | Tenant |

## drive/v1

| Rust method | HTTP operation | Token |
| --- | --- | --- |
| `drive().file_comment_reply.create` | `POST /open-apis/drive/v1/files/:file_token/comments/:comment_id/replies` | User or Tenant |
| `drive().user().unsubscribe` | `DELETE /open-apis/drive/v1/user/remove_subscription` | User or Tenant |
| `drive().user().subscribe` | `POST /open-apis/drive/v1/user/subscription` | User or Tenant |
| `drive().user().subscription_status` | `GET /open-apis/drive/v1/user/subscription_status` | User or Tenant |

## drive/v2

| Rust method | HTTP operation | Token |
| --- | --- | --- |
| `drive_v2().comment_reaction().update_reaction` | `POST /open-apis/drive/v2/files/:file_token/comments/reaction` | User or Tenant |

## event/v1

| Rust method | HTTP operation | Token |
| --- | --- | --- |
| `event().connection().get` | `GET /open-apis/event/v1/connection` | Tenant |

## mail/v1

Use `me` only with a user token. For a tenant token, supply the mailbox
address. A template name can contain up to 100 characters and the subject
up to 1,000. The UTF-8 body must fit in 3 MiB.

| Rust method | HTTP operation | Token |
| --- | --- | --- |
| `mail().multi_entity().search` | `POST /open-apis/mail/v1/multi_entity/search` | User |
| `mail().user_mailbox.accessible_mailboxes` | `GET /open-apis/mail/v1/user_mailboxes/:user_mailbox_id/accessible_mailboxes` | User or Tenant |
| `mail().user_mailbox.profile` | `GET /open-apis/mail/v1/user_mailboxes/:user_mailbox_id/profile` | User |
| `mail().user_mailbox_label.create` | `POST /open-apis/mail/v1/user_mailboxes/:user_mailbox_id/labels` | Tenant or User |
| `mail().user_mailbox_label.delete` | `DELETE /open-apis/mail/v1/user_mailboxes/:user_mailbox_id/labels/:label_id` | Tenant or User |
| `mail().user_mailbox_label.patch` | `PATCH /open-apis/mail/v1/user_mailboxes/:user_mailbox_id/labels/:label_id` | Tenant or User |
| `mail().user_mailbox_message.list_thread_message` | `GET /open-apis/mail/v1/user_mailboxes/:user_mailbox_id/threads/:thread_id/messages` | User or Tenant |
| `mail().user_mailbox_setting.get_signatures` | `GET /open-apis/mail/v1/user_mailboxes/:user_mailbox_id/settings/signatures` | User |
| `mail().user_mailbox_setting.send_as` | `GET /open-apis/mail/v1/user_mailboxes/:user_mailbox_id/settings/send_as` | User or Tenant |
| `mail().user_mailbox_template().create` | `POST /open-apis/mail/v1/user_mailboxes/:user_mailbox_id/templates` | User or Tenant |
| `mail().user_mailbox_template().delete` | `DELETE /open-apis/mail/v1/user_mailboxes/:user_mailbox_id/templates/:template_id` | User or Tenant |
| `mail().user_mailbox_template().get` | `GET /open-apis/mail/v1/user_mailboxes/:user_mailbox_id/templates/:template_id` | User or Tenant |
| `mail().user_mailbox_template().list` | `GET /open-apis/mail/v1/user_mailboxes/:user_mailbox_id/templates` | User or Tenant |
| `mail().user_mailbox_template().update` | `PUT /open-apis/mail/v1/user_mailboxes/:user_mailbox_id/templates/:template_id` | User or Tenant |

## passport/v1

Passwords must have at least eight characters and combine at least two
of letters, numbers and symbols.

| Rust method | HTTP operation | Token |
| --- | --- | --- |
| `passport().password().update` | `PUT /open-apis/passport/v1/password` | Tenant |

## performance/v1

| Rust method | HTTP operation | Token |
| --- | --- | --- |
| `performance().review_data().query` | `POST /open-apis/performance/v1/review_datas/query` | User or Tenant |
| `performance().semester().list` | `GET /open-apis/performance/v1/semesters` | Tenant |
| `performance().stage_task().find_by_page` | `POST /open-apis/performance/v1/stage_tasks/find_by_page` | Tenant |
| `performance().stage_task().find_by_user_list` | `POST /open-apis/performance/v1/stage_tasks/find_by_user_list` | User or Tenant |

## security_and_compliance/v1

| Rust method | HTTP operation | Token |
| --- | --- | --- |
| `security_and_compliance().multi_geo_entity().get` | `GET /open-apis/security_and_compliance/v1/multi_geo_entity/tenant` | User or Tenant |
| `security_and_compliance().user_migration().cancel` | `POST /open-apis/security_and_compliance/v1/user_migrations/cancel` | User or Tenant |
| `security_and_compliance().user_migration().create` | `POST /open-apis/security_and_compliance/v1/user_migrations` | User or Tenant |
| `security_and_compliance().user_migration().get` | `GET /open-apis/security_and_compliance/v1/user_migrations/:user_id` | User or Tenant |
| `security_and_compliance().user_migration().search` | `POST /open-apis/security_and_compliance/v1/user_migrations/search` | User or Tenant |

## spark/v1

Supply a user token and a nonblank file key or URL when downloading.
If both are present, the service prefers the key. Non-200 responses
and JSON platform errors are rejected before returning file bytes.
For whole-file uploads the size limit is 20 MiB. For batch inserts
and updates the limit is 500 records. ID conversion accepts up to 100 IDs.

The `_typed` methods preserve the existing JSON entry points. Spark
encodes record lists as JSON strings. Filter the records explicitly
before deletion. Storage uploads accept an optional hexadecimal
SHA-256 digest for the whole file. For multipart storage uploads supply
the MD5 value for each chunk. Chunk indices start at one.

The Go SDK marks the storage GET with an upload option. The Rust
`download_by_query` method sends a bodyless GET and returns bytes. The
metadata comparison therefore still counts this route through the bridge.

| Rust method | HTTP operation | Token |
| --- | --- | --- |
| `spark().app.create_typed` | `POST /open-apis/spark/v1/apps` | User |
| `spark().app.get_app_visibility_typed` | `GET /open-apis/spark/v1/apps/:app_id/access-scope` | User |
| `spark().app.icon_typed` | `POST /open-apis/spark/v1/icon` | User |
| `spark().app.patch_typed` | `PATCH /open-apis/spark/v1/apps/:app_id` | User |
| `spark().app.update_app_visibility_typed` | `PUT /open-apis/spark/v1/apps/:app_id/access-scope` | User |
| `spark().app.upload_html_code_and_release_typed` | `POST /open-apis/spark/v1/apps/:app_id/upload_and_release_html_code` | User |
| `spark().app_enum.get_enum_detail_typed` | `GET /open-apis/spark/v1/apps/:app_id/enums/:enum_name` | User |
| `spark().app_enum.get_enum_list_typed` | `GET /open-apis/spark/v1/apps/:app_id/enums` | User |
| `spark().app_storage.download_by_query` | `GET /open-apis/spark/v1/apps/:app_id/storage` | User |
| `spark().app_storage.upload_typed` | `POST /open-apis/spark/v1/apps/:app_id/storage/upload` | User |
| `spark().app_storage.upload_complete_typed` | `POST /open-apis/spark/v1/apps/:app_id/storage/upload/complete` | User |
| `spark().app_storage.upload_initialize_typed` | `POST /open-apis/spark/v1/apps/:app_id/storage/upload/initialize` | User |
| `spark().app_storage.upload_part_typed` | `POST /open-apis/spark/v1/apps/:app_id/storage/upload/part` | User |
| `spark().app_table.batch_update_table_records_typed` | `PATCH /open-apis/spark/v1/apps/:app_id/tables/:table_name/records_batch_update` | User |
| `spark().app_table.delete_table_records_typed` | `DELETE /open-apis/spark/v1/apps/:app_id/tables/:table_name/records` | User |
| `spark().app_table.get_table_record_list_typed` | `GET /open-apis/spark/v1/apps/:app_id/tables/:table_name/records` | User |
| `spark().app_table.patch_table_records_typed` | `PATCH /open-apis/spark/v1/apps/:app_id/tables/:table_name/records` | User |
| `spark().app_table.post_table_records_typed` | `POST /open-apis/spark/v1/apps/:app_id/tables/:table_name/records` | User |
| `spark().app_view.get_view_record_list_typed` | `GET /open-apis/spark/v1/apps/:app_id/views/:view_name/records` | User |
| `spark().directory_user.id_convert_typed` | `POST /open-apis/spark/v1/directory/user/id_convert` | User or Tenant |

## task/v2

| Rust method | HTTP operation | Token |
| --- | --- | --- |
| `task_v2().task.set_ancestor_task` | `POST /open-apis/task/v2/tasks/:task_guid/set_ancestor_task` | User or Tenant |
| `task_v2().task.subscribe` | `POST /open-apis/task/v2/task_v2/task_subscription` | User or Tenant |
