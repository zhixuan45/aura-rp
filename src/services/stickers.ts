import { invoke } from '@tauri-apps/api/core';

import type {
  ClassifyStickerInput,
  ConfirmStickerInput,
  GetStickerImageInput,
  ListStickersInput,
  MessageBranch,
  Sticker,
  StickerClassification,
  StickerSettings,
} from '../types/models';

const MAX_STICKER_BYTES = 5 * 1024 * 1024;
const MAX_STICKER_BASE64_CHARS = Math.ceil(MAX_STICKER_BYTES / 3) * 4;
const STICKER_DATA_URL_PATTERN = /^data:(image\/(?:png|jpeg|gif|webp));base64,/;
const STICKER_MARKER_PATTERN = /\[\[sticker:([A-Za-z0-9_-]{1,128})\]\]/g;

let demoStickerSettings: StickerSettings = {
  chatStickersEnabled: false,
};
const demoStickers: Sticker[] = [];
const demoStickerImages = new Map<string, string>();
const demoStickerIdsByHash = new Map<string, string>();

export type StickerContentSegment =
  | { type: 'text'; text: string }
  | { type: 'sticker'; id: string };

function isTauriStickerRuntime(): boolean {
  return (
    typeof window !== 'undefined' &&
    Boolean(
      (window as Window & { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__,
    )
  );
}

export class StickerClassificationUnavailableError extends Error {
  constructor() {
    super(
      '浏览器预览模式没有连接真实视觉模型，无法执行图片分类。请切换到 Tauri 桌面端并选择已启用的视觉模型，或手工填写分类、关键词和描述后确认。',
    );
    this.name = 'StickerClassificationUnavailableError';
  }
}

export class StickerMarkerValidationError extends Error {
  constructor(message: string) {
    super(message);
    this.name = 'StickerMarkerValidationError';
  }
}

function cloneSticker(sticker: Sticker): Sticker {
  return {
    ...sticker,
    keywords: [...sticker.keywords],
  };
}

function normalizeKeywords(keywords: readonly string[]): string[] {
  return [
    ...new Set(
      keywords
        .map((keyword) => keyword.trim())
        .filter(Boolean),
    ),
  ];
}

function decodeStickerImage(dataUrl: string): {
  dataUrl: string;
  mimeType: string;
  bytes: Uint8Array;
  encoded: string;
} {
  const match = dataUrl.match(STICKER_DATA_URL_PATTERN);
  const commaIndex = dataUrl.indexOf(',');
  if (!match || commaIndex < 0 || commaIndex === dataUrl.length - 1) {
    throw new Error('表情图片必须是 PNG、JPEG、GIF 或 WebP 的 Base64 data URL');
  }
  const mimeType = match[1];
  const encoded = dataUrl.slice(commaIndex + 1);
  if (encoded.length > MAX_STICKER_BASE64_CHARS) {
    throw new Error('图片编码长度超过 5 MiB 限制');
  }
  if (encoded.length % 4 !== 0 || !/^[A-Za-z0-9+/]+={0,2}$/.test(encoded)) {
    throw new Error('图片 Base64 无效');
  }

  let bytes: Uint8Array;
  try {
    const decoded = atob(encoded);
    bytes = Uint8Array.from(decoded, (char) => char.charCodeAt(0));
  } catch {
    throw new Error('图片 Base64 无效');
  }
  if (bytes.length === 0 || bytes.length > MAX_STICKER_BYTES) {
    throw new Error('图片大小必须在 1 字节到 5 MiB 之间');
  }

  const actualMimeType = detectStickerMimeType(bytes);
  if (!actualMimeType) {
    throw new Error('不支持的图片格式或文件魔数不匹配');
  }
  if (mimeType !== actualMimeType) {
    throw new Error('图片 MIME 与文件内容不匹配');
  }

  return {
    dataUrl: `data:${actualMimeType};base64,${encoded}`,
    mimeType: actualMimeType,
    bytes,
    encoded,
  };
}

function detectStickerMimeType(bytes: Uint8Array): string | null {
  const startsWith = (signature: readonly number[]) =>
    signature.every((value, index) => bytes[index] === value);
  if (startsWith([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a])) {
    return 'image/png';
  }
  if (startsWith([0xff, 0xd8, 0xff])) {
    return 'image/jpeg';
  }
  if (
    startsWith([0x47, 0x49, 0x46, 0x38, 0x37, 0x61]) ||
    startsWith([0x47, 0x49, 0x46, 0x38, 0x39, 0x61])
  ) {
    return 'image/gif';
  }
  if (
    bytes.length >= 12 &&
    String.fromCharCode(...bytes.slice(0, 4)) === 'RIFF' &&
    String.fromCharCode(...bytes.slice(8, 12)) === 'WEBP'
  ) {
    return 'image/webp';
  }
  return null;
}

async function hashStickerImage(bytes: Uint8Array, encoded: string): Promise<string> {
  if (typeof crypto !== 'undefined' && crypto.subtle) {
    const digestInput = new ArrayBuffer(bytes.byteLength);
    new Uint8Array(digestInput).set(bytes);
    const digest = await crypto.subtle.digest('SHA-256', digestInput);
    return Array.from(
      new Uint8Array(digest),
      (value) => value.toString(16).padStart(2, '0'),
    ).join('');
  }
  return `base64:${encoded}`;
}

function createDemoStickerId(): string {
  if (typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function') {
    return `sticker-${crypto.randomUUID()}`;
  }
  return `sticker-${Date.now()}-${Math.random().toString(36).slice(2)}`;
}

function collectStickerMarkerIds(content: string): string[] {
  const ids = Array.from(content.matchAll(STICKER_MARKER_PATTERN), (match) => match[1]);
  const markerPrefixCount = content.match(/\[\[sticker:/g)?.length ?? 0;
  if (markerPrefixCount !== ids.length) {
    throw new StickerMarkerValidationError(
      '消息中存在格式无效的表情 marker，正确格式为 [[sticker:id]]',
    );
  }
  return ids;
}

export async function getStickerSettings(): Promise<StickerSettings> {
  if (isTauriStickerRuntime()) {
    return invoke<StickerSettings>('get_sticker_settings');
  }
  return { ...demoStickerSettings };
}

export async function setStickerSettings(
  settings: StickerSettings,
): Promise<StickerSettings> {
  if (isTauriStickerRuntime()) {
    return invoke<StickerSettings>('set_sticker_settings', {
      chatStickersEnabled: settings.chatStickersEnabled,
    });
  }
  demoStickerSettings = {
    chatStickersEnabled: Boolean(settings.chatStickersEnabled),
  };
  return { ...demoStickerSettings };
}

export async function classifySticker(
  input: ClassifyStickerInput,
): Promise<StickerClassification> {
  if (!isTauriStickerRuntime()) {
    throw new StickerClassificationUnavailableError();
  }
  return invoke<StickerClassification>('classify_sticker', {
    dataUrl: input.dataUrl,
    providerId: input.providerId,
    modelId: input.modelId,
  });
}

export async function confirmSticker(input: ConfirmStickerInput): Promise<Sticker> {
  if (isTauriStickerRuntime()) {
    return invoke<Sticker>('confirm_sticker', {
      dataUrl: input.dataUrl,
      category: input.category,
      keywords: input.keywords,
      description: input.description,
    });
  }

  const category = input.category.trim();
  const description = input.description.trim();
  if (!category || !description) {
    throw new Error('表情分类和描述不能为空');
  }
  const image = decodeStickerImage(input.dataUrl);
  const imageHash = await hashStickerImage(image.bytes, image.encoded);
  const existingId = demoStickerIdsByHash.get(imageHash);
  if (existingId) {
    const existing = demoStickers.find((sticker) => sticker.id === existingId);
    if (existing) {
      return cloneSticker(existing);
    }
  }

  const sticker: Sticker = {
    id: createDemoStickerId(),
    category,
    keywords: normalizeKeywords(input.keywords),
    description,
    mimeType: image.mimeType,
  };
  demoStickers.unshift(sticker);
  demoStickerImages.set(sticker.id, image.dataUrl);
  demoStickerIdsByHash.set(imageHash, sticker.id);
  return cloneSticker(sticker);
}

export async function listStickers(input: ListStickersInput = {}): Promise<Sticker[]> {
  if (isTauriStickerRuntime()) {
    return invoke<Sticker[]>('list_stickers', {
      query: input.query?.trim() || undefined,
      category: input.category?.trim() || undefined,
    });
  }

  const query = input.query?.trim().toLocaleLowerCase();
  const category = input.category?.trim().toLocaleLowerCase();
  return demoStickers
    .filter((sticker) => {
      if (category && sticker.category.toLocaleLowerCase() !== category) {
        return false;
      }
      if (!query) {
        return true;
      }
      const searchable = [
        sticker.category,
        sticker.description,
        ...sticker.keywords,
      ]
        .join('\n')
        .toLocaleLowerCase();
      return searchable.includes(query);
    })
    .map(cloneSticker);
}

export async function getStickerImage(input: GetStickerImageInput): Promise<string> {
  if (isTauriStickerRuntime()) {
    return invoke<string>('get_sticker_image', { id: input.id });
  }
  const dataUrl = demoStickerImages.get(input.id);
  if (!dataUrl) {
    throw new Error(`Sticker image not found: ${input.id}`);
  }
  return dataUrl;
}

export function assertStickerMarkers(
  content: string,
  stickerDescriptions: Readonly<Record<string, string>> = {},
): void {
  const ids = collectStickerMarkerIds(content);
  const unknownIds = ids.filter(
    (id) => !Object.prototype.hasOwnProperty.call(stickerDescriptions, id),
  );
  if (unknownIds.length > 0) {
    throw new StickerMarkerValidationError(
      `消息包含未知表情 marker：${[...new Set(unknownIds)].join(', ')}`,
    );
  }
}

export function countStickerMarkers(content: string): number {
  return collectStickerMarkerIds(content).length;
}

export function countStickerMarkersById(content: string): Record<string, number> {
  const counts = Object.create(null) as Record<string, number>;
  for (const id of collectStickerMarkerIds(content)) {
    counts[id] = (counts[id] ?? 0) + 1;
  }
  return counts;
}

export function splitStickerContent(content: string): StickerContentSegment[] {
  const segments: StickerContentSegment[] = [];
  const pattern = new RegExp(STICKER_MARKER_PATTERN.source, 'g');
  let cursor = 0;
  for (const match of content.matchAll(pattern)) {
    const index = match.index ?? cursor;
    if (index > cursor) {
      segments.push({
        type: 'text',
        text: content.slice(cursor, index),
      });
    }
    segments.push({
      type: 'sticker',
      id: match[1],
    });
    cursor = index + match[0].length;
  }
  if (cursor < content.length) {
    segments.push({
      type: 'text',
      text: content.slice(cursor),
    });
  }
  return segments;
}

export function snapshotStickerDescriptions(
  content: string,
  previous: Pick<MessageBranch, 'content' | 'stickerDescriptions'> | undefined,
  enabled: boolean,
  catalog: readonly Sticker[],
): Record<string, string> {
  const descriptions: Record<string, string> = {};
  if (!content.includes('[[sticker:')) {
    return descriptions;
  }

  const ids = collectStickerMarkerIds(content);
  const remaining = previous
    ? countStickerMarkersById(previous.content)
    : {};
  for (const id of ids) {
    if ((remaining[id] ?? 0) > 0) {
      remaining[id] -= 1;
      const previousDescription = previous?.stickerDescriptions?.[id]?.trim();
      if (!previousDescription) {
        throw new StickerMarkerValidationError(`表情 ${id} 缺少发出时的语义快照`);
      }
      descriptions[id] = previousDescription;
      continue;
    }
    if (!enabled) {
      throw new StickerMarkerValidationError('请先在实验性功能中开启聊天表情包');
    }
    const sticker = catalog.find((item) => item.id === id);
    if (!sticker) {
      throw new StickerMarkerValidationError(`表情包未确认入库或不存在：${id}`);
    }
    descriptions[id] = sticker.description;
  }
  return descriptions;
}

export function createStickerDescriptionSnapshot(
  stickers: readonly Sticker[],
): Record<string, string> {
  return Object.fromEntries(stickers.map((sticker) => [sticker.id, sticker.description]));
}

export function renderStickerSemanticText(
  content: string,
  stickerDescriptions: Readonly<Record<string, string>>,
): string {
  assertStickerMarkers(content, stickerDescriptions);
  return content.replace(
    STICKER_MARKER_PATTERN,
    (_marker: string, id: string) => {
      const description = stickerDescriptions[id]?.trim();
      if (!description) {
        throw new StickerMarkerValidationError(`表情 ${id} 缺少发出时的语义快照`);
      }
      return `〔表情：${description}〕`;
    },
  );
}
