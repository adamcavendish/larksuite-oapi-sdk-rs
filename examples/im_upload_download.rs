use larksuite_oapi_sdk_rs::id::{FileKey, ImageKey};
use larksuite_oapi_sdk_rs::service::im::{Attachment, MediaUpload, UploadFileType, UploadSource};
use larksuite_oapi_sdk_rs::{LarkClient, RequestOption};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let app_id = std::env::var("APP_ID")?;
    let app_secret = std::env::var("APP_SECRET")?;
    let image_path = std::env::var_os("IMAGE_PATH").map(std::path::PathBuf::from);
    let file_path = std::env::var_os("FILE_PATH").map(std::path::PathBuf::from);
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

    let im = client.im();

    if let Some(path) = image_path {
        let upload = MediaUpload::image(UploadSource::Path(path));
        let Attachment::Image(_key) = im.upload(upload, &option).await? else {
            return Err("expected an image upload receipt".into());
        };
        // Save the key before sending a separate message.
        println!("Image uploaded");
    }

    if let Some(path) = file_path {
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or("expected a UTF-8 file name")?
            .to_owned();
        let upload = MediaUpload::file(UploadSource::Path(path), name, UploadFileType::Stream);
        let Attachment::File { file_key: _key, .. } = im.upload(upload, &option).await? else {
            return Err("expected a file upload receipt".into());
        };
        println!("File uploaded");
    }

    if let Some(image_key) = image_key {
        let resp = im.image.get(&image_key, &option).await?;
        resp.api_resp.check_status()?;
        println!("Downloaded {} image bytes", resp.data.len());
    }

    if let Some(file_key) = file_key {
        let resp = im.file.get(&file_key, &option).await?;
        resp.api_resp.check_status()?;
        println!("Downloaded {} file bytes", resp.data.len());
    }

    Ok(())
}
