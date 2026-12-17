# Drive media previews

Use `client.drive().media.preview_result` to check which previews Drive has
generated for an uploaded file. Use `preview_download` when you know the
artifact code. Both operations accept a user or tenant token and require
`drive:file:download` and access to the file.

## Find a ready preview

`preview_result(file_token, version, option)` reads
`POST /open-apis/drive/v1/medias/{file_token}/preview_result`. With `None`,
Drive resolves the version. With `Some(version)`, the SDK trims surrounding
whitespace and rejects a blank value. The read follows the configured retry
policy and never polls, downloads or falls back to the source file.

This example downloads a PDF only if it is ready and the version is known.
It uses the requested version first, then the version reported by Drive.
Pinning the download prevents a newer upload from changing the selected file
between requests.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};

async fn download_ready_pdf(
    client: &LarkClient,
    file_token: &str,
    version: Option<&str>,
    option: &RequestOption,
) -> Result<(), LarkError> {
    let media = client.drive().media;
    let requested = version.map(str::trim);
    let response = media.preview_result(file_token, requested, option).await?;
    let Some(data) = response.data else {
        return Ok(());
    };
    let resolved = data.version.as_deref().map(str::trim).filter(|v| !v.is_empty());
    let Some(version) = requested.or(resolved) else {
        return Ok(());
    };

    let pdf_type = data.preview_results.iter().flatten()
        .filter(|item| item.is_ready())
        .filter_map(|item| item.preview_type.as_deref())
        .find(|code| *code == "0");
    if let Some(code) = pdf_type {
        let pdf = media.preview_download(file_token, code, Some(version), option).await?;
        println!("Downloaded {} PDF bytes", pdf.data.len());
    }
    Ok(())
}
```

`preview_results` preserves server order. A missing list stays `None` and
an explicit empty list becomes `Some(vec![])`. Type codes, status codes and
versions accept integers or strings and are exposed as strings. Only status
`"0"` means ready. A processing (`"1"`), unknown or missing status leaves
`is_ready()` false. Inspect `reason` for any explanation supplied by Drive.

## Download a known artifact

`client.drive().media.preview_download(...)` downloads one selected binary
preview artifact from `GET /open-apis/drive/v1/medias/{file_token}/preview_download`.
It accepts either user or tenant request credentials and returns
[`DownloadResp`](../src/service/common.rs), including the response bytes and an
optional file name from `Content-Disposition`.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, RequestOption};

# async fn example() -> Result<(), Box<dyn std::error::Error>> {
let client = LarkClient::builder("app_id", "app_secret").build()?;
let preview = client
    .drive()
    .media
    .preview_download("file_token", "16", Some("file_version"), &RequestOption::default())
    .await?;
println!("downloaded {} bytes", preview.data.len());
# Ok(())
# }
```

`preview_type` is an open string. Code `"16"` selects the source file directly.
Calling `preview_download` skips preview discovery and returns the bytes in
memory. The application chooses where to save them.
