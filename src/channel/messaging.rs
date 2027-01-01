use std::path::Path;

use crate::card::PatchableCard;
use crate::id::{FileKey, MessageId};
use crate::service::common::{DownloadResp, EmptyResp};
use crate::service::im::v1::{
    CreateFileResp, CreateImageResp, CreateMessageReqBody, CreateMessageResp, FileResource,
    ImageResource, MessageResource, MessageResourceDownload, MessageType, PatchMessageReqBody,
    ReplyMessageReqBody, ReplyMessageResp, UpdateMessageReqBody,
};
use crate::service::im::{MessageResourceKey, Recipient};
use crate::{LarkClient, LarkError, RequestOption};

use super::composition::{compose_mentions_text_prefix, markdown_to_post};
use super::duration::{infer_audio_duration_ms, infer_video_duration_ms};
use super::safety::{fetch_source_url, file_name_from_url};
use super::stream::{StreamUpdate, split_markdown, text_content};
use super::types::{MediaKind, SendInput, SendResult, UploadInput};

const DEFAULT_TEXT_CHUNK_LIMIT: usize = 20_000;

/// High-level channel message and message-resource operations.
pub struct ChannelMessaging<'a> {
    client: &'a LarkClient,
}

impl<'a> ChannelMessaging<'a> {
    pub(crate) fn new(client: &'a LarkClient) -> Self {
        Self { client }
    }

    pub async fn send_text(
        &self,
        target: &Recipient,
        text: &str,
        option: &RequestOption,
    ) -> Result<CreateMessageResp, LarkError> {
        self.message_resource()
            .create(
                &CreateMessageReqBody {
                    receive_id: target.clone(),
                    msg_type: Some(MessageType::TEXT.to_string()),
                    content: Some(text_content(text)?),
                    uuid: None,
                },
                option,
            )
            .await
    }

    pub async fn send(
        &self,
        input: &SendInput,
        option: &RequestOption,
    ) -> Result<SendResult, LarkError> {
        let recipient = input
            .recipient
            .as_ref()
            .ok_or_else(|| LarkError::missing_parameter("recipient"))?;
        recipient.validate()?;
        let mut input = input.clone();
        validate_uuid(input.uuid.as_deref())?;
        self.prepare_uploads(&mut input, option).await?;
        let route = SendRoute {
            recipient,
            reply_message_id: input.reply_message_id.as_ref(),
        };

        match build_payloads(&input)? {
            SendPayloads::Single { msg_type, content } => {
                self.send_one_with_fallback(route, &msg_type, &content, &input, option)
                    .await
            }
            SendPayloads::Chunks(chunks) => {
                let total = chunks.len();
                let mut chunk_ids = Vec::new();
                let mut chat_id = None;
                for (index, (msg_type, content)) in chunks.into_iter().enumerate() {
                    let mut chunk_input = input.clone();
                    chunk_input.uuid = payload_uuid(input.uuid.as_deref(), index, total, false)?;
                    let result = self
                        .send_one_with_fallback(route, &msg_type, &content, &chunk_input, option)
                        .await?;
                    if chat_id.is_none() {
                        chat_id = result.chat_id.clone();
                    }
                    chunk_ids.push(result.message_id);
                }
                let message_id = chunk_ids.first().cloned().ok_or_else(|| {
                    LarkError::missing("content", "channel send produced no chunks")
                })?;
                Ok(SendResult {
                    message_id,
                    chunk_ids: if chunk_ids.len() > 1 {
                        chunk_ids
                    } else {
                        Vec::new()
                    },
                    chat_id,
                })
            }
        }
    }

    /// Reply to a message without retrying it as a top-level message.
    pub async fn reply(
        &self,
        message_id: &MessageId,
        input: &SendInput,
        option: &RequestOption,
    ) -> Result<SendResult, LarkError> {
        self.reply_with_threading(message_id, input, None, option)
            .await
    }

    /// Reply to a message in its topic without retrying it as a top-level message.
    pub async fn reply_in_thread(
        &self,
        message_id: &MessageId,
        input: &SendInput,
        option: &RequestOption,
    ) -> Result<SendResult, LarkError> {
        self.reply_with_threading(message_id, input, Some(true), option)
            .await
    }

    pub async fn send_text_with_fallback(
        &self,
        targets: &[Recipient],
        text: &str,
        option: &RequestOption,
    ) -> Result<CreateMessageResp, LarkError> {
        let mut last_error = None;
        let mut last_api_error = None;
        for target in targets {
            match self.send_text(target, text, option).await {
                Ok(resp) if resp.success() => return Ok(resp),
                Ok(resp) => last_api_error = Some(resp.code_error.clone()),
                Err(err) => last_error = Some(err),
            }
        }
        if let Some(code_error) = last_api_error {
            return Err(LarkError::Api(Box::new(code_error)));
        }
        Err(last_error.unwrap_or_else(|| {
            LarkError::missing(
                "targets",
                "send_text_with_fallback requires at least one target",
            )
        }))
    }

    pub async fn reply_text(
        &self,
        message_id: &MessageId,
        text: &str,
        reply_in_thread: bool,
        option: &RequestOption,
    ) -> Result<ReplyMessageResp, LarkError> {
        self.message_resource()
            .reply(
                message_id,
                &ReplyMessageReqBody {
                    content: Some(text_content(text)?),
                    msg_type: Some(MessageType::TEXT.to_string()),
                    reply_in_thread: Some(reply_in_thread),
                    uuid: None,
                },
                option,
            )
            .await
    }

    pub async fn edit_text(
        &self,
        message_id: &MessageId,
        text: &str,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        let response = self
            .message_resource()
            .update(
                message_id,
                &UpdateMessageReqBody {
                    msg_type: Some(MessageType::TEXT.to_string()),
                    content: Some(text_content(text)?),
                },
                option,
            )
            .await?;

        Ok(EmptyResp {
            api_resp: response.api_resp,
            code_error: response.code_error,
        })
    }

    pub async fn edit_card(
        &self,
        message_id: &MessageId,
        card: &impl PatchableCard,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        let body = PatchMessageReqBody::interactive_card(card)?;
        self.message_resource()
            .patch(message_id, &body, option)
            .await
    }

    pub async fn send_markdown_chunks(
        &self,
        target: &Recipient,
        markdown: &str,
        max_chars: usize,
        option: &RequestOption,
    ) -> Result<Vec<CreateMessageResp>, LarkError> {
        let mut responses = Vec::new();
        for chunk in split_markdown(markdown, max_chars) {
            responses.push(self.send_text(target, &chunk, option).await?);
        }
        Ok(responses)
    }

    pub async fn upload_image(
        &self,
        image_type: &str,
        data: Vec<u8>,
        option: &RequestOption,
    ) -> Result<CreateImageResp, LarkError> {
        self.image_resource().create(image_type, data, option).await
    }

    pub async fn upload_file(
        &self,
        file_type: &str,
        file_name: &str,
        duration: Option<i64>,
        data: Vec<u8>,
        option: &RequestOption,
    ) -> Result<CreateFileResp, LarkError> {
        self.file_resource()
            .create(file_type, file_name, duration, data, option)
            .await
    }

    pub async fn download_message_resource(
        &self,
        message_id: &MessageId,
        key: MessageResourceKey<'_>,
        option: &RequestOption,
    ) -> Result<DownloadResp, LarkError> {
        self.message_resource_download()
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

    async fn reply_with_threading(
        &self,
        message_id: &MessageId,
        input: &SendInput,
        reply_in_thread: Option<bool>,
        option: &RequestOption,
    ) -> Result<SendResult, LarkError> {
        validate_strict_reply_input(input)?;
        let mut input = input.clone();
        validate_uuid(input.uuid.as_deref())?;
        self.prepare_uploads(&mut input, option).await?;

        match build_payloads(&input)? {
            SendPayloads::Single { msg_type, content } => {
                self.send_reply_one(
                    message_id,
                    &msg_type,
                    &content,
                    reply_in_thread,
                    input.uuid.as_deref(),
                    option,
                )
                .await
            }
            SendPayloads::Chunks(chunks) => {
                let total = chunks.len();
                let mut chunk_ids = Vec::new();
                let mut chat_id = None;
                for (index, (msg_type, content)) in chunks.into_iter().enumerate() {
                    let uuid = payload_uuid(input.uuid.as_deref(), index, total, false)?;
                    let result = self
                        .send_reply_one(
                            message_id,
                            &msg_type,
                            &content,
                            reply_in_thread,
                            uuid.as_deref(),
                            option,
                        )
                        .await?;
                    if chat_id.is_none() {
                        chat_id = result.chat_id.clone();
                    }
                    chunk_ids.push(result.message_id);
                }
                let message_id = chunk_ids.first().cloned().ok_or_else(|| {
                    LarkError::missing("content", "channel reply produced no chunks")
                })?;
                Ok(SendResult {
                    message_id,
                    chunk_ids: if chunk_ids.len() > 1 {
                        chunk_ids
                    } else {
                        Vec::new()
                    },
                    chat_id,
                })
            }
        }
    }

    async fn prepare_uploads(
        &self,
        input: &mut SendInput,
        option: &RequestOption,
    ) -> Result<(), LarkError> {
        if input
            .image_path
            .as_deref()
            .is_some_and(|path| !path.is_empty())
            && input.image_key.is_none()
        {
            let path = input.image_path.as_deref().unwrap();
            let data = std::fs::read(path)?;
            let resp = self.upload_image("message", data, option).await?;
            if !resp.success() {
                return Err(LarkError::Api(Box::new(resp.code_error)));
            }
            input.image_key = Some(
                resp.data
                    .ok_or_else(|| resp.api_resp.missing_field("data"))?
                    .image_key
                    .into_response_field(&resp.api_resp, "data.image_key")?,
            );
        }

        if input
            .file_path
            .as_deref()
            .is_some_and(|path| !path.is_empty())
            && input.file_key.is_none()
        {
            let path = input.file_path.as_deref().unwrap();
            let data = std::fs::read(path)?;
            let file_name = file_name_from_path(path);
            let resp = self
                .upload_file("stream", &file_name, None, data, option)
                .await?;
            if !resp.success() {
                return Err(LarkError::Api(Box::new(resp.code_error)));
            }
            input.file_key = Some(
                resp.data
                    .ok_or_else(|| resp.api_resp.missing_field("data"))?
                    .file_key
                    .into_response_field(&resp.api_resp, "data.file_key")?,
            );
        }

        if input.audio_key.is_none()
            && input.video_key.is_none()
            && input.file_key.is_none()
            && input.image_key.is_none()
            && let Some(media) = input.media.take()
        {
            self.upload_media(media, input, option).await?;
        }
        Ok(())
    }

    async fn upload_media(
        &self,
        input: UploadInput,
        message: &mut SendInput,
        option: &RequestOption,
    ) -> Result<(), LarkError> {
        let kind = input
            .kind
            .ok_or_else(|| LarkError::missing_parameter("kind"))?;
        let data = if let Some(bytes) = input.source_bytes {
            bytes
        } else if let Some(path) = input.source_path.as_deref().filter(|path| !path.is_empty()) {
            std::fs::read(path)?
        } else if let Some(url) = input.source_url.as_deref().filter(|url| !url.is_empty()) {
            fetch_source_url(url).await?
        } else {
            return Err(LarkError::missing(
                "source",
                "media source_bytes, source_path, or source_url is required",
            ));
        };

        if kind == MediaKind::Image {
            let resp = self.upload_image("message", data, option).await?;
            if !resp.success() {
                return Err(LarkError::Api(Box::new(resp.code_error)));
            }
            message.image_key = Some(
                resp.data
                    .ok_or_else(|| resp.api_resp.missing_field("data"))?
                    .image_key
                    .into_response_field(&resp.api_resp, "data.image_key")?,
            );
            return Ok(());
        }

        let duration = match kind {
            MediaKind::Audio if input.duration.is_none_or(|duration| duration <= 0) => {
                Some(infer_audio_duration_ms(&data)?)
            }
            MediaKind::Video if input.duration.is_none_or(|duration| duration <= 0) => {
                Some(infer_video_duration_ms(&data)?)
            }
            _ => input.duration,
        };
        let file_type = match kind {
            MediaKind::Audio => "opus",
            MediaKind::Video => "mp4",
            MediaKind::File | MediaKind::Image => "stream",
        };
        let file_name = input
            .file_name
            .clone()
            .or_else(|| input.source_path.as_deref().map(file_name_from_path))
            .or_else(|| input.source_url.as_deref().and_then(file_name_from_url))
            .unwrap_or_else(|| match kind {
                MediaKind::Audio => "voice.opus".into(),
                MediaKind::Video => "video.mp4".into(),
                _ => "upload.bin".into(),
            });
        let resp = self
            .upload_file(file_type, &file_name, duration, data, option)
            .await?;
        if !resp.success() {
            return Err(LarkError::Api(Box::new(resp.code_error)));
        }
        let key = resp
            .data
            .ok_or_else(|| resp.api_resp.missing_field("data"))?
            .file_key
            .into_response_field(&resp.api_resp, "data.file_key")?;
        match kind {
            MediaKind::Audio => message.audio_key = Some(key),
            MediaKind::Video => message.video_key = Some(key),
            MediaKind::File => message.file_key = Some(key),
            MediaKind::Image => {
                return Err(LarkError::invalid_parameter("kind"));
            }
        }
        Ok(())
    }

    async fn send_one_with_fallback(
        &self,
        route: SendRoute<'_>,
        msg_type: &str,
        content: &str,
        input: &SendInput,
        option: &RequestOption,
    ) -> Result<SendResult, LarkError> {
        match self
            .send_one(route, msg_type, content, input.uuid.as_deref(), option)
            .await
        {
            Ok(result) => Ok(result),
            Err(err) if is_reply_target_gone(&err) && route.reply_message_id.is_some() => {
                self.send_one(
                    route.without_reply(),
                    msg_type,
                    content,
                    input.uuid.as_deref(),
                    option,
                )
                .await
            }
            Err(err) if is_format_error(&err) && msg_type != MessageType::TEXT => {
                let fallback = input.markdown.as_deref().or(input.text.as_deref());
                if let Some(fallback) = fallback {
                    let fallback_text = format!(
                        "{}{}",
                        compose_mentions_text_prefix(&input.mentions),
                        fallback
                    );
                    let content = text_content(&fallback_text)?;
                    let fallback_uuid = fallback_uuid(input.uuid.as_deref())?;
                    self.send_one(
                        route,
                        MessageType::TEXT,
                        &content,
                        fallback_uuid.as_deref(),
                        option,
                    )
                    .await
                } else {
                    Err(err)
                }
            }
            Err(err) => Err(err),
        }
    }

    async fn send_one(
        &self,
        route: SendRoute<'_>,
        msg_type: &str,
        content: &str,
        uuid: Option<&str>,
        option: &RequestOption,
    ) -> Result<SendResult, LarkError> {
        if let Some(message_id) = route.reply_message_id {
            return self
                .send_reply_one(message_id, msg_type, content, None, uuid, option)
                .await;
        }

        let resp = self
            .message_resource()
            .create(
                &CreateMessageReqBody {
                    receive_id: route.recipient.clone(),
                    msg_type: Some(msg_type.to_string()),
                    content: Some(content.to_string()),
                    uuid: uuid.map(str::to_string),
                },
                option,
            )
            .await?;
        if !resp.success() {
            return Err(LarkError::Api(Box::new(resp.code_error)));
        }
        let data = resp
            .data
            .ok_or_else(|| resp.api_resp.missing_field("data"))?;
        Ok(SendResult {
            message_id: data
                .message_id
                .into_response_field(&resp.api_resp, "data.message_id")?,
            chat_id: data
                .chat_id
                .optional()
                .map_err(|_| {
                    resp.api_resp
                        .invalid_field("data.chat_id", crate::error::ResponseFieldFailure::Invalid)
                })?
                .cloned(),
            chunk_ids: Vec::new(),
        })
    }

    async fn send_reply_one(
        &self,
        message_id: &MessageId,
        msg_type: &str,
        content: &str,
        reply_in_thread: Option<bool>,
        uuid: Option<&str>,
        option: &RequestOption,
    ) -> Result<SendResult, LarkError> {
        let resp = self
            .message_resource()
            .reply(
                message_id,
                &ReplyMessageReqBody {
                    content: Some(content.to_string()),
                    msg_type: Some(msg_type.to_string()),
                    reply_in_thread,
                    uuid: uuid.map(str::to_string),
                },
                option,
            )
            .await?;
        if !resp.success() {
            return Err(LarkError::Api(Box::new(resp.code_error)));
        }
        let data = resp
            .data
            .ok_or_else(|| resp.api_resp.missing_field("data"))?;
        Ok(SendResult {
            message_id: data
                .message_id
                .into_response_field(&resp.api_resp, "data.message_id")?,
            chat_id: data
                .chat_id
                .optional()
                .map_err(|_| {
                    resp.api_resp
                        .invalid_field("data.chat_id", crate::error::ResponseFieldFailure::Invalid)
                })?
                .cloned(),
            chunk_ids: Vec::new(),
        })
    }

    fn message_resource(&self) -> MessageResource<'_> {
        self.client.im().message
    }

    fn message_resource_download(&self) -> MessageResourceDownload<'_> {
        self.client.im().message_resource
    }

    fn file_resource(&self) -> FileResource<'_> {
        self.client.im().file
    }

    fn image_resource(&self) -> ImageResource<'_> {
        self.client.im().image
    }
}

#[derive(Clone, Copy)]
struct SendRoute<'a> {
    recipient: &'a Recipient,
    reply_message_id: Option<&'a MessageId>,
}

impl SendRoute<'_> {
    fn without_reply(self) -> Self {
        Self {
            reply_message_id: None,
            ..self
        }
    }
}

fn validate_strict_reply_input(input: &SendInput) -> Result<(), LarkError> {
    if input.recipient.is_some() {
        return Err(LarkError::conflict(
            "recipient",
            "strict channel replies must not set a recipient",
        ));
    }
    if input.reply_message_id.is_some() {
        return Err(LarkError::conflict(
            "reply_message_id",
            "strict channel replies use the message_id argument instead of reply_message_id",
        ));
    }
    Ok(())
}

fn validate_uuid(uuid: Option<&str>) -> Result<(), LarkError> {
    let Some(uuid) = uuid else {
        return Ok(());
    };
    if uuid.is_empty() {
        return Err(LarkError::missing("uuid", "channel uuid must not be empty"));
    }
    if uuid.chars().count() > 50 {
        return Err(LarkError::out_of_range(
            "uuid",
            "channel uuid must be at most 50 characters",
        ));
    }
    Ok(())
}

fn payload_uuid(
    uuid: Option<&str>,
    index: usize,
    total: usize,
    fallback: bool,
) -> Result<Option<String>, LarkError> {
    validate_uuid(uuid)?;
    let Some(uuid) = uuid else {
        return Ok(None);
    };
    if total == 1 && !fallback {
        return Ok(Some(uuid.to_string()));
    }

    let suffix = if fallback {
        "-fallback".to_string()
    } else {
        format!("-{}", index + 1)
    };
    if uuid.chars().count() + suffix.chars().count() > 50 {
        return Err(LarkError::out_of_range(
            "uuid",
            format!("channel uuid must leave room for the derived {suffix} suffix"),
        ));
    }
    Ok(Some(format!("{uuid}{suffix}")))
}

fn fallback_uuid(uuid: Option<&str>) -> Result<Option<String>, LarkError> {
    payload_uuid(uuid, 0, 1, true)
}

enum SendPayloads {
    Single { msg_type: String, content: String },
    Chunks(Vec<(String, String)>),
}

fn build_payloads(input: &SendInput) -> Result<SendPayloads, LarkError> {
    if let Some(image_key) = input.image_key.as_ref() {
        return single_json(
            MessageType::IMAGE,
            serde_json::json!({ "image_key": image_key }).into(),
        );
    }
    if let Some(audio_key) = input.audio_key.as_ref() {
        return single_json(
            MessageType::AUDIO,
            serde_json::json!({ "file_key": audio_key }).into(),
        );
    }
    if let Some(video_key) = input.video_key.as_ref() {
        return single_json(
            MessageType::MEDIA,
            serde_json::json!({ "file_key": video_key }).into(),
        );
    }
    if let Some(file_key) = input.file_key.as_ref() {
        return single_json(
            MessageType::FILE,
            serde_json::json!({ "file_key": file_key }).into(),
        );
    }
    if let Some(card) = non_empty(input.card.as_deref()) {
        return Ok(single(MessageType::INTERACTIVE, card));
    }
    if let Some(post) = non_empty(input.post.as_deref()) {
        return Ok(single(MessageType::POST, post));
    }
    if let Some(chat_id) = input.share_chat_id.as_ref() {
        return single_json(
            MessageType::SHARE_CHAT,
            serde_json::json!({ "chat_id": chat_id }).into(),
        );
    }
    if let Some(user_id) = input.share_user_id.as_ref() {
        return single_json(
            MessageType::SHARE_USER,
            serde_json::json!({ "user_id": user_id }).into(),
        );
    }
    if let Some(file_key) = input.sticker_file_key.as_ref() {
        return single_json(
            MessageType::STICKER,
            serde_json::json!({ "file_key": file_key }).into(),
        );
    }
    if let Some(markdown) = non_empty(input.markdown.as_deref()) {
        let mut chunks = Vec::new();
        for (idx, chunk) in split_markdown(markdown, DEFAULT_TEXT_CHUNK_LIMIT)
            .iter()
            .enumerate()
        {
            let mentions = if idx == 0 {
                input.mentions.as_slice()
            } else {
                &[]
            };
            chunks.push((
                MessageType::POST.to_string(),
                markdown_to_post(input.title.as_deref().unwrap_or_default(), chunk, mentions)?,
            ));
        }
        return Ok(SendPayloads::Chunks(chunks));
    }
    if let Some(text) = non_empty(input.text.as_deref()) {
        let full_text = format!("{}{}", compose_mentions_text_prefix(&input.mentions), text);
        let mut chunks = Vec::new();
        for chunk in super::stream::split_text(&full_text, DEFAULT_TEXT_CHUNK_LIMIT) {
            chunks.push((MessageType::TEXT.to_string(), text_content(&chunk)?));
        }
        return Ok(SendPayloads::Chunks(chunks));
    }
    Err(LarkError::missing(
        "content",
        "no valid channel message content provided",
    ))
}

fn single(msg_type: &str, content: &str) -> SendPayloads {
    SendPayloads::Single {
        msg_type: msg_type.to_string(),
        content: content.to_string(),
    }
}

fn single_json(msg_type: &str, content: crate::JsonValue) -> Result<SendPayloads, LarkError> {
    Ok(SendPayloads::Single {
        msg_type: msg_type.to_string(),
        content: serde_json::to_string(&content).map_err(LarkError::json_encode)?,
    })
}

fn non_empty(value: Option<&str>) -> Option<&str> {
    value.filter(|value| !value.is_empty())
}

fn file_name_from_path(path: &str) -> String {
    Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("upload.bin")
        .to_string()
}

fn is_reply_target_gone(err: &LarkError) -> bool {
    matches!(
        err,
        LarkError::Api(code)
            if matches!(code.code, 230020 | 230017 | 230011 | 230040)
    )
}

fn is_format_error(err: &LarkError) -> bool {
    matches!(err, LarkError::Api(code) if code.code == 230001)
}
