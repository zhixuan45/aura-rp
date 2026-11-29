use regex::{Regex, RegexBuilder};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WorldInfoEntry {
    pub id: String,
    pub keys: Vec<String>,
    pub secondary_keys: Vec<String>,
    pub content: String,
    pub is_regex: bool,
    pub case_sensitive: bool,
    pub priority: i32,
    pub enabled: bool,
}

pub struct WorldInfoMatcher;

impl WorldInfoMatcher {
    pub fn collect_triggered<'a>(
        entries: &'a [WorldInfoEntry],
        recent_text: &str,
    ) -> Vec<&'a WorldInfoEntry> {
        let mut matched: Vec<&'a WorldInfoEntry> = entries
            .iter()
            .filter(|entry| entry.enabled && Self::entry_matches(entry, recent_text))
            .collect();

        matched.sort_by(|a, b| b.priority.cmp(&a.priority).then_with(|| a.id.cmp(&b.id)));
        matched
    }

    fn entry_matches(entry: &WorldInfoEntry, text: &str) -> bool {
        let primary_hit = entry
            .keys
            .iter()
            .any(|key| Self::key_matches(key, entry.is_regex, entry.case_sensitive, text));

        if !primary_hit {
            return false;
        }

        if entry.secondary_keys.is_empty() {
            return true;
        }

        entry
            .secondary_keys
            .iter()
            .any(|key| Self::key_matches(key, entry.is_regex, entry.case_sensitive, text))
    }

    fn key_matches(key: &str, is_regex: bool, case_sensitive: bool, text: &str) -> bool {
        let trimmed = key.trim();
        if trimmed.is_empty() {
            return false;
        }

        if let Some(re) = Self::try_compile_slash_regex(trimmed, case_sensitive) {
            return re.is_match(text);
        }

        if is_regex {
            if let Ok(re) = RegexBuilder::new(trimmed)
                .case_insensitive(!case_sensitive)
                .build()
            {
                return re.is_match(text);
            }
            return false;
        }

        if case_sensitive {
            text.contains(trimmed)
        } else {
            text.to_lowercase().contains(&trimmed.to_lowercase())
        }
    }

    fn try_compile_slash_regex(raw: &str, default_case_sensitive: bool) -> Option<Regex> {
        if !raw.starts_with('/') {
            return None;
        }
        let last_slash = raw[1..].rfind('/')? + 1;
        if last_slash <= 1 {
            return None;
        }
        let pattern = &raw[1..last_slash];
        let flags = &raw[last_slash + 1..];
        let case_insensitive = if flags.contains('i') {
            true
        } else {
            !default_case_sensitive
        };
        RegexBuilder::new(pattern)
            .case_insensitive(case_insensitive)
            .multi_line(flags.contains('m'))
            .dot_matches_new_line(flags.contains('s'))
            .build()
            .ok()
    }
}
