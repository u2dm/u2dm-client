use matrix_sdk::Client;
use matrix_sdk::ruma::UInt;
use matrix_sdk::ruma::events::room::ImageInfo;
use mime::Mime;
use serde_json::{Map, Value, to_value};
use tokio::fs;

use crate::adapters::matrix::timeline::upload_limit;
use crate::adapters::room_banner::{INFO_FIELD, URL_FIELD};
use crate::domain::media::PickedAttachment;
use crate::error::{AppError, Result};

fn image_info(picked: &PickedAttachment) -> ImageInfo {
    let mut info = ImageInfo::new();
    info.mimetype = Some(picked.mimetype.clone());
    info.size = UInt::new(picked.size);
    if let Some((width, height)) = picked.dimensions {
        info.width = Some(UInt::from(width));
        info.height = Some(UInt::from(height));
    }
    info
}

pub(super) fn picture_content(mxc: &str, picked: &PickedAttachment) -> Result<Map<String, Value>> {
    let mut content = Map::new();
    content.insert(URL_FIELD.to_owned(), Value::from(mxc));
    content.insert(INFO_FIELD.to_owned(), to_value(image_info(picked))?);
    Ok(content)
}

pub(in crate::adapters::matrix) async fn uploaded_picture(
    client: &Client,
    picked: &PickedAttachment,
) -> Result<String> {
    if let Some(limit) = upload_limit(client).await
        && picked.size > limit
    {
        return Err(AppError::AttachmentTooLarge { limit });
    }
    let mimetype: Mime = picked.mimetype.parse().map_err(AppError::other)?;
    let data = fs::read(&picked.path).await?;
    let uploaded = client
        .media()
        .upload(&mimetype, data, None)
        .await
        .map_err(AppError::other)?;
    Ok(uploaded.content_uri.to_string())
}
