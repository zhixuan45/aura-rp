use std::collections::HashMap;

use mellowlight_core_types::Sticker;
use serde_json::{json, Value};

use crate::provider::{ChatToolCall, ChatToolDefinition};

pub const SEARCH_STICKERS_TOOL: &str = "search_stickers";
pub const SEND_STICKER_TOOL: &str = "send_sticker";

const MAX_SEARCH_RESULTS: usize = 8;

pub fn definitions() -> Vec<ChatToolDefinition> {
    vec![
        ChatToolDefinition {
            name: SEARCH_STICKERS_TOOL.to_string(),
            description:
                "Search the confirmed sticker catalog by Chinese or English keywords and an optional category. Use this before choosing a sticker."
                    .to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "query": {
                        "type": "string",
                        "description": "Search text. It may be a description, keyword, category, or sticker id."
                    },
                    "category": {
                        "type": "string",
                        "description": "Optional exact category filter."
                    }
                },
                "required": ["query"],
                "additionalProperties": false
            }),
        },
        ChatToolDefinition {
            name: SEND_STICKER_TOOL.to_string(),
            description:
                "Send one sticker that was returned by search_stickers. The application validates the sticker id and inserts it into the response."
                    .to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "sticker_id": {
                        "type": "string",
                        "description": "The id of a sticker returned by search_stickers."
                    }
                },
                "required": ["sticker_id"],
                "additionalProperties": false
            }),
        },
    ]
}

#[derive(Debug, Clone, PartialEq)]
pub struct StickerToolOutcome {
    pub result: Value,
    pub inserted_sticker_id: Option<String>,
}

pub struct StickerToolExecutor {
    stickers: Vec<Sticker>,
    call_cache: HashMap<String, StickerToolOutcome>,
}

impl StickerToolExecutor {
    pub fn new(stickers: Vec<Sticker>) -> Self {
        Self {
            stickers,
            call_cache: HashMap::new(),
        }
    }

    pub fn execute(&mut self, call: &ChatToolCall, call_identity: &str) -> StickerToolOutcome {
        if let Some(cached) = self.call_cache.get(call_identity) {
            let mut duplicate = cached.clone();
            duplicate.inserted_sticker_id = None;
            if let Some(object) = duplicate.result.as_object_mut() {
                object.insert("duplicate".to_string(), Value::Bool(true));
            }
            return duplicate;
        }

        let mut outcome = match call.name.as_str() {
            SEARCH_STICKERS_TOOL => self.search(&call.arguments),
            SEND_STICKER_TOOL => self.send(&call.arguments),
            _ => StickerToolOutcome {
                result: error_result(format!("unknown sticker tool: {}", call.name)),
                inserted_sticker_id: None,
            },
        };
        sanitize_json_markers(&mut outcome.result);
        self.call_cache
            .insert(call_identity.to_string(), outcome.clone());
        outcome
    }

    fn search(&self, arguments: &Value) -> StickerToolOutcome {
        let query = match argument_string(arguments, "query") {
            Some(value) if !value.trim().is_empty() => value.trim().to_lowercase(),
            _ => {
                return StickerToolOutcome {
                    result: error_result("query must be a non-empty string".to_string()),
                    inserted_sticker_id: None,
                };
            }
        };
        let category = argument_string(arguments, "category")
            .map(|value| value.trim().to_lowercase())
            .filter(|value| !value.is_empty());
        let query_parts: Vec<&str> = query.split_whitespace().collect();

        let mut matches: Vec<(usize, &Sticker)> = self
            .stickers
            .iter()
            .filter(|sticker| {
                category
                    .as_ref()
                    .is_none_or(|wanted| sticker.category.to_lowercase() == *wanted)
            })
            .filter_map(|sticker| {
                let score = sticker_match_score(sticker, &query_parts);
                (score > 0).then_some((score, sticker))
            })
            .collect();
        matches.sort_by(|(score_a, sticker_a), (score_b, sticker_b)| {
            score_b
                .cmp(score_a)
                .then_with(|| sticker_a.id.cmp(&sticker_b.id))
        });

        let stickers: Vec<&Sticker> = matches
            .into_iter()
            .take(MAX_SEARCH_RESULTS)
            .map(|(_, sticker)| sticker)
            .collect();
        StickerToolOutcome {
            result: json!({
                "ok": true,
                "query": query,
                "category": category,
                "count": stickers.len(),
                "stickers": stickers
            }),
            inserted_sticker_id: None,
        }
    }

    fn send(&mut self, arguments: &Value) -> StickerToolOutcome {
        let sticker_id = argument_string(arguments, "sticker_id")
            .or_else(|| argument_string(arguments, "stickerId"))
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty());
        let Some(sticker_id) = sticker_id else {
            return StickerToolOutcome {
                result: error_result("sticker_id must be a non-empty string".to_string()),
                inserted_sticker_id: None,
            };
        };
        if !valid_sticker_id(&sticker_id) {
            return StickerToolOutcome {
                result: error_result("sticker_id contains unsupported characters".to_string()),
                inserted_sticker_id: None,
            };
        }
        let Some(sticker) = self.stickers.iter().find(|item| item.id == sticker_id) else {
            return StickerToolOutcome {
                result: error_result(format!(
                    "sticker is not in the confirmed catalog: {sticker_id}"
                )),
                inserted_sticker_id: None,
            };
        };
        StickerToolOutcome {
            result: json!({
                "ok": true,
                "stickerId": sticker.id,
                "category": sticker.category,
                "description": sticker.description,
                "mimeType": sticker.mime_type
            }),
            inserted_sticker_id: Some(sticker_id),
        }
    }
}

pub fn sanitize_model_marker_text(text: &str) -> String {
    text.replace("[[sticker:", "［［sticker:")
}

pub fn sticker_token(sticker_id: &str) -> String {
    format!("[[sticker:{sticker_id}]]")
}

fn sticker_match_score(sticker: &Sticker, query_parts: &[&str]) -> usize {
    if query_parts.is_empty() {
        return 0;
    }
    let id = sticker.id.to_lowercase();
    let category = sticker.category.to_lowercase();
    let description = sticker.description.to_lowercase();
    let keywords: Vec<String> = sticker
        .keywords
        .iter()
        .map(|keyword| keyword.to_lowercase())
        .collect();
    let query = query_parts.join(" ");

    if id == query {
        return 100;
    }
    if keywords.iter().any(|keyword| keyword == &query) {
        return 90;
    }
    if category == query {
        return 80;
    }

    let haystack = format!("{} {} {} {}", id, category, description, keywords.join(" "));
    if !query_parts.iter().all(|part| haystack.contains(part)) {
        return 0;
    }

    if category.contains(&query) {
        70
    } else if keywords.iter().any(|keyword| keyword.contains(&query)) {
        60
    } else if description.contains(&query) {
        50
    } else {
        10
    }
}

fn argument_string(arguments: &Value, name: &str) -> Option<String> {
    arguments
        .get(name)
        .and_then(Value::as_str)
        .map(ToOwned::to_owned)
}

fn valid_sticker_id(sticker_id: &str) -> bool {
    (1..=128).contains(&sticker_id.len())
        && sticker_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
}

fn error_result(message: String) -> Value {
    json!({ "ok": false, "error": message })
}

fn sanitize_json_markers(value: &mut Value) {
    match value {
        Value::String(text) => *text = sanitize_model_marker_text(text),
        Value::Array(items) => {
            for item in items {
                sanitize_json_markers(item);
            }
        }
        Value::Object(object) => {
            for value in object.values_mut() {
                sanitize_json_markers(value);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn catalog() -> Vec<Sticker> {
        vec![
            Sticker {
                id: "happy-cat".into(),
                category: "开心".into(),
                keywords: vec!["猫".into(), "笑脸".into()],
                description: "一只开心鼓掌的猫".into(),
                mime_type: "image/png".into(),
            },
            Sticker {
                id: "sad-dog".into(),
                category: "难过".into(),
                keywords: vec!["狗".into(), "流泪".into()],
                description: "一只流泪的小狗".into(),
                mime_type: "image/webp".into(),
            },
        ]
    }

    #[test]
    fn searches_confirmed_metadata_and_category_keywords() {
        let mut executor = StickerToolExecutor::new(catalog());
        let result = executor.execute(
            &ChatToolCall {
                id: None,
                name: SEARCH_STICKERS_TOOL.into(),
                arguments: json!({ "query": "开心" }),
            },
            "round:0:index:0",
        );

        assert_eq!(result.result["count"], 1);
        assert_eq!(result.result["stickers"][0]["id"], "happy-cat");
        assert_eq!(result.result["stickers"][0]["mimeType"], "image/png");
        assert!(result.result["stickers"][0].get("image").is_none());
    }

    #[test]
    fn validates_and_deduplicates_sent_stickers() {
        let mut executor = StickerToolExecutor::new(catalog());
        let call = ChatToolCall {
            id: Some("call-1".into()),
            name: SEND_STICKER_TOOL.into(),
            arguments: json!({ "sticker_id": "happy-cat" }),
        };
        let first = executor.execute(&call, "id:call-1");
        assert_eq!(first.inserted_sticker_id.as_deref(), Some("happy-cat"));

        let duplicate = executor.execute(&call, "id:call-1");
        assert_eq!(duplicate.inserted_sticker_id, None);
        assert_eq!(duplicate.result["duplicate"], true);

        let missing = executor.execute(
            &ChatToolCall {
                id: Some("call-2".into()),
                name: SEND_STICKER_TOOL.into(),
                arguments: json!({ "sticker_id": "missing" }),
            },
            "id:call-2",
        );
        assert_eq!(missing.inserted_sticker_id, None);
        assert_eq!(missing.result["ok"], false);
    }

    #[test]
    fn different_calls_can_intentionally_send_the_same_sticker() {
        let mut executor = StickerToolExecutor::new(catalog());
        let first = executor.execute(
            &ChatToolCall {
                id: Some("call-1".into()),
                name: SEND_STICKER_TOOL.into(),
                arguments: json!({ "sticker_id": "happy-cat" }),
            },
            "id:call-1",
        );
        let second = executor.execute(
            &ChatToolCall {
                id: Some("call-2".into()),
                name: SEND_STICKER_TOOL.into(),
                arguments: json!({ "sticker_id": "happy-cat" }),
            },
            "id:call-2",
        );

        assert_eq!(first.inserted_sticker_id.as_deref(), Some("happy-cat"));
        assert_eq!(second.inserted_sticker_id.as_deref(), Some("happy-cat"));
    }

    #[test]
    fn tool_results_do_not_leak_marker_tokens() {
        let mut catalog = catalog();
        catalog[0].description = "一只开心鼓掌的猫 [[sticker:not-a-token]]".into();
        let mut executor = StickerToolExecutor::new(catalog);
        let search = executor.execute(
            &ChatToolCall {
                id: None,
                name: SEARCH_STICKERS_TOOL.into(),
                arguments: json!({ "query": "猫" }),
            },
            "round:0:index:0",
        );
        let sent = executor.execute(
            &ChatToolCall {
                id: None,
                name: SEND_STICKER_TOOL.into(),
                arguments: json!({ "sticker_id": "happy-cat" }),
            },
            "round:1:index:0",
        );

        assert!(!search.result.to_string().contains("[[sticker:"));
        assert!(!sent.result.to_string().contains("[[sticker:"));
        assert_eq!(
            search.result["stickers"][0]["description"],
            "一只开心鼓掌的猫 ［［sticker:not-a-token]]"
        );
    }

    #[test]
    fn model_written_markers_are_made_unparseable() {
        assert_eq!(
            sanitize_model_marker_text("before [[sticker:happy-cat]] after"),
            "before ［［sticker:happy-cat]] after"
        );
    }
}
