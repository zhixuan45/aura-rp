# 聊天表情包接口与 GUI 提示词

## 接口说明

聊天消息以 `content` 保存普通文字和 `[[sticker:<id>]]` marker。用户消息与 AI 消息共用这个顺序表示。模型侧把 marker 显示为 `〔表情：描述〕`，描述来自消息分支发出时保存的 `stickerDescriptions` 快照。

```ts
interface StickerSettings {
  chatStickersEnabled: boolean;
}

interface StickerClassification {
  category: string;
  keywords: string[];
  description: string;
}

interface Sticker extends StickerClassification {
  id: string;
  mimeType: string;
}

interface MessageBranch {
  // 其他既有字段省略
  content: string;
  stickerDescriptions?: Record<string, string>;
}
```

`Sticker` 只包含元数据，不包含图片字节。图片通过 `getStickerImage({ id })` 获取 data URL。

| TypeScript 方法 | Tauri command | 输入 | 返回 |
| --- | --- | --- | --- |
| `getStickerSettings()` | `get_sticker_settings` | 无 | `StickerSettings` |
| `setStickerSettings(settings)` | `set_sticker_settings` | `{ chatStickersEnabled }` | `StickerSettings` |
| `classifySticker(input)` | `classify_sticker` | `{ dataUrl, providerId, modelId }` | `StickerClassification` |
| `confirmSticker(input)` | `confirm_sticker` | `{ dataUrl, category, keywords, description }` | `Sticker` |
| `listStickers(input?)` | `list_stickers` | `{ query?, category? }` | `Sticker[]` |
| `getStickerImage(input)` | `get_sticker_image` | `{ id }` | data URL `string` |

当前没有删除表情接口。GUI 不应显示或调用不存在的删除能力。

消息渲染使用 `src/services/stickers.ts` 导出的：

```ts
splitStickerContent(content): (
  | { type: 'text'; text: string }
  | { type: 'sticker'; id: string }
)[]
```

返回值按原文顺序排列。合法 marker 解析为 `sticker`，普通文字解析为 `text`；旧格式或损坏的 marker 片段保留在 `text` 中。该 helper 与 bridge 使用同一 marker 正则，GUI 不应再写一份 parser。

开关默认关闭。关闭只禁止聊天中新插入/发送表情 marker 和 AI 表情工具，不限制导入、分类、手工确认、搜索、图片预览或历史表情回看。关闭时编辑旧消息允许改文字、保留或移除旧 marker，并按每个 id 比较新旧出现次数，任何 id 的次数增加都拒绝提交。

文件确认限制与 native 一致：PNG、JPEG、GIF、WebP，实际图片字节为 1 字节至 5 MiB，data URL MIME 必须与文件魔数一致。相同图片按解码后的字节去重，重复确认返回已有 `Sticker`。

浏览器预览不支持真实视觉分类，`classifySticker(...)` 会抛出 `StickerClassificationUnavailableError`，此时允许手工填写分类、关键词和描述。浏览器中的确认、搜索、图片、开关和消息数据保存在当前页面内存中。

浏览器预览的 `sendMessage`、`editMessage`、`regenerateMessage` 已调用 `src/services/stickers.ts` 中的 marker helper。GUI 直接调用这些现有 bridge 方法，不重复解析 marker，也不向 bridge 传快照。

AI 的 `search_stickers`、`send_sticker` 工具由后端自动执行。GUI 沿用现有 `subscribeChatEvents`，用 `chat:chunk` 更新流式显示；收到 `chat:done` 后，或 `sendMessage`、`regenerateMessage` 成功返回后，再重新调用 `listMessages` 并读取最终分支。不要只在 `chat:chunk.done` 时读库，此时后端可能尚未持久化。GUI 不展示待确认工具调用，不伪造成功状态，也不自行生成或传递 `stickerDescriptions`。

## 可粘贴提示词

```text
请为 Aura RP 实现“实验性功能 → 聊天表情包”的 GUI，只修改 React/GUI 相关文件，不改 Rust、TypeScript bridge、模型类型或 marker 解析逻辑。

1. 在设置页的“实验性功能”中增加独立开关“聊天表情包”，默认取 getStickerSettings()。切换调用 setStickerSettings({ chatStickersEnabled })。关闭时禁止在聊天中新插入和发送表情，并隐藏 AI 表情工具；导入、视觉分类、手工确认、搜索、预览、开关管理和旧消息图片回看继续可用。
2. 表情导入支持 PNG、JPEG、GIF、WebP。文件读成 data URL，用户选择已启用的视觉 provider/model 后调用 classifySticker({ dataUrl, providerId, modelId })，展示分类、关键词、描述的可编辑预览，用户确认后调用 confirmSticker(...)。浏览器预览没有真实视觉模型时，显示 classifySticker 抛出的明确错误，并允许手工填写后 confirmSticker(...)。同图由 bridge 去重，5 MiB 和 MIME 校验由 bridge/native 负责。
3. 表情面板调用 listStickers({ query, category }) 搜索，调用 getStickerImage({ id }) 加载图片。当前没有删除接口，因此不要制作删除表情入口。
4. 输入框使用 textarea 的 selectionStart/selectionEnd，在任意光标位置或选区插入 [[sticker:id]]，支持文字和多个 marker 任意混排。开关关闭时只禁用新增操作，不破坏已有文字或旧 marker。
5. 普通消息点击发送即执行 sendMessage，不增加额外确认弹窗或预览确认步骤。编辑直接使用 editMessage，重新生成直接使用现有 regenerateMessage。marker 合法性、语义快照和逐 id 计数由现有 bridge 处理；GUI 不重复实现 parser，也不传 stickerDescriptions。关闭状态下编辑历史消息，可以改文字、保留或移除旧表情，但任一 id 的出现次数都不能增加。
6. 消息渲染调用 src/services/stickers.ts 导出的 splitStickerContent(content)，按返回顺序渲染 text 和 sticker；合法 marker 显示图片，旧格式损坏片段按 text 原样保留。用消息分支的 stickerDescriptions 得到历史语义，不能使用当前表情库元数据覆盖旧描述。图片缺失时在原位置显示〔表情：描述〕并标出“图片已缺失”。
7. AI 的 search_stickers 和 send_sticker 由后端自动执行。GUI 沿用 subscribeChatEvents，用 chat:chunk 更新流式显示；收到 chat:done 后，或 sendMessage/regenerateMessage 成功返回后，重新 listMessages 并重新渲染最终分支。不要只在 chat:chunk.done 时读库，因为此时可能尚未持久化。不要设计“待确认”工具调用、AI 预览成功状态、人工确认步骤，也不要让 GUI 生成或传递 stickerDescriptions。
8. 验收：开关默认关；关闭边界正确；导入分类确认可编辑；浏览器分类不可用有明确反馈；搜索、图片、光标位置混排正常；普通发送无二次确认；服务端 AI 工具动作可通过 chat:chunk 驱动最终分支刷新；旧表情和缺图回退正常；关闭编辑按每个 id 检查次数。
```
