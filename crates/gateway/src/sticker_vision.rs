use std::time::Duration;

use mellowlight_core_types::{
    CoreError, CoreResult, ProviderConfig, ProviderKind, StickerClassification,
};
use reqwest::{Client, StatusCode};
use serde_json::{json, Value};

const CLASSIFICATION_PROMPT: &str = "请为聊天表情包生成简体中文标签。只返回 JSON 对象，含 category（简短情绪或用途）、keywords（便于搜索的词组数组）、description（一句话描述可见动作、神情及图中文字，供聊天模型理解）。无法辨认时说明原因，不要虚构。";

fn openai_endpoint(base_url: &str) -> String {
    let base = base_url.trim_end_matches('/');
    if base.ends_with("/chat/completions") {
        base.to_owned()
    } else {
        format!("{base}/chat/completions")
    }
}

fn gemini_endpoint(config: &ProviderConfig) -> String {
    let base = if config.base_url.trim().is_empty() {
        "https://generativelanguage.googleapis.com/v1beta"
    } else {
        config.base_url.trim_end_matches('/')
    };
    format!("{base}/models/{}:generateContent", config.model)
}

fn openai_payload(model: &str, data_url: &str) -> Value {
    json!({"model": model, "temperature": 0, "messages": [{"role":"user", "content":[
        {"type":"text", "text": CLASSIFICATION_PROMPT},
        {"type":"image_url", "image_url":{"url":data_url}}
    ]}]})
}

fn gemini_payload(data_url: &str) -> CoreResult<Value> {
    let (mime_type, encoded) = data_url
        .strip_prefix("data:")
        .and_then(|v| v.split_once(";base64,"))
        .ok_or_else(|| CoreError::InvalidInput("sticker image must be a base64 data URL".into()))?;
    if mime_type.is_empty() || encoded.is_empty() {
        return Err(CoreError::InvalidInput(
            "sticker image data URL is incomplete".into(),
        ));
    }
    Ok(
        json!({"contents":[{"parts":[{"text":CLASSIFICATION_PROMPT},{"inline_data":{"mime_type":mime_type,"data":encoded}}]}],"generationConfig":{"temperature":0,"responseMimeType":"application/json"}}),
    )
}

fn decode_classification(raw: &str) -> CoreResult<StickerClassification> {
    let raw = raw.trim();
    let json_text = raw
        .strip_prefix("```json")
        .or_else(|| raw.strip_prefix("```"))
        .unwrap_or(raw);
    let json_text = json_text.strip_suffix("```").unwrap_or(json_text).trim();
    let value: Value = serde_json::from_str(json_text).map_err(|_| {
        CoreError::Gateway("vision provider returned invalid classification JSON".into())
    })?;
    let category = value
        .get("category")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| CoreError::Gateway("vision provider response is missing category".into()))?;
    let keywords = value
        .get("keywords")
        .and_then(Value::as_array)
        .ok_or_else(|| CoreError::Gateway("vision provider response is missing keywords".into()))?
        .iter()
        .map(|v| {
            v.as_str().map(str::to_owned).ok_or_else(|| {
                CoreError::Gateway("vision provider keywords must be strings".into())
            })
        })
        .collect::<CoreResult<Vec<_>>>()?;
    let description = value
        .get("description")
        .and_then(Value::as_str)
        .ok_or_else(|| {
            CoreError::Gateway("vision provider response is missing description".into())
        })?;
    Ok(StickerClassification {
        category: category.trim().into(),
        keywords,
        description: description.trim().into(),
    })
}

fn provider_text(config: &ProviderConfig, body: &Value) -> CoreResult<String> {
    let text = match config.kind {
        ProviderKind::OpenAiCompat => body
            .pointer("/choices/0/message/content")
            .and_then(Value::as_str),
        ProviderKind::Gemini => body
            .pointer("/candidates/0/content/parts")
            .and_then(Value::as_array)
            .and_then(|parts| {
                parts
                    .iter()
                    .rev()
                    .filter(|part| part["thought"] != true)
                    .find_map(|part| part["text"].as_str())
            }),
    };
    text.map(str::to_owned).ok_or_else(|| {
        if body.pointer("/candidates/0/finishReason").and_then(Value::as_str).is_some_and(|s| s != "STOP") {
            CoreError::Gateway("vision provider could not process the image (possibly unsupported vision or safety blocked)".into())
        } else { CoreError::Gateway("vision provider returned no image classification; verify that the selected model supports vision".into()) }
    })
}

fn http_error(status: StatusCode) -> CoreError {
    CoreError::Gateway(format!(
        "vision provider request failed with HTTP {}; verify model vision support and provider configuration",
        status.as_u16()
    ))
}

/// Sends a sticker data URL to the configured vision-capable provider and parses its classification.
pub async fn classify_sticker_image(
    config: &ProviderConfig,
    key: &str,
    data_url: &str,
) -> CoreResult<StickerClassification> {
    if data_url.trim().is_empty() {
        return Err(CoreError::InvalidInput(
            "sticker image data URL is empty".into(),
        ));
    }
    let client = Client::builder()
        .timeout(Duration::from_secs(60))
        .build()
        .map_err(|_| CoreError::Gateway("could not initialize vision provider client".into()))?;
    let response = match config.kind {
        ProviderKind::OpenAiCompat => {
            let mut request = client
                .post(openai_endpoint(&config.base_url))
                .json(&openai_payload(&config.model, data_url));
            if !key.is_empty() {
                request = request.bearer_auth(key);
            }
            request.send().await
        }
        ProviderKind::Gemini => {
            let payload = gemini_payload(data_url)?;
            client
                .post(gemini_endpoint(config))
                .query(&[("key", key)])
                .json(&payload)
                .send()
                .await
        }
    }
    .map_err(|err| {
        if err.is_timeout() {
            CoreError::Timeout("vision provider request timed out".into())
        } else {
            CoreError::Gateway(
                "vision provider request failed; check provider connectivity and configuration"
                    .into(),
            )
        }
    })?;
    let status = response.status();
    if !status.is_success() {
        return Err(http_error(status));
    }
    let body: Value = response
        .json()
        .await
        .map_err(|_| CoreError::Gateway("vision provider returned an invalid response".into()))?;
    let text = provider_text(config, &body)?;
    decode_classification(&text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_openai_image_payload_without_exposing_credentials() {
        let payload = openai_payload("vision-model", "data:image/png;base64,QUJD");
        assert_eq!(
            payload
                .pointer("/messages/0/content/1/image_url/url")
                .and_then(Value::as_str),
            Some("data:image/png;base64,QUJD")
        );
        assert_eq!(payload["model"], "vision-model");
        assert!(payload.to_string().find("secret").is_none());
    }

    #[test]
    fn builds_gemini_inline_image_payload() {
        let payload = gemini_payload("data:image/webp;base64,QUJD").unwrap();
        assert_eq!(
            payload
                .pointer("/contents/0/parts/1/inline_data/mime_type")
                .and_then(Value::as_str),
            Some("image/webp")
        );
        assert_eq!(
            payload
                .pointer("/contents/0/parts/1/inline_data/data")
                .and_then(Value::as_str),
            Some("QUJD")
        );
    }

    #[test]
    fn parses_classification_and_rejects_invalid_response() {
        let result = decode_classification(
            r#"```json
{"category":"animal","keywords":["cat","cute"],"description":"A smiling cat sticker."}
```"#,
        )
        .unwrap();
        assert_eq!(result.category, "animal");
        assert_eq!(result.keywords, vec!["cat", "cute"]);
        assert!(decode_classification("not json").is_err());
    }
}
