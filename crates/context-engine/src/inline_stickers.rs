use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::LazyLock;

use mellowlight_core_types::{CoreError, CoreResult, MessageBranch, Sticker};
use regex::Regex;

static MARKER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[\[sticker:([A-Za-z0-9_-]{1,128})\]\]").unwrap());

fn sticker_ids(content: &str) -> impl Iterator<Item = &str> {
    MARKER
        .captures_iter(content)
        .map(|cap| cap.get(1).unwrap().as_str())
}

/// Capture the meaning of each occurrence before saving the original mixed-content string.
/// An edit can retain existing stickers after disabling the experiment or switching devices.
pub fn snapshot_stickers(
    content: &str,
    previous: Option<&MessageBranch>,
    enabled: bool,
    catalog: &[Sticker],
) -> CoreResult<BTreeMap<String, String>> {
    let mut descriptions = BTreeMap::new();
    if !content.contains("[[sticker:") {
        return Ok(descriptions);
    }
    if content.matches("[[sticker:").count() != MARKER.find_iter(content).count() {
        return Err(CoreError::InvalidInput(
            "表情标记格式无效，应为 [[sticker:id]]".into(),
        ));
    }
    let mut remaining = BTreeMap::new();
    if let Some(branch) = previous {
        for id in sticker_ids(&branch.content) {
            *remaining.entry(id).or_insert(0usize) += 1;
        }
    }
    for id in sticker_ids(content) {
        let retained = remaining.get_mut(id).filter(|n| **n > 0);
        let existing = if let Some(count) = retained {
            *count -= 1;
            previous.and_then(|branch| branch.sticker_descriptions.get(id))
        } else {
            if !enabled {
                return Err(CoreError::InvalidInput(
                    "请先在实验性功能中开启聊天表情包".into(),
                ));
            }
            None
        };
        let description = existing
            .or_else(|| {
                catalog
                    .iter()
                    .find(|item| item.id == id)
                    .map(|item| &item.description)
            })
            .ok_or_else(|| CoreError::InvalidInput(format!("表情包未确认入库或不存在：{id}")))?;
        descriptions.insert(id.to_owned(), description.clone());
    }
    Ok(descriptions)
}

/// Resolve only markers in the original message. A description is never reparsed as markup.
pub fn model_message_content(branch: &MessageBranch) -> Cow<'_, str> {
    if !branch.content.contains("[[sticker:") {
        return Cow::Borrowed(&branch.content);
    }
    MARKER.replace_all(&branch.content, |captures: &regex::Captures<'_>| {
        let description = branch
            .sticker_descriptions
            .get(&captures[1])
            .map(String::as_str)
            .unwrap_or("未收录的表情");
        format!("〔表情：{description}〕")
    })
}
