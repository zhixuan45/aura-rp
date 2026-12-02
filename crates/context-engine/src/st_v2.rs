use mellowlight_core_types::{CharacterCard, CoreError, CoreResult};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use chrono::Utc;
use serde::Deserialize;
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
    #[serde(default)]
    character_book: Option<StCharacterBook>,
}

#[derive(Debug, Default, Deserialize)]
struct StCharacterBook {
    #[serde(default)]
    entries: Vec<StBookEntry>,
}

#[derive(Debug, Default, Deserialize)]
struct StBookEntry {
    #[serde(default)]
    id: Option<serde_json::Value>,
    #[serde(default)]
    keys: Vec<String>,
    #[serde(default)]
    secondary_keys: Vec<String>,
    #[serde(default)]
    content: String,
    #[serde(default)]
    enabled: Option<bool>,
    #[serde(default)]
    case_sensitive: Option<bool>,
    #[serde(default)]
    insertion_order: Option<i32>,
    #[serde(default)]
    priority: Option<i32>,
}

pub fn parse_st_v2_json(json_str: &str) -> CoreResult<CharacterCard> {
    let (card, _) = parse_st_v2_with_world_info(json_str)?;
    Ok(card)
}

pub fn parse_st_v2_with_world_info(
    json_str: &str,
) -> CoreResult<(CharacterCard, Vec<WorldInfoEntry>)> {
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

    let mut world_entries = Vec::new();
    let mut world_info_ids = Vec::new();
    if let Some(book) = data.character_book {
        for (idx, entry) in book.entries.into_iter().enumerate() {
            let entry_id = entry
                .id
                .map(|v| v.to_string().trim_matches('"').to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| format!("wi-{idx}"));
            world_info_ids.push(entry_id.clone());
            world_entries.push(WorldInfoEntry {
                id: entry_id,
                keys: entry.keys,
                secondary_keys: entry.secondary_keys,
                content: entry.content,
                is_regex: false,
                case_sensitive: entry.case_sensitive.unwrap_or(false),
                priority: entry.priority.or(entry.insertion_order).unwrap_or(0),
                enabled: entry.enabled.unwrap_or(true),
            });
        }
    }

    let now = Utc::now().timestamp();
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
        name: data.name.trim().to_string(),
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

    Ok((card, world_entries))
}

pub fn parse_st_v2_png(png_bytes: &[u8]) -> CoreResult<CharacterCard> {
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
                    return parse_st_v2_json(&json_str);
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
