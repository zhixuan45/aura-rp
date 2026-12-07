use base64::Engine;
use mellowlight_core_types::{
    CoreError, CoreResult, ProviderConfig, Sticker, StickerClassification, StickerSettings,
};
use mellowlight_gateway::classify_sticker_image;
use tauri::State;
use uuid::Uuid;

use crate::commands::resolve_provider_api_key;
use crate::state::AppState;

const MAX_STICKER_BYTES: usize = 5 * 1024 * 1024;
const MAX_BASE64_CHARS: usize = MAX_STICKER_BYTES.div_ceil(3) * 4;

struct DecodedImage {
    mime: String,
    bytes: Vec<u8>,
}

fn decode_image(data_url: &str) -> CoreResult<DecodedImage> {
    let (header, encoded) = data_url
        .split_once(',')
        .ok_or_else(|| CoreError::InvalidInput("图片必须使用 data URL".into()))?;
    if encoded.len() > MAX_BASE64_CHARS {
        return Err(CoreError::InvalidInput(
            "图片编码长度超过 5 MiB 限制".into(),
        ));
    }
    let mime = header
        .strip_prefix("data:")
        .and_then(|s| s.strip_suffix(";base64"))
        .ok_or_else(|| CoreError::InvalidInput("图片 data URL 格式无效".into()))?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .map_err(|_| CoreError::InvalidInput("图片 Base64 无效".into()))?;
    if bytes.is_empty() || bytes.len() > MAX_STICKER_BYTES {
        return Err(CoreError::InvalidInput(
            "图片大小必须在 1 字节到 5 MiB 之间".into(),
        ));
    }
    let actual = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        "image/png"
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        "image/jpeg"
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        "image/gif"
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        "image/webp"
    } else {
        return Err(CoreError::InvalidInput(
            "不支持的图片格式或文件魔数不匹配".into(),
        ));
    };
    if mime != actual {
        return Err(CoreError::InvalidInput("图片 MIME 与文件内容不匹配".into()));
    }
    Ok(DecodedImage {
        mime: actual.into(),
        bytes,
    })
}

#[tauri::command]
pub async fn get_sticker_settings(state: State<'_, AppState>) -> Result<StickerSettings, String> {
    state
        .db
        .chat_stickers_enabled()
        .await
        .map(|chat_stickers_enabled| StickerSettings {
            chat_stickers_enabled,
        })
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn set_sticker_settings(
    state: State<'_, AppState>,
    chat_stickers_enabled: bool,
) -> Result<StickerSettings, String> {
    state
        .db
        .set_chat_stickers_enabled(chat_stickers_enabled)
        .await
        .map_err(|e| e.to_string())?;
    Ok(StickerSettings {
        chat_stickers_enabled,
    })
}

#[tauri::command]
pub async fn classify_sticker(
    state: State<'_, AppState>,
    data_url: String,
    provider_id: String,
    model_id: String,
) -> Result<StickerClassification, String> {
    decode_image(&data_url).map_err(|e| e.to_string())?;
    let mut provider: ProviderConfig = state
        .db
        .list_providers()
        .await
        .map_err(|e| e.to_string())?
        .into_iter()
        .find(|p| p.id == provider_id && p.enabled)
        .ok_or_else(|| "未找到启用的分类供应商".to_string())?;
    if !provider.effective_models().iter().any(|m| m == &model_id) {
        return Err("所选模型不属于该供应商".into());
    }
    provider.model = model_id;
    let key = resolve_provider_api_key(&state.secrets, &provider)
        .await
        .ok_or_else(|| "请检查视觉供应商的 API 密钥或密钥库解锁状态".to_string())?;
    let limiter = state.rate_limiters.get_or_create(
        &provider.id,
        &provider.model,
        provider.effective_rate_limit(&provider.model),
    );
    // Image tokenization is model-specific; reserve the request even without a provider token count.
    limiter.try_acquire(1).map_err(|e| e.to_string())?;
    classify_sticker_image(&provider, &key, &data_url)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn confirm_sticker(
    state: State<'_, AppState>,
    data_url: String,
    category: String,
    keywords: Vec<String>,
    description: String,
) -> Result<Sticker, String> {
    let image = decode_image(&data_url).map_err(|e| e.to_string())?;
    let category = category.trim();
    let description = description.trim();
    if category.is_empty() || description.is_empty() {
        return Err("分类和描述不能为空".into());
    }
    let sticker = Sticker {
        id: Uuid::new_v4().to_string(),
        category: category.into(),
        keywords: keywords
            .into_iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect(),
        description: description.into(),
        mime_type: image.mime,
    };
    state
        .db
        .store_sticker(&sticker, &image.bytes)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn list_stickers(
    state: State<'_, AppState>,
    query: Option<String>,
    category: Option<String>,
) -> Result<Vec<Sticker>, String> {
    state
        .db
        .list_stickers(query.as_deref(), category.as_deref())
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_sticker_image(state: State<'_, AppState>, id: String) -> Result<String, String> {
    let (mime, bytes) = state
        .db
        .get_sticker_image(&id)
        .await
        .map_err(|e| e.to_string())?;
    Ok(format!(
        "data:{mime};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    ))
}
