# VC, ACS and CoreHR file downloads

Use these methods for a complete file response. Each returns a buffered
`DownloadResp` with the original bytes in `data`, an optional `file_name`
and HTTP metadata in `api_resp`. No `file_download` flag is needed.

| Resource | Method | Credential |
| --- | --- | --- |
| VC export | `client.vc().export.download_file` | User or tenant |
| ACS access photo | `client.acs().access_record_access_photo.download` | Tenant |
| ACS face image | `client.acs().user_face.download_by_query` | Tenant |
| CoreHR file | `client.corehr().file.download` | Tenant |
| CoreHR electronic signature file | `client.corehr_v2().signature_file.download_file` | Tenant |

## Download a completed VC export

Pass the original `file_token` from the export task. The SDK encodes it in
the query string, including any `+`, `/` or `=` characters. It does not poll
the task or follow a URL from the task result.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, RequestOption};

# async fn save(client: &LarkClient, file_token: &str, option: &RequestOption) -> Result<(), Box<dyn std::error::Error>> {
let export = client.vc().export.download_file(file_token, option).await?;
export.api_resp.check_status()?;
std::fs::write("meeting-report.bin", &export.data)?;
# Ok(())
# }
```

## Download an image or document

Pass the original ID without URL encoding. For a face image, omit
`is_cropped` to use the platform default or set it explicitly. The signature
file method sends a POST with the ID in the path and no request body.

```rust,no_run
use larksuite_oapi_sdk_rs::service::acs::GetUserFaceQuery;
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};

# async fn download(client: &LarkClient, tenant_token: &str) -> Result<(), LarkError> {
let option = RequestOption {
    tenant_access_token: Some(tenant_token.into()),
    ..Default::default()
};
let acs = client.acs();
let photo = acs.access_record_access_photo.download("record-id", &option).await?;
let query = GetUserFaceQuery::new("ou_example")
    .user_id_type("open_id")
    .is_cropped(false);
let face = acs.user_face.download_by_query(&query, &option).await?;
let document = client.corehr().file.download("file-id", &option).await?;
let signed = client.corehr_v2().signature_file.download_file("signature-id", &option).await?;
# Ok(())
# }
```

## Handling results

Only HTTP 200 can yield a file. A partial response such as HTTP 206 returns
an error. The SDK checks responses labeled `application/json` for nonzero
platform codes even on HTTP 200. [API diagnostics](api-errors.md) retain
available error codes and diagnostic IDs while hiding sensitive content.

Choose your own destination. Treat the server's filename as untrusted
metadata and keep downloaded photos, documents and tokens out of logs.
The existing JSON methods retain their signatures and response types.
For TXT and SRT files, see [Minutes transcript downloads](drive-files.md#download-a-minutes-transcript).
