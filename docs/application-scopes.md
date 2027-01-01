# Checking application grants

Use a tenant access token to read the app's permissions once. Choose the
identity for each check explicitly. The lookup token does not identify
the subject of an individual grant.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::application::v6::{ScopeIdentity, ScopeMatch};

async fn inspect(client: &LarkClient, option: &RequestOption) -> Result<(), LarkError> {
    let response = client.application_v6().scope.list(option).await?;
    let grants = response.grants()?;
    let report = grants.check_many([
        (ScopeIdentity::Tenant, "im:message:send_as_bot"),
        (ScopeIdentity::User, "im:message:send_as_user"),
    ]);
    if report.any() == ScopeMatch::Unknown {
        println!("Check the app's permission configuration");
    }
    for check in report.checks() {
        println!("{check:?}");
    }
    Ok(())
}
```

The [scope list endpoint](https://open.feishu.cn/document/application-v6/scope/list)
defines `grant_status` 1 as granted and 2 as not granted. The
[Go SDK schema](https://github.com/larksuite/oapi-sdk-go/blob/v3.12.0/service/application/v6/model.go#L7418)
identifies `user` and `tenant` records. Some responses omit `scope_type`.
A same-name record without a known identity cannot establish a grant for
either identity. Unknown numbers and strings remain in the original records.
Keep those records private when presenting a report.

An omitted `data` or `scopes` returns a missing field error. When upgrading,
`ListScopeRespData::scopes` now holds an optional vector. An explicit empty
list yields `NotListed`. A denial or absent entry makes `all()` unsatisfied.
A known grant satisfies `any()`. Incomplete or conflicting evidence remains
unknown when no definitive answer follows. An empty set of checks is
inconclusive.

Use exact scope names. Empty names or surrounding whitespace yield an
inconclusive `InvalidName` check. For one name and identity, conflicting
definitive statuses take precedence over missing or unknown statuses.
If no known identity matches, an unidentified record with the requested
name yields `UnknownIdentity`. An unnamed entry can also prevent a
`NotListed` conclusion when it could belong to that identity.

Only `list` makes a request. Checking a grant never invokes `apply`, sends a
message or probes a resource. Choose the set of permissions for your own
workflow. A grant alone cannot establish a user's consent, bot membership,
resource visibility or authorization to perform a specific operation.
