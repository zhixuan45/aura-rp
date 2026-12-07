use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use chrono::Utc;
use mellowlight_core_types::{
    CharacterCard, CoreError, CoreResult, WorldBook, WorldBookEntry,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::world_info::WorldInfoEntry;

const PNG_SIGNATURE: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];

#[derive(Debug, Deserialize)]
struct StV2Wrapper {
    spec: Option<String>,
    data: Option<StCardData>,
    #[serde(flatten)]
    flat: StCardData,
}

#[derive(Debug, Default, Deserialize)]
struct StCardData {
    #[serde(default)]
    name: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    personality: String,
    #[serde(default)]
    scenario: String,
    #[serde(default)]
    first_mes: String,
    #[serde(default)]
    system_prompt: String,
    #[serde(default)]
    creator_notes: String,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default, alias = "characterBook")]
    character_book: Option<StCharacterBook>,
}

#[derive(Debug, Default, Deserialize)]
struct StCharacterBook {
    #[serde(default)]
    name: String,
    #[serde(default)]
    entries: Vec<StBookEntry>,
}

#[derive(Debug, Default, Deserialize)]
struct StBookEntry {
    #[serde(default)]
    id: Option<serde_json::Value>,
    #[serde(default)]
    keys: Vec<String>,
    #[serde(default, alias = "secondaryKeys")]
    secondary_keys: Vec<String>,
    #[serde(default)]
    content: String,
    #[serde(default)]
    enabled: Option<bool>,
    #[serde(default)]
    comment: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    case_sensitive: Option<bool>,
    #[serde(default)]
    insertion_order: Option<i32>,
    #[serde(default)]
    priority: Option<i32>,
    #[serde(default, alias = "useRegex")]
    use_regex: Option<bool>,
    #[serde(default)]
    selective: Option<bool>,
    #[serde(default)]
    constant: Option<bool>,
    #[serde(default)]
    extensions: StBookEntryExtensions,
}

#[derive(Debug, Default, Deserialize)]
struct StBookEntryExtensions {
    #[serde(default)]
    case_sensitive: Option<bool>,
    #[serde(default, alias = "useRegex")]
    use_regex: Option<bool>,
    #[serde(default)]
    constant: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ParsedStV2Card {
    pub card: CharacterCard,
    pub world_book: Option<WorldBook>,
}

pub fn parse_st_v2_json(json_str: &str) -> CoreResult<CharacterCard> {
    Ok(parse_st_v2_with_world_book(json_str)?.card)
}

pub fn parse_st_v2_with_world_info(
    json_str: &str,
) -> CoreResult<(CharacterCard, Vec<WorldInfoEntry>)> {
    let parsed = parse_st_v2_with_world_book(json_str)?;
    let entries = parsed
        .world_book
        .as_ref()
        .map(world_info_entries_from_book)
        .unwrap_or_default();
    Ok((parsed.card, entries))
}

pub fn parse_st_v2_with_world_book(json_str: &str) -> CoreResult<ParsedStV2Card> {
    let wrapper: StV2Wrapper = serde_json::from_str(json_str)?;
    let data = if wrapper.spec.as_deref() == Some("chara_card_v2") {
        wrapper.data.unwrap_or(wrapper.flat)
    } else if let Some(d) = wrapper.data {
        d
    } else {
        wrapper.flat
    };

    if data.name.trim().is_empty() {
        return Err(CoreError::InvalidInput(
            "SillyTavern card missing character name".to_string(),
        ));
    }

    let mut prompt_sections = Vec::new();
    if !data.system_prompt.trim().is_empty() {
        prompt_sections.push(data.system_prompt.trim().to_string());
    }
    if !data.description.trim().is_empty() {
        prompt_sections.push(format!("Description: {}", data.description.trim()));
    }
    if !data.personality.trim().is_empty() {
        prompt_sections.push(format!("Personality: {}", data.personality.trim()));
    }
    if !data.scenario.trim().is_empty() {
        prompt_sections.push(format!("Scenario: {}", data.scenario.trim()));
    }

    let character_name = data.name.trim().to_string();
    let mut world_info_ids = Vec::new();
    let world_book = data.character_book.map(|book| {
        let book_id = Uuid::new_v4().to_string();
        let title = if book.name.trim().is_empty() {
            format!("{character_name} 的世界书")
        } else {
            book.name.trim().to_string()
        };
        let entries = book
            .entries
            .into_iter()
            .enumerate()
            .map(|(index, entry)| {
                let entry_id = entry
                    .id
                    .as_ref()
                    .and_then(serde_json::Value::as_str)
                    .map(str::trim)
                    .filter(|id| !id.is_empty())
                    .map(ToString::to_string)
                    .or_else(|| {
                        entry
                            .id
                            .as_ref()
                            .filter(|value| !value.is_null())
                            .map(ToString::to_string)
                    })
                    .unwrap_or_else(|| format!("entry-{}", index + 1));
                let is_constant = entry.constant.or(entry.extensions.constant).unwrap_or(false);
                let keys = if is_constant {
                    vec![r"/[\s\S]*/".to_string()]
                } else {
                    entry.keys
                };
                let secondary_keys = if is_constant || entry.selective == Some(false) {
                    Vec::new()
                } else {
                    entry.secondary_keys
                };

                WorldBookEntry {
                    id: entry_id,
                    title: entry
                        .comment
                        .filter(|value| !value.trim().is_empty())
                        .or_else(|| entry.name.filter(|value| !value.trim().is_empty()))
                        .unwrap_or_else(|| format!("词条 {}", index + 1)),
                    keys,
                    content: entry.content,
                    enabled: entry.enabled.unwrap_or(true),
                    secondary_keys: (!secondary_keys.is_empty()).then_some(secondary_keys),
                    use_regex: Some(
                        is_constant
                            || entry
                                .use_regex
                                .or(entry.extensions.use_regex)
                                .unwrap_or(false),
                    ),
                    priority: entry.priority.or(entry.insertion_order),
                    case_sensitive: entry
                        .case_sensitive
                        .or(entry.extensions.case_sensitive),
                }
            })
            .collect::<Vec<_>>();

        world_info_ids.push(book_id.clone());
        WorldBook {
            id: book_id,
            title,
            entries,
        }
    });

    let now = Utc::now().timestamp_millis();
    let tagline = if !data.creator_notes.trim().is_empty() {
        data.creator_notes
            .lines()
            .next()
            .unwrap_or("")
            .trim()
            .chars()
            .take(80)
            .collect()
    } else {
        data.personality
            .lines()
            .next()
            .unwrap_or("")
            .trim()
            .chars()
            .take(80)
            .collect()
    };

    let card = CharacterCard {
        id: Uuid::new_v4().to_string(),
        name: character_name,
        avatar: String::new(),
        tagline,
        system_prompt: prompt_sections.join("\n\n"),
        low_tier_prompt: String::new(),
        first_message: data.first_mes,
        appearance_tags: data.tags,
        reference_images: Vec::new(),
        world_info_ids,
        user_persona_name: String::new(),
        user_persona: String::new(),
        created_at: now,
        updated_at: now,
    };

    Ok(ParsedStV2Card { card, world_book })
}

pub fn world_info_entries_from_book(book: &WorldBook) -> Vec<WorldInfoEntry> {
    book.entries
        .iter()
        .map(|entry| WorldInfoEntry {
            id: entry.id.clone(),
            keys: entry.keys.clone(),
            secondary_keys: entry.secondary_keys.clone().unwrap_or_default(),
            content: entry.content.clone(),
            is_regex: entry.use_regex.unwrap_or(false),
            case_sensitive: entry.case_sensitive.unwrap_or(false),
            priority: entry.priority.unwrap_or(0),
            enabled: entry.enabled,
        })
        .collect()
}

pub fn parse_st_v2_png_with_world_book(png_bytes: &[u8]) -> CoreResult<ParsedStV2Card> {
    parse_st_v2_png_import(png_bytes)
}

pub fn parse_st_v2_png(png_bytes: &[u8]) -> CoreResult<CharacterCard> {
    Ok(parse_st_v2_png_import(png_bytes)?.card)
}

fn parse_st_v2_png_import(png_bytes: &[u8]) -> CoreResult<ParsedStV2Card> {
    if png_bytes.len() < PNG_SIGNATURE.len() || png_bytes[..8] != PNG_SIGNATURE {
        return Err(CoreError::InvalidInput("invalid PNG header".to_string()));
    }

    let mut offset = 8_usize;
    while offset + 8 <= png_bytes.len() {
        let len_bytes: [u8; 4] = png_bytes[offset..offset + 4]
            .try_into()
            .map_err(|_| CoreError::InvalidInput("truncated PNG chunk length".into()))?;
        let chunk_len = u32::from_be_bytes(len_bytes) as usize;
        let chunk_type = &png_bytes[offset + 4..offset + 8];
        let data_start = offset + 8;
        let data_end = data_start
            .checked_add(chunk_len)
            .ok_or_else(|| CoreError::InvalidInput("PNG chunk length overflow".into()))?;
        let crc_end = data_end
            .checked_add(4)
            .ok_or_else(|| CoreError::InvalidInput("PNG chunk CRC overflow".into()))?;

        if crc_end > png_bytes.len() {
            return Err(CoreError::InvalidInput("truncated PNG chunk data".into()));
        }

        if chunk_type == b"tEXt" {
            let data = &png_bytes[data_start..data_end];
            if let Some(nul_pos) = data.iter().position(|&b| b == 0) {
                let keyword = std::str::from_utf8(&data[..nul_pos]).unwrap_or("");
                if keyword.eq_ignore_ascii_case("chara") {
                    let encoded = std::str::from_utf8(&data[nul_pos + 1..])
                        .map_err(|e| CoreError::InvalidInput(e.to_string()))?
                        .trim();
                    let decoded = STANDARD
                        .decode(encoded)
                        .map_err(|e| CoreError::InvalidInput(format!("invalid base64: {e}")))?;
                    let json_str = String::from_utf8(decoded)
                        .map_err(|e| CoreError::InvalidInput(format!("invalid UTF-8: {e}")))?;
                    return parse_st_v2_with_world_book(&json_str);
                }
            }
        }

        if chunk_type == b"IEND" {
            break;
        }
        offset = crc_end;
    }

    Err(CoreError::NotFound(
        "PNG does not contain a 'chara' tEXt chunk".to_string(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world_info::WorldInfoMatcher;

    #[test]
    fn st_v2_import_preserves_character_book_matching_fields() {
        let json = r#"{
            "spec": "chara_card_v2",
            "data": {
                "name": "Archivist",
                "character_book": {
                    "name": "Archive Lore",
                    "entries": [
                        {
                            "id": 1,
                            "comment": "Restricted stacks",
                            "keys": ["archive"],
                            "secondary_keys": ["seal"],
                            "content": "Only archivists may enter.",
                            "enabled": true,
                            "use_regex": true,
                            "selective": true,
                            "case_sensitive": true,
                            "priority": 12
                        },
                        {
                            "id": "always",
                            "keys": ["ignored"],
                            "content": "Always available lore.",
                            "constant": true
                        },
                        {
                            "id": 3,
                            "keys": [],
                            "content": "Not unconditional.",
                            "enabled": true
                        }
                    ]
                }
            }
        }"#;

        let parsed = parse_st_v2_with_world_book(json).unwrap();
        let book = parsed.world_book.unwrap();
        assert_eq!(parsed.card.world_info_ids, vec![book.id.clone()]);
        assert_eq!(book.title, "Archive Lore");
        assert_eq!(book.entries.len(), 3);
        assert_eq!(book.entries[0].secondary_keys, Some(vec!["seal".into()]));
        assert_eq!(book.entries[0].use_regex, Some(true));
        assert_eq!(book.entries[0].priority, Some(12));
        assert_eq!(book.entries[0].case_sensitive, Some(true));
        assert_eq!(book.entries[1].keys, vec![r"/[\s\S]*/"]);
        assert_eq!(book.entries[1].use_regex, Some(true));
        assert!(book.entries[2].keys.is_empty());

        let entries = world_info_entries_from_book(&book);
        let triggered = WorldInfoMatcher::collect_triggered(&entries, "unrelated text");
        assert!(triggered.iter().any(|entry| entry.id == "always"));
        assert!(!triggered.iter().any(|entry| entry.id == "3"));
    }
}
