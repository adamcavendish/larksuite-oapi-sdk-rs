use larksuite_oapi_sdk_rs::id::{FileKey, ImageKey};
use larksuite_oapi_sdk_rs::{LarkClient, RequestOption};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let app_id = std::env::var("APP_ID").expect("APP_ID env var required");
    let app_secret = std::env::var("APP_SECRET").expect("APP_SECRET env var required");
    let image_path = std::env::var("IMAGE_PATH").ok();
    let file_path = std::env::var("FILE_PATH").ok();
    let image_key = std::env::var("IMAGE_KEY")
        .ok()
        .map(ImageKey::try_from)
        .transpose()?;
    let file_key = std::env::var("FILE_KEY")
        .ok()
        .map(FileKey::try_from)
        .transpose()?;

    let client = LarkClient::builder(app_id, app_secret).build()?;
    let option = RequestOption::default();

    if let Some(image_path) = image_path {
        let data = std::fs::read(&image_path)?;
        let resp = client.im().image.create("message", data, &option).await?;
        resp.data
            .as_ref()
            .ok_or("missing upload data")?
            .image_key
            .require()?;
        println!("Image uploaded");
    }

    if let Some(file_path) = file_path {
        let data = std::fs::read(&file_path)?;
        let file_name = std::path::Path::new(&file_path)
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("upload.bin");
        let resp = client
            .im()
            .file
            .create("stream", file_name, None, data, &option)
            .await?;
        resp.data
            .as_ref()
            .ok_or("missing upload data")?
            .file_key
            .require()?;
        println!("File uploaded");
    }

    if let Some(image_key) = image_key {
        let resp = client.im().image.get(&image_key, &option).await?;
        resp.api_resp.check_status()?;
        println!(
            "downloaded image: file_name={:?}, bytes={}",
            resp.file_name,
            resp.data.len()
        );
    }

    if let Some(file_key) = file_key {
        let resp = client.im().file.get(&file_key, &option).await?;
        resp.api_resp.check_status()?;
        println!(
            "downloaded file: file_name={:?}, bytes={}",
            resp.file_name,
            resp.data.len()
        );
    }

    Ok(())
}
