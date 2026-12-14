# Task agents

Use `client.task_v2().agent()` with a tenant access token provided by the
caller or obtained by the SDK. These operations act on the app's task agent.
They do not accept user access tokens or change the credentials supported by
the Task comment APIs.

| Method | Request | Response |
| --- | --- | --- |
| `register(&option)` | No request body | Agent app ID and name when available |
| `update_profile(content, &option)` | Sends `profile_content` exactly as supplied, including an empty string | Acknowledgement |
| `append_task_steps(&body, &option)` | Appends a batch of execution records for one task | Acknowledgement |

All three calls accept the `task:task:write` or `task:task:writeonly` scope.
Registration and profile updates also accept `task:tasklist:write` or
`task:tasklist:writeonly`.

## Appending execution records

Build an ordered list of [TaskStep](../src/service/task/v2/agent.rs) values.
Each entry requires nonblank content. Quotes and timestamps are optional.
Timestamps are sent as JSON integers in the range 1 through 9,776,254,798,779,000.
Pass the task GUID and a nonempty slice of entries to
`AppendTaskStepsReqBody::new`. Set `idempotent_key` once per logical batch.

Each method sends a single write without automatic retries or redirects.
Check the result before resubmitting an uncertain write. If you retry an
append, reuse the same key and batch. Treat agent profiles, task content and
raw responses as private when adding application logs.
