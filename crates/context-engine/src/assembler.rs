use std::collections::HashSet;

use mellowlight_core_types::{
    CacheActivityMode, CharacterCard, ChatMessage, ChatRequest, MemoryEntry, MemoryTier, Message,
};

use crate::memory::MemoryRetriever;
use crate::world_info::{WorldInfoEntry, WorldInfoMatcher};

pub const DEFAULT_COLD_RECENT_MESSAGES: usize = 8;
pub const DEFAULT_WARM_EPOCH_MIN: usize = 12;
pub const DEFAULT_WARM_EPOCH_MAX: usize = 22;
pub const DEFAULT_DYNAMIC_MEMORY_TOP_K: usize = 4;
pub const DEFAULT_DYNAMIC_MEMORY_MAX_TOKENS: u32 = 600;

#[derive(Debug, Clone)]
pub struct ContextAssembler {
    pub max_recent_messages: usize,
    pub cold_recent_messages: usize,
    pub warm_epoch_min: usize,
    pub warm_epoch_max: usize,
    pub dynamic_memory_top_k: usize,
    pub dynamic_memory_max_tokens: u32,
}

impl Default for ContextAssembler {
    fn default() -> Self {
        Self {
            max_recent_messages: DEFAULT_WARM_EPOCH_MAX,
            cold_recent_messages: DEFAULT_COLD_RECENT_MESSAGES,
            warm_epoch_min: DEFAULT_WARM_EPOCH_MIN,
            warm_epoch_max: DEFAULT_WARM_EPOCH_MAX,
            dynamic_memory_top_k: DEFAULT_DYNAMIC_MEMORY_TOP_K,
            dynamic_memory_max_tokens: DEFAULT_DYNAMIC_MEMORY_MAX_TOKENS,
        }
    }
}

impl ContextAssembler {
    pub fn new(max_recent_messages: usize) -> Self {
        Self {
            max_recent_messages,
            cold_recent_messages: max_recent_messages.min(DEFAULT_COLD_RECENT_MESSAGES),
            warm_epoch_min: max_recent_messages.min(DEFAULT_WARM_EPOCH_MIN),
            warm_epoch_max: max_recent_messages,
            dynamic_memory_top_k: DEFAULT_DYNAMIC_MEMORY_TOP_K,
            dynamic_memory_max_tokens: DEFAULT_DYNAMIC_MEMORY_MAX_TOKENS,
        }
    }

    pub fn with_windows(
        cold_recent_messages: usize,
        warm_epoch_min: usize,
        warm_epoch_max: usize,
    ) -> Self {
        let warm_epoch_max = warm_epoch_max.max(warm_epoch_min);
        Self {
            max_recent_messages: warm_epoch_max,
            cold_recent_messages,
            warm_epoch_min,
            warm_epoch_max,
            dynamic_memory_top_k: DEFAULT_DYNAMIC_MEMORY_TOP_K,
            dynamic_memory_max_tokens: DEFAULT_DYNAMIC_MEMORY_MAX_TOKENS,
        }
    }

    pub fn compute_window_start(&self, total_messages: usize, cache_mode: CacheActivityMode) -> usize {
        match cache_mode {
            CacheActivityMode::Cold => total_messages.saturating_sub(self.cold_recent_messages),
            CacheActivityMode::Warm => {
                if self.warm_epoch_max == 0 {
                    return total_messages;
                }
                let max_w = self.warm_epoch_max;
                let min_w = self.warm_epoch_min.min(max_w);
                if total_messages <= max_w {
                    0
                } else {
                    // Advance window start in discrete chunks so `messages[0]` remains pinned
                    // across consecutive Warm turns until batch compaction catches up.
                    let stride = (max_w - min_w).max(1);
                    let overflow = total_messages - max_w;
                    let epochs = overflow.div_ceil(stride);
                    (epochs * stride).min(total_messages)
                }
            }
        }
    }

    pub fn assemble_parts(
        &self,
        card: &CharacterCard,
        long_term_summary: Option<&str>,
        memories: &[MemoryEntry],
        world_info: &[WorldInfoEntry],
        history: &[Message],
        cache_mode: CacheActivityMode,
    ) -> (String, Option<String>, Vec<ChatMessage>) {
        self.assemble_parts_with_persona(
            card,
            None,
            long_term_summary,
            memories,
            world_info,
            history,
            cache_mode,
        )
    }

    pub fn assemble_parts_with_persona(
        &self,
        card: &CharacterCard,
        user_persona_override: Option<(&str, &str)>,
        long_term_summary: Option<&str>,
        memories: &[MemoryEntry],
        world_info: &[WorldInfoEntry],
        history: &[Message],
        cache_mode: CacheActivityMode,
    ) -> (String, Option<String>, Vec<ChatMessage>) {
        let all_non_empty: Vec<ChatMessage> = history
            .iter()
            .filter_map(|msg| {
                let content = msg
                    .branches
                    .get(msg.active_branch)
                    .or_else(|| msg.branches.first())
                    .map(|b| b.content.clone())
                    .unwrap_or_default();
                if content.is_empty() {
                    None
                } else {
                    Some(ChatMessage {
                        role: msg.role,
                        content,
                    })
                }
            })
            .collect();

        let window_start = self.compute_window_start(all_non_empty.len(), cache_mode);
        let chat_messages = all_non_empty[window_start..].to_vec();

        let mut scan_corpus = String::new();
        for msg in &chat_messages {
            scan_corpus.push_str(&msg.content);
            scan_corpus.push('\n');
        }

        // Static prefix ONLY: persona + user persona + appearance tags + pinned_core long-term memories
        // + optional explicit summary + immutable short-term snapshots.
        let (override_name, override_persona) = user_persona_override.unwrap_or(("", ""));
        let effective_user_name = if !override_name.trim().is_empty() {
            override_name.trim()
        } else {
            card.user_persona_name.trim()
        };
        let effective_user_persona = if !override_persona.trim().is_empty() {
            override_persona.trim()
        } else {
            card.user_persona.trim()
        };

        let mut system_parts = Vec::new();
        if !card.system_prompt.trim().is_empty() {
            let mut prompt = card.system_prompt.trim().to_string();
            if !effective_user_name.is_empty() {
                prompt = prompt.replace("{{user}}", effective_user_name);
            }
            system_parts.push(prompt);
        }
        if !effective_user_name.is_empty() || !effective_user_persona.is_empty() {
            let mut user_lines = Vec::new();
            if !effective_user_name.is_empty() {
                user_lines.push(format!("Name: {effective_user_name}"));
            }
            if !effective_user_persona.is_empty() {
                user_lines.push(effective_user_persona.to_string());
            }
            system_parts.push(format!("[User Persona]\n{}", user_lines.join("\n")));
        }
        if !card.appearance_tags.is_empty() {
            system_parts.push(format!(
                "[Character Visual Tags]: {}",
                card.appearance_tags.join(", ")
            ));
        }

        let mut pinned_core_long_term: Vec<&MemoryEntry> = memories
            .iter()
            .filter(|m| m.tier == MemoryTier::LongTerm && m.pinned_core && !m.content.trim().is_empty())
            .collect();
        pinned_core_long_term.sort_by(|a, b| {
            a.created_at
                .cmp(&b.created_at)
                .then_with(|| a.id.cmp(&b.id))
        });
        if !pinned_core_long_term.is_empty() {
            let lines: Vec<String> = pinned_core_long_term
                .iter()
                .map(|m| format!("- [{}] {}", m.title.trim(), m.content.trim()))
                .collect();
            system_parts.push(format!("[Core Long-Term Memories]\n{}", lines.join("\n")));
        }

        if let Some(summary) = long_term_summary.map(str::trim).filter(|s| !s.is_empty()) {
            system_parts.push(format!("[Long-Term Memory Summary]\n{summary}"));
        }

        let mut short_term_snapshots: Vec<&MemoryEntry> = memories
            .iter()
            .filter(|m| m.tier == MemoryTier::ShortTerm && !m.content.trim().is_empty())
            .collect();
        short_term_snapshots.sort_by(|a, b| {
            a.source_start_ts
                .cmp(&b.source_start_ts)
                .then_with(|| a.created_at.cmp(&b.created_at))
                .then_with(|| a.id.cmp(&b.id))
        });

        let st_start = match cache_mode {
            CacheActivityMode::Cold => short_term_snapshots.len().saturating_sub(6),
            CacheActivityMode::Warm => {
                if short_term_snapshots.len() <= 16 {
                    0
                } else {
                    let overflow = short_term_snapshots.len() - 16;
                    overflow.div_ceil(8) * 8
                }
            }
        };
        let active_short_term = &short_term_snapshots[st_start..];
        let mut included_in_system_ids: HashSet<&str> = pinned_core_long_term
            .iter()
            .map(|m| m.id.as_str())
            .collect();
        if !active_short_term.is_empty() {
            let lines: Vec<String> = active_short_term
                .iter()
                .map(|m| {
                    included_in_system_ids.insert(m.id.as_str());
                    format!("- [{}] {}", m.title.trim(), m.content.trim())
                })
                .collect();
            system_parts.push(format!("[Short-Term Memory Snapshots]\n{}", lines.join("\n")));
        }

        // Dynamic context ONLY (never inside system_prompt): on-demand recalled memories + triggered WorldInfo.
        let mut dynamic_parts = Vec::new();
        let recall_query: String = chat_messages
            .iter()
            .rev()
            .take(4)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .map(|m| m.content.as_str())
            .collect::<Vec<_>>()
            .join("\n");

        let recall_pool: Vec<MemoryEntry> = memories
            .iter()
            .filter(|m| !included_in_system_ids.contains(m.id.as_str()))
            .cloned()
            .collect();
        let recalled = MemoryRetriever::retrieve(
            &recall_pool,
            &recall_query,
            self.dynamic_memory_top_k,
            self.dynamic_memory_max_tokens,
        );
        if !recalled.is_empty() {
            let lines: Vec<String> = recalled
                .iter()
                .map(|m| format!("- [{}] {}", m.title.trim(), m.content.trim()))
                .collect();
            dynamic_parts.push(format!("[Recalled Memories]\n{}", lines.join("\n")));
        }

        let triggered = WorldInfoMatcher::collect_triggered(world_info, &scan_corpus);
        if !triggered.is_empty() {
            let wi_block: Vec<&str> = triggered.iter().map(|e| e.content.as_str()).collect();
            dynamic_parts.push(format!("[World Info]\n{}", wi_block.join("\n")));
        }

        let dynamic_context = if dynamic_parts.is_empty() {
            None
        } else {
            Some(dynamic_parts.join("\n\n"))
        };

        (system_parts.join("\n\n"), dynamic_context, chat_messages)
    }

    pub fn assemble_messages(
        &self,
        card: &CharacterCard,
        long_term_summary: Option<&str>,
        world_info: &[WorldInfoEntry],
        history: &[Message],
    ) -> (String, Vec<ChatMessage>) {
        let (system_prompt, _, chat_messages) = self.assemble_parts(
            card,
            long_term_summary,
            &[],
            world_info,
            history,
            CacheActivityMode::Cold,
        );
        (system_prompt, chat_messages)
    }

    pub fn assemble_with_memory(
        &self,
        session_id: impl Into<String>,
        card: &CharacterCard,
        long_term_summary: Option<&str>,
        memories: &[MemoryEntry],
        world_info: &[WorldInfoEntry],
        history: &[Message],
        temperature: Option<f32>,
        max_tokens: Option<u32>,
        cache_mode: CacheActivityMode,
    ) -> ChatRequest {
        self.assemble_with_memory_and_persona(
            session_id,
            card,
            None,
            long_term_summary,
            memories,
            world_info,
            history,
            temperature,
            max_tokens,
            cache_mode,
        )
    }

    pub fn assemble_with_memory_and_persona(
        &self,
        session_id: impl Into<String>,
        card: &CharacterCard,
        user_persona_override: Option<(&str, &str)>,
        long_term_summary: Option<&str>,
        memories: &[MemoryEntry],
        world_info: &[WorldInfoEntry],
        history: &[Message],
        temperature: Option<f32>,
        max_tokens: Option<u32>,
        cache_mode: CacheActivityMode,
    ) -> ChatRequest {
        let (system_prompt, dynamic_context, messages) = self.assemble_parts_with_persona(
            card,
            user_persona_override,
            long_term_summary,
            memories,
            world_info,
            history,
            cache_mode,
        );
        ChatRequest {
            session_id: session_id.into(),
            system_prompt,
            dynamic_context,
            messages,
            temperature,
            max_tokens,
            cache_mode,
        }
    }

    pub fn assemble(
        &self,
        session_id: impl Into<String>,
        card: &CharacterCard,
        long_term_summary: Option<&str>,
        world_info: &[WorldInfoEntry],
        history: &[Message],
        temperature: Option<f32>,
        max_tokens: Option<u32>,
    ) -> ChatRequest {
        self.assemble_with_memory(
            session_id,
            card,
            long_term_summary,
            &[],
            world_info,
            history,
            temperature,
            max_tokens,
            CacheActivityMode::Cold,
        )
    }
}

#[cfg(test)]
mod tests {
    use mellowlight_core_types::{MessageBranch, MessageRole};
    use base64::engine::general_purpose::STANDARD;
    use base64::Engine;

    use super::*;
    use crate::memory::estimate_tokens;
    use crate::st_v2::{parse_st_v2_json, parse_st_v2_png};

    fn make_png_with_chara(json: &str) -> Vec<u8> {
        let mut bytes = vec![137, 80, 78, 71, 13, 10, 26, 10];
        let mut chunk_data = b"chara\0".to_vec();
        chunk_data.extend_from_slice(STANDARD.encode(json.as_bytes()).as_bytes());
        let len = (chunk_data.len() as u32).to_be_bytes();
        bytes.extend_from_slice(&len);
        bytes.extend_from_slice(b"tEXt");
        bytes.extend_from_slice(&chunk_data);
        bytes.extend_from_slice(&[0, 0, 0, 0]); // dummy CRC (parser checks bounds)

        bytes.extend_from_slice(&0_u32.to_be_bytes());
        bytes.extend_from_slice(b"IEND");
        bytes.extend_from_slice(&[0, 0, 0, 0]);
        bytes
    }

    fn make_card() -> CharacterCard {
        CharacterCard {
            id: "c1".into(),
            name: "Luna".into(),
            avatar: "".into(),
            tagline: "".into(),
            system_prompt: "You are Luna.".into(),
            low_tier_prompt: "".into(),
            first_message: "Hi".into(),
            appearance_tags: vec!["silver hair".into()],
            reference_images: vec![],
            world_info_ids: vec![],
            user_persona_name: "".into(),
            user_persona: "".into(),
            created_at: 0,
            updated_at: 0,
        }
    }

    fn make_history(count: usize) -> Vec<Message> {
        (0..count)
            .map(|i| Message {
                id: format!("m{i}"),
                session_id: "s1".into(),
                role: if i % 2 == 0 {
                    MessageRole::User
                } else {
                    MessageRole::Assistant
                },
                branches: vec![MessageBranch {
                    id: format!("b{i}"),
                    content: format!("Turn {i}"),
                    media_attachments: vec![],
                    model_used: None,
                    token_usage: None,
                    created_at: i as i64,
                }],
                active_branch: 0,
                created_at: i as i64,
            })
            .collect()
    }

    #[test]
    fn extracts_st_v2_card_from_png_and_json() {
        let json = r#"{
            "spec": "chara_card_v2",
            "spec_version": "2.0",
            "data": {
                "name": "Seraphina",
                "description": "A clockwork alchemist.",
                "personality": "Curious and warm",
                "first_mes": "The gears are humming tonight.",
                "system_prompt": "Stay atmospheric.",
                "tags": ["brass goggles", "auburn hair"]
            }
        }"#;

        let card_from_json = parse_st_v2_json(json).unwrap();
        assert_eq!(card_from_json.name, "Seraphina");
        assert!(card_from_json.system_prompt.contains("Stay atmospheric."));
        assert_eq!(
            card_from_json.appearance_tags,
            vec!["brass goggles", "auburn hair"]
        );

        let png = make_png_with_chara(json);
        let card_from_png = parse_st_v2_png(&png).unwrap();
        assert_eq!(card_from_png.name, "Seraphina");
        assert_eq!(
            card_from_png.first_message,
            "The gears are humming tonight."
        );
    }

    #[test]
    fn world_info_matcher_supports_regex_and_keywords() {
        let entries = vec![
            WorldInfoEntry {
                id: "1".into(),
                keys: vec![r"/\bclocktower\b/i".into()],
                secondary_keys: vec![],
                content: "The Grand Clocktower tolls at midnight.".into(),
                is_regex: false,
                case_sensitive: false,
                priority: 10,
                enabled: true,
            },
            WorldInfoEntry {
                id: "2".into(),
                keys: vec!["aetherium".into()],
                secondary_keys: vec!["crystal".into()],
                content: "Aetherium crystals power the city.".into(),
                is_regex: false,
                case_sensitive: false,
                priority: 20,
                enabled: true,
            },
            WorldInfoEntry {
                id: "3".into(),
                keys: vec![r"airship\s+\d+".into()],
                secondary_keys: vec![],
                content: "Airship docks are on sector 7.".into(),
                is_regex: true,
                case_sensitive: false,
                priority: 5,
                enabled: true,
            },
        ];

        let hit = WorldInfoMatcher::collect_triggered(
            &entries,
            "We met beneath the Clocktower as airship 42 arrived.",
        );
        let ids: Vec<&str> = hit.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(ids, vec!["1", "3"]);

        let hit_secondary = WorldInfoMatcher::collect_triggered(
            &entries,
            "She held a glowing aetherium crystal.",
        );
        assert_eq!(hit_secondary.len(), 1);
        assert_eq!(hit_secondary[0].id, "2");
    }

    #[test]
    fn context_assembler_places_world_info_and_recalled_memories_in_dynamic_context() {
        let card = make_card();
        let mut history = make_history(5);
        history[4].branches[0].content = "Let's visit the observatory and check the pocket watch.".into();

        let wi = vec![WorldInfoEntry {
            id: "obs".into(),
            keys: vec!["observatory".into()],
            secondary_keys: vec![],
            content: "The observatory dome opens to the northern sky.".into(),
            is_regex: false,
            case_sensitive: false,
            priority: 1,
            enabled: true,
        }];

        let memories = vec![
            MemoryEntry {
                id: "core-1".into(),
                session_id: "s1".into(),
                character_id: "c1".into(),
                tier: MemoryTier::LongTerm,
                title: "Identity".into(),
                keywords: vec!["Luna".into()],
                content: "Luna is the keeper of the northern observatory.".into(),
                importance: 95,
                pinned_core: true,
                source_start_ts: 1,
                source_end_ts: 1,
                token_estimate: 14,
                created_at: 1,
                updated_at: 1,
            },
            MemoryEntry {
                id: "st-1".into(),
                session_id: "s1".into(),
                character_id: "c1".into(),
                tier: MemoryTier::ShortTerm,
                title: "Tea Break".into(),
                keywords: vec!["tea".into()],
                content: "Luna brewed chamomile tea before dusk.".into(),
                importance: 55,
                pinned_core: false,
                source_start_ts: 10,
                source_end_ts: 20,
                token_estimate: 12,
                created_at: 20,
                updated_at: 20,
            },
            MemoryEntry {
                id: "lt-recall".into(),
                session_id: "s1".into(),
                character_id: "c1".into(),
                tier: MemoryTier::LongTerm,
                title: "Pocket Watch".into(),
                keywords: vec!["pocket watch".into()],
                content: "The silver pocket watch unlocks the observatory brass telescope.".into(),
                importance: 82,
                pinned_core: false,
                source_start_ts: 2,
                source_end_ts: 3,
                token_estimate: estimate_tokens("The silver pocket watch unlocks the observatory brass telescope."),
                created_at: 3,
                updated_at: 3,
            },
        ];

        let assembler = ContextAssembler::new(2);
        let req = assembler.assemble_with_memory(
            "s1",
            &card,
            Some("Earlier, Luna found an old star chart."),
            &memories,
            &wi,
            &history,
            Some(0.7),
            Some(1024),
            CacheActivityMode::Cold,
        );

        assert_eq!(req.cache_mode, CacheActivityMode::Cold);
        assert_eq!(req.messages.len(), 2);
        assert_eq!(req.messages[0].content, "Turn 3");
        assert!(req.messages[1].content.contains("observatory"));

        // Static prefix only in system_prompt
        assert!(req.system_prompt.contains("You are Luna."));
        assert!(req.system_prompt.contains("[Character Visual Tags]: silver hair"));
        assert!(req.system_prompt.contains("[Core Long-Term Memories]"));
        assert!(req.system_prompt.contains("keeper of the northern observatory"));
        assert!(req.system_prompt.contains("[Long-Term Memory Summary]"));
        assert!(req.system_prompt.contains("old star chart"));
        assert!(req.system_prompt.contains("[Short-Term Memory Snapshots]"));
        assert!(req.system_prompt.contains("chamomile tea"));

        // Dynamic recalled memories & WorldInfo MUST NOT pollute system_prompt
        assert!(!req.system_prompt.contains("[World Info]"));
        assert!(!req.system_prompt.contains("[Recalled Memories]"));
        assert!(!req.system_prompt.contains("brass telescope"));

        let dyn_ctx = req.dynamic_context.expect("dynamic_context should be Some");
        assert!(dyn_ctx.contains("[Recalled Memories]"));
        assert!(dyn_ctx.contains("brass telescope"));
        assert!(dyn_ctx.contains("[World Info]"));
        assert!(dyn_ctx.contains("northern sky"));
    }

    #[test]
    fn cold_window_is_lean_and_warm_epoch_pins_messages_zero() {
        let card = make_card();
        let assembler = ContextAssembler::default();

        // Cold mode: 25 turns -> lean window of 8 recent messages (Turn 17..25)
        let hist_25 = make_history(25);
        let cold_req = assembler.assemble_with_memory(
            "s1",
            &card,
            None,
            &[],
            &[],
            &hist_25,
            None,
            None,
            CacheActivityMode::Cold,
        );
        assert_eq!(cold_req.messages.len(), 8);
        assert_eq!(cold_req.messages[0].content, "Turn 17");
        assert_eq!(cold_req.cache_mode, CacheActivityMode::Cold);

        // Warm mode: turns 23..=32 keep messages[0] pinned at Turn 10 (epoch stride = 10)
        let hist_23 = make_history(23);
        let warm_23 = assembler.assemble_with_memory(
            "s1",
            &card,
            None,
            &[],
            &[],
            &hist_23,
            None,
            None,
            CacheActivityMode::Warm,
        );
        assert_eq!(warm_23.messages.len(), 13);
        assert_eq!(warm_23.messages[0].content, "Turn 10");
        assert_eq!(warm_23.cache_mode, CacheActivityMode::Warm);

        let hist_32 = make_history(32);
        let warm_32 = assembler.assemble_with_memory(
            "s1",
            &card,
            None,
            &[],
            &[],
            &hist_32,
            None,
            None,
            CacheActivityMode::Warm,
        );
        assert_eq!(warm_32.messages.len(), 22);
        assert_eq!(warm_32.messages[0].content, "Turn 10");
        assert_eq!(warm_32.system_prompt, warm_23.system_prompt);

        // Turn 33 advances epoch to Turn 20
        let hist_33 = make_history(33);
        let warm_33 = assembler.assemble_with_memory(
            "s1",
            &card,
            None,
            &[],
            &[],
            &hist_33,
            None,
            None,
            CacheActivityMode::Warm,
        );
        assert_eq!(warm_33.messages.len(), 13);
        assert_eq!(warm_33.messages[0].content, "Turn 20");
    }
}
