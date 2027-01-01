use crate::card::PatchableCard;
use crate::id::{FileKey, MessageId};
use crate::service::common::{DownloadResp, EmptyResp};
use crate::service::im::{
    CreateFileResp, CreateImageResp, EditableContent, MessageReceipt, MessageResourceKey,
    SendMessage,
};
use crate::{LarkClient, LarkError, RequestOption};

use super::stream::StreamUpdate;

/// High-level channel message and message-resource operations.
pub struct ChannelMessaging<'a> {
    client: &'a LarkClient,
}

impl<'a> ChannelMessaging<'a> {
    pub(crate) fn new(client: &'a LarkClient) -> Self {
        Self { client }
    }

    /// Submit one message through the IM service. A reply cannot be rerouted
    /// and the SDK does not split content, change its format or upload files.
    pub async fn send(
        &self,
        message: &SendMessage,
        option: &RequestOption,
    ) -> Result<MessageReceipt, LarkError> {
        self.client.im().message.send(message, option).await
    }

    /// Edit a text message once, preserving the original ID.
    pub async fn edit_text(
        &self,
        message_id: &MessageId,
        text: &str,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        let response = self
            .client
            .im()
            .message
            .update(message_id, &EditableContent::Text(text.to_owned()), option)
            .await?;
        Ok(EmptyResp {
            api_resp: response.api_resp,
            code_error: response.code_error,
        })
    }

    /// Replace an existing shared card once using IM PATCH.
    pub async fn edit_card(
        &self,
        message_id: &MessageId,
        card: &impl PatchableCard,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        self.client
            .im()
            .message
            .patch(message_id, card, option)
            .await
    }

    pub async fn upload_image(
        &self,
        image_type: &str,
        data: Vec<u8>,
        option: &RequestOption,
    ) -> Result<CreateImageResp, LarkError> {
        self.client
            .im()
            .image
            .create(image_type, data, option)
            .await
    }

    pub async fn upload_file(
        &self,
        file_type: &str,
        file_name: &str,
        duration: Option<i64>,
        data: Vec<u8>,
        option: &RequestOption,
    ) -> Result<CreateFileResp, LarkError> {
        self.client
            .im()
            .file
            .create(file_type, file_name, duration, data, option)
            .await
    }

    pub async fn download_message_resource(
        &self,
        message_id: &MessageId,
        key: MessageResourceKey<'_>,
        option: &RequestOption,
    ) -> Result<DownloadResp, LarkError> {
        self.client
            .im()
            .message_resource
            .get(message_id, key, option)
            .await
    }

    pub async fn download_file(
        &self,
        message_id: &MessageId,
        file_key: &FileKey,
        option: &RequestOption,
    ) -> Result<DownloadResp, LarkError> {
        self.download_message_resource(message_id, MessageResourceKey::File(file_key), option)
            .await
    }

    pub async fn flush_stream_text(
        &self,
        stream: &mut StreamUpdate,
        option: &RequestOption,
    ) -> Result<Option<EmptyResp>, LarkError> {
        if !stream.should_flush() {
            return Ok(None);
        }
        let content = stream.pending_content();
        let resp = self.edit_text(&stream.message_id, &content, option).await?;
        stream.mark_flushed();
        Ok(Some(resp))
    }
}
