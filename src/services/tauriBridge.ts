import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import {
  createAvatarSvg,
  DEFAULT_CONSISTENCY_CONFIG,
  DEFAULT_MODEL_TIER_CONFIG,
} from '../data/demoData';
import type {
  AutoTuneModelRequest,
  AutoTuneModelResult,
  CharacterCard,
  CharacterDraftRequest,
  CharacterDraftResult,
  ChatChunk,
  ConsistencyPreviewResult,
  ConsistencyWorkflowConfig,
  LanPeerInfo,
  LanSyncResult,
  LanSyncSnapshot,
  MediaAttachment,
  MediaProviderConfig,
  MemoryBudgetStats,
  MemoryEntry,
  MemoryTier,
  Message,
  MessageBranch,
  ModelFamily,
  ModelTier,
  ModelTierRoutingConfig,
  PlatformInfo,
  ProviderConfig,
  ProviderTestResult,
  Session,
  VaultStatus,
  WorldBook,
  WorldBookEntry,
  WorldInfoDraft,
} from '../types/models';
import {
  getStickerSettings,
  listStickers,
  renderStickerSemanticText,
  snapshotStickerDescriptions,
} from './stickers';

declare global {
  interface Window {
    __TAURI_INTERNALS__?: unknown;
  }
}

export function isTauriRuntime(): boolean {
  return typeof window !== 'undefined' && Boolean(window.__TAURI_INTERNALS__);
}

// In-memory store used when previewed outside Tauri (starts clean without seeded data)
const demoCharacters: CharacterCard[] = [];
const demoWorldBooks = new Map<string, WorldBook>();
const demoSessions: Session[] = [];
const demoMessages: Record<string, Message[]> = {};
const demoProviders: ProviderConfig[] = [];
const demoApiKeys: Record<string, string> = {};
const demoMediaProviders: MediaProviderConfig[] = [];
const demoMediaApiKeys: Record<string, string> = {};

async function resolveDemoStickerSnapshot(
  content: string,
  previous?: Pick<MessageBranch, 'content' | 'stickerDescriptions'>,
): Promise<Record<string, string>> {
  const [settings, catalog] = await Promise.all([
    getStickerSettings(),
    listStickers(),
  ]);
  return snapshotStickerDescriptions(
    content,
    previous,
    settings.chatStickersEnabled,
    catalog,
  );
}

function generateDemoReply(character: CharacterCard | undefined, userInput: string): string {
  const name = character?.name ?? '助手';
  const trimmed = userInput.trim();
  return `${name}微微颔首，眼神专注地回应你：\n\n「我明白了。关于你提到的『${trimmed.slice(0, 24)}』，我已经做好准备，我们随时可以继续推进这一幕剧情。」`;
}

function escapeSvgText(text: string): string {
  return text
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;');
}

function createPreviewIllustrationSvg(characterName: string, prompt: string): string {
  const safeName = escapeSvgText(characterName || '角色');
  const safePrompt = escapeSvgText((prompt || '剧情场景插画').slice(0, 32));
  return `data:image/svg+xml;utf8,${encodeURIComponent(`
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 800 480">
  <defs>
    <linearGradient id="bg" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0%" stop-color="#0f172a"/>
      <stop offset="55%" stop-color="#134e4a"/>
      <stop offset="100%" stop-color="#0d9488"/>
    </linearGradient>
    <radialGradient id="glow" cx="50%" cy="42%" r="45%">
      <stop offset="0%" stop-color="#99f6e4" stop-opacity="0.45"/>
      <stop offset="100%" stop-color="#0d9488" stop-opacity="0"/>
    </radialGradient>
  </defs>
  <rect width="800" height="480" fill="url(#bg)"/>
  <circle cx="400" cy="200" r="190" fill="url(#glow)"/>
  <path d="M0 365 Q210 315 415 360 T800 345 L800 480 L0 480 Z" fill="#042f2e" opacity="0.65"/>
  <circle cx="585" cy="120" r="46" fill="#ccfbf1" opacity="0.82"/>
  <rect x="64" y="330" width="672" height="100" rx="16" fill="#0f172a" fill-opacity="0.72" stroke="#5eead4" stroke-opacity="0.35"/>
  <text x="92" y="372" fill="#ccfbf1" font-family="sans-serif" font-size="20" font-weight="600">柔光 · ${safeName} 剧情场景插画</text>
  <text x="92" y="404" fill="#99f6e4" font-family="sans-serif" font-size="14">${safePrompt}</text>
</svg>
`)}`;
}



export async function getPlatformInfo(): Promise<PlatformInfo> {
  if (isTauriRuntime()) {
    return invoke<PlatformInfo>('get_platform_info');
  }
  const ua = typeof navigator !== 'undefined' ? navigator.userAgent : '';
  const isMobile = /Android|iPhone|iPad|Mobile/i.test(ua) || (typeof window !== 'undefined' && window.innerWidth < 768);
  return {
    os: isMobile ? 'android' : 'windows',
    arch: isMobile ? 'aarch64' : 'x86_64',
    isMobile,
    appVersion: '0.1.0-preview',
  };
}

export async function listCharacters(): Promise<CharacterCard[]> {
  if (isTauriRuntime()) {
    return invoke<CharacterCard[]>('list_characters');
  }
  return structuredClone(demoCharacters).sort((a, b) => b.updatedAt - a.updatedAt);
}

export async function listWorldBooks(): Promise<WorldBook[]> {
  if (isTauriRuntime()) {
    return invoke<WorldBook[]>('list_world_books');
  }
  return Array.from(demoWorldBooks.values(), (book) => structuredClone(book));
}

export async function upsertCharacter(
  card: CharacterCard,
  worldBooks?: WorldBook[],
): Promise<CharacterCard> {
  if (isTauriRuntime()) {
    return invoke<CharacterCard>(
      'upsert_character',
      worldBooks === undefined ? { card } : { card, worldBooks },
    );
  }
  const now = Date.now();
  const next: CharacterCard = {
    ...structuredClone(card),
    id: card.id || `char-${now}`,
    avatar: card.avatar || createAvatarSvg(card.name || '角', '#0d9488', '#10b981'),
    referenceImages: card.referenceImages ?? [],
    createdAt: card.createdAt || now,
    updatedAt: now,
  };
  const idx = demoCharacters.findIndex((c) => c.id === next.id);
  if (idx >= 0) {
    demoCharacters[idx] = next;
  } else {
    demoCharacters.unshift(next);
  }
  for (const book of worldBooks ?? []) {
    demoWorldBooks.set(book.id, structuredClone(book));
  }
  return structuredClone(next);
}

export async function listSessions(): Promise<Session[]> {
  if (isTauriRuntime()) {
    return invoke<Session[]>('list_sessions');
  }
  return [...demoSessions].sort((a, b) => {
    if (a.pinned !== b.pinned) return a.pinned ? -1 : 1;
    return b.updatedAt - a.updatedAt;
  });
}

export async function createSession(characterId: string): Promise<Session> {
  if (isTauriRuntime()) {
    return invoke<Session>('create_session', { characterId });
  }
  const existing = demoSessions.find((s) => s.characterId === characterId);
  if (existing) {
    return existing;
  }
  const character = demoCharacters.find((c) => c.id === characterId);
  const now = Date.now();
  const userPersonaName = character?.userPersonaName ?? '';
  const userPersona = character?.userPersona ?? '';
  const firstMessage =
    character?.firstMessage && userPersonaName.trim()
      ? character.firstMessage.replace(/\{\{user\}\}/g, userPersonaName.trim())
      : character?.firstMessage ?? '';
  const session: Session = {
    id: `sess-${now}`,
    characterId,
    title: character ? `${character.name}` : '新对话',
    pinned: false,
    unreadCount: 0,
    lastMessagePreview: firstMessage.slice(0, 48) || '新会话已创建',
    userPersonaName,
    userPersona,
    updatedAt: now,
  };
  demoSessions.unshift(session);

  if (firstMessage) {
    demoMessages[session.id] = [
      {
        id: `msg-${now}-first`,
        sessionId: session.id,
        role: 'assistant',
        activeBranch: 0,
        createdAt: now,
        branches: [
          {
            id: `br-${now}-first`,
            content: firstMessage,
            mediaAttachments: [],
            modelUsed: demoProviders.find((p) => p.enabled)?.model ?? '本地预览',
            tokenUsage: { promptTokens: 180, completionTokens: 64 },
            createdAt: now,
          },
        ],
      },
    ];
  } else {
    demoMessages[session.id] = [];
  }

  return session;
}

export async function updateSessionPersona(
  sessionId: string,
  userPersonaName: string,
  userPersona: string,
): Promise<Session> {
  if (isTauriRuntime()) {
    return invoke<Session>('update_session_persona', {
      sessionId,
      userPersonaName,
      userPersona,
    });
  }
  const target = demoSessions.find((s) => s.id === sessionId);
  if (!target) {
    throw new Error(`Session not found: ${sessionId}`);
  }
  target.userPersonaName = userPersonaName.trim();
  target.userPersona = userPersona.trim();
  target.updatedAt = Date.now();
  return { ...target };
}

export async function listMessages(sessionId: string): Promise<Message[]> {
  if (isTauriRuntime()) {
    return invoke<Message[]>('list_messages', { sessionId });
  }
  const sess = demoSessions.find((s) => s.id === sessionId);
  if (sess) {
    sess.unreadCount = 0;
  }
  return (demoMessages[sessionId] ?? []).map((m) => ({
    ...m,
    branches: [...m.branches],
  }));
}

export async function sendMessage(
  sessionId: string,
  content: string,
  tierOverride?: ModelTier,
): Promise<Message> {
  if (isTauriRuntime()) {
    return invoke<Message>('send_message', {
      sessionId,
      content,
      tierOverride: tierOverride ?? null,
    });
  }

  const now = Date.now();
  const list = demoMessages[sessionId] ?? (demoMessages[sessionId] = []);
  const sess = demoSessions.find((s) => s.id === sessionId);
  const character = demoCharacters.find((c) => c.id === sess?.characterId);
  const activeProvider =
    [...demoProviders]
      .filter((p) => p.enabled)
      .sort((a, b) => a.priority - b.priority)[0] ?? demoProviders[0];
  const stickerDescriptions = await resolveDemoStickerSnapshot(content);
  const modelContent = renderStickerSemanticText(content, stickerDescriptions);

  const userMsg: Message = {
    id: `msg-${now}-u`,
    sessionId,
    role: 'user',
    activeBranch: 0,
    createdAt: now,
    branches: [
      {
        id: `br-${now}-u`,
        content,
        stickerDescriptions,
        mediaAttachments: [],
        modelUsed: null,
        tokenUsage: null,
        createdAt: now,
      },
    ],
  };
  list.push(userMsg);

  await new Promise((resolve) => setTimeout(resolve, 360));

  const replyText = generateDemoReply(character, modelContent);
  const altReplyText = `${character?.name ?? '角色'}放慢语速，换了个角度轻轻接过你的话：\n\n「如果是这样的话，不如我们先把眼前的线索拼起来，看看接下来会发生什么。」`;
  const replyNow = Date.now();

  const assistantMsg: Message = {
    id: `msg-${replyNow}-a`,
    sessionId,
    role: 'assistant',
    activeBranch: 0,
    createdAt: replyNow,
    branches: [
      {
        id: `br-${replyNow}-a1`,
        content: replyText,
        stickerDescriptions: {},
        mediaAttachments: [],
        modelUsed: activeProvider?.name.split(' ')[0] ?? '本地预览',
        tokenUsage: { promptTokens: 420, completionTokens: 112 },
        createdAt: replyNow,
      },
      {
        id: `br-${replyNow}-a2`,
        content: altReplyText,
        stickerDescriptions: {},
        mediaAttachments: [],
        modelUsed: activeProvider?.name.split(' ')[0] ?? '本地预览',
        tokenUsage: { promptTokens: 420, completionTokens: 86 },
        createdAt: replyNow + 1,
      },
    ],
  };
  list.push(assistantMsg);

  if (sess) {
    sess.lastMessagePreview = replyText.replace(/\n+/g, ' ').slice(0, 52);
    sess.updatedAt = replyNow;
    sess.unreadCount = 0;
  }

  return assistantMsg;
}

export async function switchMessageBranch(
  messageId: string,
  branchIndex: number,
): Promise<Message> {
  if (isTauriRuntime()) {
    return invoke<Message>('switch_message_branch', { messageId, branchIndex });
  }
  for (const list of Object.values(demoMessages)) {
    const target = list.find((m) => m.id === messageId);
    if (target) {
      const clamped = Math.max(0, Math.min(branchIndex, target.branches.length - 1));
      target.activeBranch = clamped;
      return { ...target, branches: [...target.branches] };
    }
  }
  throw new Error(`Message not found: ${messageId}`);
}

export async function editMessage(
  messageId: string,
  content: string,
): Promise<Message> {
  if (isTauriRuntime()) {
    return invoke<Message>('edit_message', { messageId, content });
  }
  for (const [sid, list] of Object.entries(demoMessages)) {
    const target = list.find((m) => m.id === messageId);
    if (target) {
      const idx = Math.max(0, Math.min(target.activeBranch, target.branches.length - 1));
      const branch = target.branches[idx];
      if (branch) {
        const stickerDescriptions = await resolveDemoStickerSnapshot(content, branch);
        renderStickerSemanticText(content, stickerDescriptions);
        target.branches[idx] = {
          ...branch,
          content,
          stickerDescriptions,
        };
      }
      if (list[list.length - 1]?.id === messageId) {
        const sess = demoSessions.find((s) => s.id === sid);
        if (sess) {
          sess.lastMessagePreview = content.replace(/\n+/g, ' ').slice(0, 52);
          sess.updatedAt = Date.now();
        }
      }
      return { ...target, branches: [...target.branches] };
    }
  }
  throw new Error(`Message not found: ${messageId}`);
}

export async function regenerateMessage(
  sessionId: string,
  messageId: string,
  tierOverride?: ModelTier,
): Promise<Message> {
  if (isTauriRuntime()) {
    return invoke<Message>('regenerate_message', {
      sessionId,
      messageId,
      tierOverride: tierOverride ?? null,
    });
  }

  await new Promise((resolve) => setTimeout(resolve, 420));

  const list = demoMessages[sessionId] ?? [];
  const targetIdx = list.findIndex((m) => m.id === messageId);
  if (targetIdx < 0) {
    throw new Error(`Message not found: ${messageId}`);
  }
  const target = list[targetIdx];
  const sess = demoSessions.find((s) => s.id === sessionId);
  const character = demoCharacters.find((c) => c.id === sess?.characterId);
  const activeProvider =
    [...demoProviders]
      .filter((p) => p.enabled)
      .sort((a, b) => a.priority - b.priority)[0] ?? demoProviders[0];

  const prevUserMsg = [...list.slice(0, targetIdx)]
    .reverse()
    .find((m) => m.role === 'user');
  const previousUserBranch = prevUserMsg?.branches[prevUserMsg.activeBranch];
  const prevUserText = previousUserBranch
    ? renderStickerSemanticText(
        previousUserBranch.content,
        previousUserBranch.stickerDescriptions ?? {},
      )
    : '继续当前剧情';

  const variantNum = target.branches.length + 1;
  const variants = [
    `${character?.name ?? '角色'}换了个更轻柔的语调接过话茬，目光微动：\n\n「其实刚刚我就在想——关于『${prevUserText.slice(0, 18)}』，或许还有另一种更温柔的解法呢。」`,
    `空气安静了半拍，${character?.name ?? '角色'}轻轻叹了口气，又很快弯起唇角：\n\n「好吧，既然你都这么说了，这一次就按你的节奏继续下去吧。」`,
    `${character?.name ?? '角色'}微微前倾，眸色在光影里显得格外认真：\n\n「记住刚才的约定哦。等这段风波过去，我们再把细节慢慢补全。」`,
  ];
  const newContent =
    variants[(variantNum - 2) % variants.length] ??
    generateDemoReply(character, prevUserText);
  const stickerDescriptions = await resolveDemoStickerSnapshot(newContent);
  renderStickerSemanticText(newContent, stickerDescriptions);

  const now = Date.now();
  const newBranch: MessageBranch = {
    id: `br-${now}-regen-${variantNum}`,
    content: newContent,
    stickerDescriptions,
    mediaAttachments: [],
    modelUsed: activeProvider?.name.split(' ')[0] ?? '本地预览',
    tokenUsage: { promptTokens: 440, completionTokens: 98 },
    createdAt: now,
  };

  target.branches = [...target.branches, newBranch];
  target.activeBranch = target.branches.length - 1;

  if (targetIdx === list.length - 1 && sess) {
    sess.lastMessagePreview = newContent.replace(/\n+/g, ' ').slice(0, 52);
    sess.updatedAt = now;
  }

  return { ...target, branches: [...target.branches] };
}

export async function deleteMessage(messageId: string): Promise<void> {
  if (isTauriRuntime()) {
    return invoke<void>('delete_message', { messageId });
  }
  for (const [sid, list] of Object.entries(demoMessages)) {
    const idx = list.findIndex((m) => m.id === messageId);
    if (idx >= 0) {
      list.splice(idx, 1);
      const sess = demoSessions.find((s) => s.id === sid);
      if (sess) {
        const last = list[list.length - 1];
        const preview =
          last?.branches[last.activeBranch]?.content
            .replace(/\n+/g, ' ')
            .slice(0, 52) ?? '';
        sess.lastMessagePreview = preview;
      }
      return;
    }
  }
}

export async function deleteSession(sessionId: string): Promise<void> {
  if (isTauriRuntime()) {
    return invoke<void>('delete_session', { sessionId });
  }
  const idx = demoSessions.findIndex((s) => s.id === sessionId);
  if (idx >= 0) {
    demoSessions.splice(idx, 1);
  }
  delete demoMessages[sessionId];
}

export async function deleteCharacter(characterId: string): Promise<void> {
  if (isTauriRuntime()) {
    return invoke<void>('delete_character', { characterId });
  }
  const idx = demoCharacters.findIndex((c) => c.id === characterId);
  if (idx >= 0) {
    demoCharacters.splice(idx, 1);
  }
}

export async function deleteProvider(providerId: string): Promise<void> {
  if (isTauriRuntime()) {
    return invoke<void>('delete_provider', { providerId });
  }
  const idx = demoProviders.findIndex((p) => p.id === providerId);
  if (idx >= 0) {
    demoProviders.splice(idx, 1);
  }
  delete demoApiKeys[providerId];
}

export function effectiveModels(prov: {
  model: string;
  models?: string[];
}): string[] {
  const seen = new Set<string>();
  const out: string[] = [];
  for (const raw of prov.models ?? []) {
    const trimmed = raw.trim();
    if (trimmed && !seen.has(trimmed)) {
      seen.add(trimmed);
      out.push(trimmed);
    }
  }
  const active = prov.model.trim();
  if (active && !seen.has(active)) {
    out.unshift(active);
  }
  return out;
}

export async function listProviders(): Promise<ProviderConfig[]> {
  if (isTauriRuntime()) {
    const list = await invoke<ProviderConfig[]>('list_providers');
    return list.map((p) => ({
      ...p,
      models: effectiveModels(p),
      rpdLimit: p.rpdLimit ?? 0,
      modelRateLimits: p.modelRateLimits ?? {},
    }));
  }
  return [...demoProviders]
    .sort((a, b) => a.priority - b.priority)
    .map((p) => ({
      ...p,
      models: effectiveModels(p),
      rpdLimit: p.rpdLimit ?? 0,
      modelRateLimits: { ...(p.modelRateLimits ?? {}) },
    }));
}

export async function upsertProvider(
  config: ProviderConfig,
  apiKey?: string,
): Promise<ProviderConfig> {
  const normalized: ProviderConfig = {
    ...config,
    models: effectiveModels(config),
    rpdLimit: Math.max(0, Math.floor(config.rpdLimit ?? 0)),
    modelRateLimits: config.modelRateLimits ?? {},
  };
  if (isTauriRuntime()) {
    const saved = await invoke<ProviderConfig>('upsert_provider', {
      config: normalized,
      apiKey: apiKey ?? null,
    });
    return {
      ...saved,
      models: effectiveModels(saved),
      rpdLimit: saved.rpdLimit ?? 0,
      modelRateLimits: saved.modelRateLimits ?? {},
    };
  }
  const idx = demoProviders.findIndex((p) => p.id === normalized.id);
  if (idx >= 0) {
    demoProviders[idx] = { ...normalized };
  } else {
    demoProviders.push({ ...normalized });
  }
  if (apiKey !== undefined && apiKey.trim().length > 0) {
    demoApiKeys[normalized.id] = apiKey.trim();
  }
  return { ...normalized };
}

export async function triggerSceneIllustration(
  sessionId: string,
  messageId: string,
): Promise<MediaAttachment> {
  if (isTauriRuntime()) {
    return invoke<MediaAttachment>('trigger_scene_illustration', {
      sessionId,
      messageId,
    });
  }

  await new Promise((resolve) => setTimeout(resolve, 450));

  const sess = demoSessions.find((s) => s.id === sessionId);
  const character = demoCharacters.find((c) => c.id === sess?.characterId);
  const list = demoMessages[sessionId] ?? [];
  const msg = list.find((m) => m.id === messageId);

  const activeMediaProvider =
    [...demoMediaProviders]
      .filter(
        (m) =>
          m.enabled &&
          (m.capability === 'imageOnly' || m.capability === 'imageAndVideo'),
      )
      .sort((a, b) => a.priority - b.priority)[0] ?? demoMediaProviders[0];

  const candidateRefs =
    character?.referenceImages && character.referenceImages.length > 0
      ? character.referenceImages
      : character?.avatar?.startsWith('data:image/') &&
          !character.avatar.startsWith('data:image/svg+xml')
        ? [character.avatar]
        : [];

  const useRef = Boolean(activeMediaProvider?.useReferenceImage) && candidateRefs.length > 0;
  const recentText = msg?.branches[msg.activeBranch]?.content ?? '';
  const baseUrl = createPreviewIllustrationSvg(character?.name ?? '角色', recentText);

  let urlOrHash = baseUrl;
  let promptLabel = '自动提取当前剧情动作与氛围关键词生成的场景插画';

  if (useRef) {
    const firstRef = candidateRefs[0];
    const safeHref = firstRef.replace(/"/g, '&quot;');
    const badgeText = `已接入参考图 (${candidateRefs.length}张) · ${activeMediaProvider?.name ?? '生图节点'}`;
    urlOrHash = `data:image/svg+xml;utf8,${encodeURIComponent(`
      <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 800 480">
        <defs>
          <linearGradient id="bg" x1="0" y1="0" x2="1" y2="1">
            <stop offset="0%" stop-color="#0f2942"/>
            <stop offset="100%" stop-color="#0d9488"/>
          </linearGradient>
        </defs>
        <rect width="800" height="480" fill="url(#bg)"/>
        <image href="${baseUrl}" x="0" y="0" width="800" height="480" preserveAspectRatio="xMidYMid slice" opacity="0.88"/>
        <rect x="26" y="24" width="380" height="36" rx="18" fill="rgba(15,23,42,0.72)"/>
        <text x="44" y="47" fill="#6ee7b7" font-family="sans-serif" font-size="14" font-weight="600">${badgeText}</text>
        <rect x="610" y="24" width="164" height="164" rx="18" fill="#0f172a" stroke="#5eead4" stroke-width="3"/>
        <clipPath id="refClip"><rect x="614" y="28" width="156" height="156" rx="14"/></clipPath>
        <image href="${safeHref}" x="614" y="28" width="156" height="156" preserveAspectRatio="xMidYMid slice" clip-path="url(#refClip)"/>
        <rect x="622" y="156" width="82" height="22" rx="11" fill="rgba(13,148,136,0.9)"/>
        <text x="663" y="171" text-anchor="middle" fill="#ffffff" font-family="sans-serif" font-size="11" font-weight="600">角色参考图</text>
      </svg>
    `)}`;
    promptLabel = `${badgeText} · 保持角色外貌一致性`;
  } else {
    promptLabel = `文生图 · 未使用参考图 (${activeMediaProvider?.name ?? '默认引擎'})`;
  }

  const attachment: MediaAttachment = {
    id: `att-${Date.now()}`,
    kind: 'illustration',
    urlOrHash,
    prompt: promptLabel,
    status: 'ready',
  };
  if (msg) {
    const branch = msg.branches[msg.activeBranch] ?? msg.branches[0];
    if (branch) {
      branch.mediaAttachments = [...branch.mediaAttachments, attachment];
    }
  }
  return attachment;
}

export async function listMediaProviders(): Promise<MediaProviderConfig[]> {
  if (isTauriRuntime()) {
    const list = await invoke<MediaProviderConfig[]>('list_media_providers');
    return list.map((p) => ({ ...p, models: effectiveModels(p) }));
  }
  return [...demoMediaProviders]
    .sort((a, b) => a.priority - b.priority)
    .map((p) => ({ ...p, models: effectiveModels(p) }));
}

export async function upsertMediaProvider(
  config: MediaProviderConfig,
  apiKey?: string,
): Promise<MediaProviderConfig> {
  const normalized: MediaProviderConfig = {
    ...config,
    models: effectiveModels(config),
  };
  if (isTauriRuntime()) {
    const saved = await invoke<MediaProviderConfig>('upsert_media_provider', {
      config: normalized,
      apiKey: apiKey ?? null,
    });
    return { ...saved, models: effectiveModels(saved) };
  }
  const idx = demoMediaProviders.findIndex((p) => p.id === normalized.id);
  if (idx >= 0) {
    demoMediaProviders[idx] = { ...normalized };
  } else {
    demoMediaProviders.push({ ...normalized });
  }
  if (apiKey !== undefined && apiKey.trim().length > 0) {
    demoMediaApiKeys[normalized.id] = apiKey.trim();
  }
  return { ...normalized };
}

export async function deleteMediaProvider(providerId: string): Promise<void> {
  if (isTauriRuntime()) {
    return invoke<void>('delete_media_provider', { providerId });
  }
  const idx = demoMediaProviders.findIndex((p) => p.id === providerId);
  if (idx >= 0) {
    demoMediaProviders.splice(idx, 1);
  }
  delete demoMediaApiKeys[providerId];
}

export function hasDemoMediaApiKey(providerId: string): boolean {
  return Boolean(demoMediaApiKeys[providerId]);
}

export async function testMediaProviderConnection(
  config: MediaProviderConfig,
  apiKey?: string,
): Promise<ProviderTestResult> {
  if (isTauriRuntime()) {
    return invoke<ProviderTestResult>('test_media_provider_connection', {
      config,
      apiKey: apiKey ?? null,
    });
  }
  const started = performance.now();
  await new Promise((resolve) => setTimeout(resolve, 240));
  const latencyMs = Math.max(22, Math.round(performance.now() - started));

  const trimmedUrl = config.baseUrl.trim();
  if (!/^https?:\/\/.+/.test(trimmedUrl)) {
    return {
      ok: false,
      latencyMs,
      message: 'Endpoint 地址格式无效，需以 http:// 或 https:// 开头',
    };
  }
  if (!config.model.trim()) {
    return {
      ok: false,
      latencyMs,
      message: '请填写模型名称或工作流 ID',
    };
  }
  const isLocal =
    config.kind === 'comfyUi' ||
    trimmedUrl.includes('127.0.0.1') ||
    trimmedUrl.includes('localhost');
  const effectiveKey =
    apiKey?.trim() || (hasDemoMediaApiKey(config.id) ? 'demo' : '');
  if (!isLocal && config.kind !== 'tts' && !effectiveKey) {
    return {
      ok: false,
      latencyMs,
      message: '尚未配置 API Key，请先填写并保存密钥',
    };
  }

  return {
    ok: true,
    latencyMs: isLocal ? 38 : 310,
    message: `多模态节点校验通过 · ${config.model}${config.useReferenceImage ? ' · 已启用参考图直连' : ''}`,
  };
}

export function hasDemoApiKey(providerId: string): boolean {
  return Boolean(demoApiKeys[providerId]);
}

function isLocalProviderBaseUrl(rawUrl: string): boolean {
  try {
    const u = new URL(rawUrl.trim());
    return ['localhost', '127.0.0.1', '::1', '[::1]'].includes(u.hostname);
  } catch {
    return false;
  }
}

function buildCharacterAgentMessages(request: CharacterDraftRequest): {
  systemPrompt: string;
  userPrompt: string;
} {
  const systemPrompt = `你是一名专业的 AI 角色扮演角色卡设计智能体（Character Card Architect）。
请根据用户提供的角色设定文档、风格倾向、已有草稿与微调指令，提炼出结构化、可直接用于沉浸式角色扮演的角色卡。
你必须严格只输出一个合法的 JSON 对象（不要输出 Markdown 以外的任何解释文字，也不要输出 <think> 思考过程），字段格式如下：
{
  "name": "角色名称",
  "tagline": "一句话角色定位或头衔（不超过28字）",
  "systemPrompt": "完整、生动、可直接用于角色扮演的系统提示词，包含性格、说话语气、行为准则与背景",
  "lowTierPrompt": "专门面向低档/轻量日常聊天模型提炼的精简执行铁律：包含3~5条核心性格与语气约束、2~3组标准对话示范以及防OOC/防抢用户台词禁区（180~350字；若选项禁用则返回空字符串）",
  "firstMessage": "富有代入感的角色开场白，包含动作描写与对话",
  "appearanceTags": ["英文或中英生图视觉标签1", "标签2"],
  "worldInfo": [
    { "title": "词条标题", "keywords": ["触发词1", "触发词2"], "content": "世界观补充设定" }
  ],
  "userPersonaName": "用户在故事中扮演的身份或称呼（如文档已提及主角/用户身份请直接提炼，未提及则构思契合该角色设定的称呼）",
  "userPersona": "与该角色配套的用户人设描述（包含用户的身份背景、性格定位、与当前角色的关系及互动方式，100~220字）"
}`;

  const parts: string[] = [];
  if (request.fileName?.trim()) {
    parts.push(`来源文件名：${request.fileName.trim()}`);
  }
  if (request.styleHint?.trim()) {
    parts.push(`风格倾向：${request.styleHint.trim()}`);
  }
  const genUserPersona = request.generateUserPersona ?? true;
  const genLowTier = request.generateLowTierPrompt ?? true;
  parts.push(
    `选项：提炼外观生图词=${request.generateAppearanceTags ? '是（返回 3~8 个标签）' : '否（appearanceTags 返回空数组 []）'}，拆解世界书词条=${request.generateWorldInfo ? '是（按设定拆解关键世界观/地点/道具词条）' : '否（worldInfo 返回空数组 []）'}，生成对应用户人设=${genUserPersona ? '是（必须提炼或构思对应的 userPersonaName 与 userPersona）' : '否（userPersonaName 与 userPersona 返回空字符串）'}，编译低档模型强化指令=${genLowTier ? '是（提炼 lowTierPrompt，180~350字）' : '否（lowTierPrompt 返回空字符串）'}`,
  );
  if (request.currentDraft) {
    parts.push(
      `当前已回填的角色卡草稿（请在保留用户有效修改的基础上结合微调指令优化并输出完整 JSON）：\n${JSON.stringify(request.currentDraft, null, 2)}`,
    );
  }
  if (request.refineInstruction?.trim()) {
    parts.push(`微调指令（请重点体现）：${request.refineInstruction.trim()}`);
  }
  parts.push(`角色设定原文：\n${request.sourceText.trim()}`);

  return { systemPrompt, userPrompt: parts.join('\n\n') };
}

function stripThinkBlocks(raw: string): string {
  return raw.replace(/<(?:think|thought)>[\s\S]*?<\/(?:think|thought)>/gi, '').trim();
}

function extractBalancedJsonObject(raw: string): string | null {
  const trimmed = raw.trim();
  const unfenced = trimmed.startsWith('```json')
    ? trimmed.slice(7).replace(/```$/, '').trim()
    : trimmed.startsWith('```')
      ? trimmed.slice(3).replace(/```$/, '').trim()
      : trimmed;

  let start = -1;
  let depth = 0;
  let inString = false;
  let escaped = false;

  for (let i = 0; i < unfenced.length; i += 1) {
    const ch = unfenced[i];
    if (inString) {
      if (escaped) {
        escaped = false;
      } else if (ch === '\\') {
        escaped = true;
      } else if (ch === '"') {
        inString = false;
      }
      continue;
    }
    if (ch === '"' && start !== -1) {
      inString = true;
    } else if (ch === '{') {
      if (start === -1) start = i;
      depth += 1;
    } else if (ch === '}' && start !== -1) {
      depth -= 1;
      if (depth === 0) {
        return unfenced.slice(start, i + 1);
      }
    }
  }
  return null;
}

function normalizeStringList(val: unknown): string[] {
  if (Array.isArray(val)) {
    return val.map((v) => String(v ?? '').trim()).filter(Boolean);
  }
  if (typeof val === 'string') {
    return val
      .split(/[,，、;；\n]/)
      .map((s) => s.trim())
      .filter(Boolean);
  }
  return [];
}

function parseCharacterDraftResponse(
  rawText: string,
  request: CharacterDraftRequest,
  modelUsed: string,
): CharacterDraftResult {
  const cleaned = extractBalancedJsonObject(stripThinkBlocks(rawText));
  if (!cleaned) {
    throw new Error('未在模型响应中找到有效的 JSON 对象');
  }

  const parsed = JSON.parse(cleaned) as Record<string, unknown>;
  const rawName = typeof parsed.name === 'string' ? parsed.name.trim() : '';
  const rawTagline = typeof parsed.tagline === 'string' ? parsed.tagline.trim() : '';
  const rawSystemPrompt =
    typeof parsed.systemPrompt === 'string'
      ? parsed.systemPrompt.trim()
      : typeof parsed.system_prompt === 'string'
        ? parsed.system_prompt.trim()
        : '';
  const rawFirstMessage =
    typeof parsed.firstMessage === 'string'
      ? parsed.firstMessage.trim()
      : typeof parsed.first_message === 'string'
        ? parsed.first_message.trim()
        : typeof parsed.first_mes === 'string'
          ? parsed.first_mes.trim()
          : '';

  if (!rawName && !rawTagline && !rawSystemPrompt && !rawFirstMessage) {
    throw new Error('模型返回的 JSON 缺少有效的角色核心字段');
  }

  const name =
    rawName ||
    request.fileName
      ?.replace(/\.[^.]+$/, '')
      .replace(/[_-]?人物设定集?.*$/, '')
      .trim() ||
    '未命名角色';

  const appearanceTags = request.generateAppearanceTags
    ? normalizeStringList(parsed.appearanceTags ?? parsed.appearance_tags)
    : [];

  const rawWorldInfo = Array.isArray(parsed.worldInfo)
    ? parsed.worldInfo
    : Array.isArray(parsed.world_info)
      ? parsed.world_info
      : [];

  const worldInfo: WorldInfoDraft[] = request.generateWorldInfo
    ? rawWorldInfo
        .map((item) => {
          const rec = (item && typeof item === 'object' ? item : {}) as Record<string, unknown>;
          const content = typeof rec.content === 'string' ? rec.content.trim() : '';
          if (!content) return null;
          return {
            title:
              typeof rec.title === 'string' && rec.title.trim()
                ? rec.title.trim()
                : '世界观词条',
            keywords: normalizeStringList(rec.keywords),
            content,
          };
        })
        .filter((item): item is WorldInfoDraft => item !== null)
    : [];

  const genUserPersona = request.generateUserPersona ?? true;
  const rawUserPersonaName =
    typeof parsed.userPersonaName === 'string'
      ? parsed.userPersonaName.trim()
      : typeof parsed.user_persona_name === 'string'
        ? parsed.user_persona_name.trim()
        : '';
  const rawUserPersona =
    typeof parsed.userPersona === 'string'
      ? parsed.userPersona.trim()
      : typeof parsed.user_persona === 'string'
        ? parsed.user_persona.trim()
        : '';

  const rawLowTierPrompt =
    typeof parsed.lowTierPrompt === 'string'
      ? parsed.lowTierPrompt.trim()
      : typeof parsed.low_tier_prompt === 'string'
        ? parsed.low_tier_prompt.trim()
        : '';

  const now = Date.now();
  const card: CharacterCard = {
    id: `char-${now}`,
    name,
    avatar: '',
    tagline: rawTagline || `${name} · 智能体精炼角色`,
    systemPrompt:
      rawSystemPrompt || `你是${name}，请保持角色性格与语气，自然地与用户展开互动。`,
    lowTierPrompt: (request.generateLowTierPrompt ?? true) ? rawLowTierPrompt : '',
    firstMessage:
      rawFirstMessage ||
      `*${name}轻轻抬起视线，唇角扬起一丝温和的弧度。*\n「终于等到你了，今天想从哪一段故事开始？」`,
    appearanceTags,
    worldInfoIds: worldInfo.map((_, i) => `wi-draft-${now}-${i}`),
    referenceImages: [],
    userPersonaName: genUserPersona ? rawUserPersonaName || '同行者' : '',
    userPersona: genUserPersona
      ? rawUserPersona ||
        `与${name}处于同一世界观下的重要同行者，性格自然克制，擅长倾听与推进剧情互动。`
      : '',
    createdAt: now,
    updatedAt: now,
  };

  const agentSteps = [
    '1. 解析设定文档并组装智能体设计请求',
    `2. 通过模型网关（${modelUsed}）生成角色人设与系统提示词`,
    appearanceTags.length > 0
      ? `3. 提炼 ${appearanceTags.length} 个外观生图标签并回填`
      : '3. 已按选项跳过外观生图词提炼',
    worldInfo.length > 0
      ? `4. 生成开场白、拆解 ${worldInfo.length} 条世界书词条并回填预览表单`
      : '4. 生成角色开场白并回填预览表单',
  ];
  if (request.refineInstruction?.trim()) {
    agentSteps.push(`5. 已应用微调指令：${request.refineInstruction.trim()}`);
  }

  return {
    card,
    worldInfo,
    agentSteps,
    usedLlm: true,
    modelUsed,
  };
}

async function requestProviderGatewayCompletion(
  provider: ProviderConfig,
  apiKey: string,
  systemPrompt: string,
  userPrompt: string,
): Promise<{ content: string; modelUsed: string }> {
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), 60_000);

  try {
    if (provider.kind === 'gemini') {
      let base = provider.baseUrl.trim().replace(/\/+$/, '');
      if (!base) {
        base = 'https://generativelanguage.googleapis.com/v1beta';
      } else if (!/\/v1(?:beta|alpha)?$/i.test(base)) {
        base = `${base}/v1beta`;
      }
      const endpoint = `${base}/models/${encodeURIComponent(provider.model)}:generateContent?key=${encodeURIComponent(apiKey)}`;
      const body: Record<string, unknown> = {
        systemInstruction: { parts: [{ text: systemPrompt }] },
        contents: [{ role: 'user', parts: [{ text: userPrompt }] }],
        generationConfig: {
          temperature: 0.5,
          maxOutputTokens: 4096,
        },
      };
      if (provider.safetyBlockNone) {
        body.safetySettings = [
          'HARM_CATEGORY_HARASSMENT',
          'HARM_CATEGORY_HATE_SPEECH',
          'HARM_CATEGORY_SEXUALLY_EXPLICIT',
          'HARM_CATEGORY_DANGEROUS_CONTENT',
        ].map((category) => ({ category, threshold: 'BLOCK_NONE' }));
      }
      const resp = await fetch(endpoint, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(body),
        signal: controller.signal,
      });
      if (!resp.ok) {
        const errText = await resp.text().catch(() => '');
        throw new Error(`HTTP ${resp.status} ${errText.slice(0, 180)}`.trim());
      }
      const data = (await resp.json()) as {
        candidates?: Array<{
          content?: { parts?: Array<{ text?: string }> };
        }>;
      };
      const text =
        data.candidates?.[0]?.content?.parts
          ?.map((p) => p.text ?? '')
          .join('') ?? '';
      if (!text.trim()) {
        throw new Error('Gemini 网关返回空内容');
      }
      return { content: text, modelUsed: provider.model };
    }

    const base = provider.baseUrl.trim().replace(/\/+$/, '');
    const endpoint = base.endsWith('/chat/completions')
      ? base
      : `${base}/chat/completions`;
    const headers: Record<string, string> = {
      'Content-Type': 'application/json',
    };
    if (apiKey) {
      headers.Authorization = `Bearer ${apiKey}`;
    }
    const resp = await fetch(endpoint, {
      method: 'POST',
      headers,
      body: JSON.stringify({
        model: provider.model,
        messages: [
          { role: 'system', content: systemPrompt },
          { role: 'user', content: userPrompt },
        ],
        temperature: 0.5,
        max_tokens: 4096,
        stream: false,
      }),
      signal: controller.signal,
    });
    if (!resp.ok) {
      const errText = await resp.text().catch(() => '');
      throw new Error(`HTTP ${resp.status} ${errText.slice(0, 180)}`.trim());
    }
    const data = (await resp.json()) as {
      model?: string;
      choices?: Array<{ message?: { content?: string } }>;
    };
    const text = data.choices?.[0]?.message?.content ?? '';
    if (!text.trim()) {
      throw new Error('OpenAI 兼容网关返回空内容');
    }
    return {
      content: text,
      modelUsed: data.model || provider.model,
    };
  } finally {
    clearTimeout(timer);
  }
}

export async function generateCharacterFromDoc(
  request: CharacterDraftRequest,
): Promise<CharacterDraftResult> {
  if (!request.sourceText.trim()) {
    throw new Error('请先上传设定文档或输入角色设定文本');
  }

  if (isTauriRuntime()) {
    return invoke<CharacterDraftResult>('generate_character_from_doc', { request });
  }

  const candidates = [...demoProviders]
    .filter((p) => p.enabled)
    .sort((a, b) => a.priority - b.priority)
    .map((p) => {
      const storedKey = (demoApiKeys[p.id] ?? '').trim();
      const realKey = storedKey && storedKey !== 'demo-configured' ? storedKey : '';
      return { provider: p, apiKey: realKey };
    })
    .filter(
      ({ provider, apiKey }) =>
        Boolean(apiKey) || isLocalProviderBaseUrl(provider.baseUrl),
    );

  if (candidates.length === 0) {
    throw new Error(
      '未检测到可用的模型网关节点，请先在「设置 → API 设置」中启用供应商并填写有效 API Key（本地 Ollama 等本地节点无需密钥）',
    );
  }

  const { systemPrompt, userPrompt } = buildCharacterAgentMessages(request);
  let lastError: string | null = null;

  for (const { provider, apiKey } of candidates) {
    try {
      const completion = await requestProviderGatewayCompletion(
        provider,
        apiKey,
        systemPrompt,
        userPrompt,
      );
      return parseCharacterDraftResponse(
        completion.content,
        request,
        completion.modelUsed,
      );
    } catch (err) {
      lastError = `${provider.name}: ${err instanceof Error ? err.message : String(err)}`;
    }
  }

  throw new Error(`模型网关生成智能解析失败：${lastError ?? '所有节点均不可用'}`);
}

export async function generateUserPersona(request: {
  characterName: string;
  tagline?: string;
  systemPrompt?: string;
  sourceText?: string;
}): Promise<import('../types/models').UserPersonaDraftResult> {
  if (!request.characterName.trim() && !(request.systemPrompt ?? '').trim()) {
    throw new Error('请先填写角色名称或角色设定后再生成用户人设');
  }

  if (isTauriRuntime()) {
    return invoke<import('../types/models').UserPersonaDraftResult>(
      'generate_user_persona',
      {
        request: {
          characterName: request.characterName,
          tagline: request.tagline ?? '',
          systemPrompt: request.systemPrompt ?? '',
          sourceText: request.sourceText ?? null,
        },
      },
    );
  }

  const candidates = [...demoProviders]
    .filter((p) => p.enabled)
    .sort((a, b) => a.priority - b.priority)
    .map((p) => {
      const storedKey = (demoApiKeys[p.id] ?? '').trim();
      const realKey = storedKey && storedKey !== 'demo-configured' ? storedKey : '';
      return { provider: p, apiKey: realKey };
    })
    .filter(
      ({ provider, apiKey }) =>
        Boolean(apiKey) || isLocalProviderBaseUrl(provider.baseUrl),
    );

  if (candidates.length === 0) {
    const charName = request.characterName.trim() || '该角色';
    return {
      userPersonaName: '同行者',
      userPersona: `与${charName}相识并肩而行的搭档，性格沉稳细心，能够自然融入${charName}所处的世界观并推动日常与剧情互动。`,
      modelUsed: '本地默认模板',
    };
  }

  const sysPrompt = `你是一名专业的 AI 角色扮演世界观与主角人设设计师。
请根据给定的角色设定（以及可选的设定文档），为与该角色互动的用户（User）构思一个最契合、有代入感的「用户人设」。
你必须严格只输出一个合法的 JSON 对象（不要输出 <think> 或多余解释文字），格式如下：
{
  "userPersonaName": "用户在故事中扮演的称呼或身份名（2~12字）",
  "userPersona": "用户的详细人设描述：包含身份背景、性格特点、与当前角色的关系以及互动基调（100~220字）"
}`;
  const userParts = [`目标角色名称：${request.characterName.trim()}`];
  if (request.tagline?.trim()) userParts.push(`角色定位：${request.tagline.trim()}`);
  if (request.systemPrompt?.trim()) {
    userParts.push(`角色系统提示词：\n${request.systemPrompt.trim()}`);
  }
  if (request.sourceText?.trim()) {
    userParts.push(`补充参考文档：\n${request.sourceText.trim()}`);
  }

  let lastError: string | null = null;
  for (const { provider, apiKey } of candidates) {
    try {
      const completion = await requestProviderGatewayCompletion(
        provider,
        apiKey,
        sysPrompt,
        userParts.join('\n\n'),
      );
      const cleaned = extractBalancedJsonObject(stripThinkBlocks(completion.content));
      if (!cleaned) throw new Error('未在模型响应中找到有效的 JSON 对象');
      const parsed = JSON.parse(cleaned) as Record<string, unknown>;
      const userPersonaName =
        typeof parsed.userPersonaName === 'string' && parsed.userPersonaName.trim()
          ? parsed.userPersonaName.trim()
          : typeof parsed.user_persona_name === 'string' && parsed.user_persona_name.trim()
            ? parsed.user_persona_name.trim()
            : '同行者';
      const userPersona =
        typeof parsed.userPersona === 'string' && parsed.userPersona.trim()
          ? parsed.userPersona.trim()
          : typeof parsed.user_persona === 'string' && parsed.user_persona.trim()
            ? parsed.user_persona.trim()
            : `与${request.characterName.trim()}处于同一世界观下的重要同行者。`;
      return {
        userPersonaName,
        userPersona,
        modelUsed: completion.modelUsed,
      };
    } catch (err) {
      lastError = `${provider.name}: ${err instanceof Error ? err.message : String(err)}`;
    }
  }
  throw new Error(`生成用户人设失败：${lastError ?? '所有节点均不可用'}`);
}

export async function testProviderConnection(
  config: ProviderConfig,
  apiKey?: string,
): Promise<ProviderTestResult> {
  if (isTauriRuntime()) {
    return invoke<ProviderTestResult>('test_provider_connection', {
      config,
      apiKey: apiKey ?? null,
    });
  }

  const started = performance.now();
  await new Promise((resolve) => setTimeout(resolve, 260));
  const latencyMs = Math.max(24, Math.round(performance.now() - started));

  const trimmedUrl = config.baseUrl.trim();
  if (!/^https?:\/\/.+/.test(trimmedUrl)) {
    return {
      ok: false,
      latencyMs,
      message: 'Endpoint 地址格式无效，需以 http:// 或 https:// 开头',
    };
  }
  if (!config.model.trim()) {
    return {
      ok: false,
      latencyMs,
      message: '请填写有效的模型名称（Model ID）',
    };
  }

  const isLocal =
    trimmedUrl.includes('127.0.0.1') || trimmedUrl.includes('localhost');
  const effectiveKey = apiKey?.trim() || (hasDemoApiKey(config.id) ? 'demo' : '');

  if (!isLocal && !effectiveKey) {
    return {
      ok: false,
      latencyMs,
      message: '尚未配置 API Key，请先填写并保存密钥',
    };
  }

  return {
    ok: true,
    latencyMs: isLocal ? 42 : 340,
    message: isLocal
      ? `本地服务校验通过（${config.model}）`
      : `节点校验通过 · ${config.model}${config.safetyBlockNone ? ' · BLOCK_NONE 就绪' : ''}`,
  };
}

// In-memory demo Vault & Consistency state for browser preview
let demoVaultUnlocked = true;
let demoVaultPassword: string | null = null;
let demoConsistencyConfig: ConsistencyWorkflowConfig = {
  ...DEFAULT_CONSISTENCY_CONFIG,
  profiles: DEFAULT_CONSISTENCY_CONFIG.profiles.map((p) => ({ ...p })),
};

function currentDemoVaultStatus(): VaultStatus {
  const secretCount = Object.values(demoApiKeys).filter(Boolean).length;
  return {
    initialized: true,
    unlocked: demoVaultUnlocked,
    hasMasterPassword: Boolean(demoVaultPassword),
    secretCount,
    cipher: 'XChaCha20-Poly1305',
    kdf: demoVaultPassword ? 'argon2id' : 'deviceKey',
    vaultPath: 'AppLocalData/mellowlight/secrets.mlvault',
  };
}

export async function getVaultStatus(): Promise<VaultStatus> {
  if (isTauriRuntime()) {
    return invoke<VaultStatus>('get_vault_status');
  }
  return currentDemoVaultStatus();
}

export async function unlockVault(passphrase: string): Promise<VaultStatus> {
  if (isTauriRuntime()) {
    return invoke<VaultStatus>('unlock_vault', { passphrase });
  }
  if (demoVaultPassword && passphrase !== demoVaultPassword) {
    throw new Error('主密码不正确，无法解密密钥库');
  }
  demoVaultUnlocked = true;
  return currentDemoVaultStatus();
}

export async function lockVault(): Promise<VaultStatus> {
  if (isTauriRuntime()) {
    return invoke<VaultStatus>('lock_vault');
  }
  demoVaultUnlocked = false;
  return currentDemoVaultStatus();
}

export async function setVaultMasterPassword(
  currentPassphrase?: string | null,
  newPassphrase?: string | null,
): Promise<VaultStatus> {
  if (isTauriRuntime()) {
    return invoke<VaultStatus>('set_vault_master_password', {
      currentPassphrase: currentPassphrase ?? null,
      newPassphrase: newPassphrase ?? null,
    });
  }
  if (demoVaultPassword && currentPassphrase !== demoVaultPassword) {
    throw new Error('当前主密码验证失败');
  }
  const trimmed = newPassphrase?.trim();
  demoVaultPassword = trimmed ? trimmed : null;
  demoVaultUnlocked = true;
  return currentDemoVaultStatus();
}

export async function exportEncryptedVault(): Promise<string> {
  if (isTauriRuntime()) {
    return invoke<string>('export_encrypted_vault');
  }
  if (!demoVaultUnlocked) {
    throw new Error('密钥库已锁定，请先解锁后再导出');
  }
  const envelope = {
    version: 1,
    cipher: 'XChaCha20-Poly1305',
    kdf: demoVaultPassword ? 'argon2id' : 'deviceKey',
    saltB64: btoa('mellowlight-demo-salt-16b'),
    nonceB64: btoa('mellowlight-demo-nonce-24bytes'),
    ciphertextB64: btoa(
      unescape(encodeURIComponent(JSON.stringify(demoApiKeys))),
    ),
    updatedAt: Date.now(),
  };
  return JSON.stringify(envelope, null, 2);
}

export async function importEncryptedVault(
  envelopeJson: string,
  passphrase?: string | null,
): Promise<VaultStatus> {
  if (isTauriRuntime()) {
    return invoke<VaultStatus>('import_encrypted_vault', {
      envelopeJson,
      passphrase: passphrase ?? null,
    });
  }
  let parsed: Record<string, unknown>;
  try {
    parsed = JSON.parse(envelopeJson) as Record<string, unknown>;
  } catch {
    throw new Error('无效的 .mlvault 加密包 JSON');
  }
  if (parsed.kdf === 'argon2id' && !passphrase?.trim()) {
    throw new Error('该 .mlvault 包受 Argon2id 主密码保护，请输入解锁密码');
  }
  if (typeof parsed.ciphertextB64 === 'string') {
    try {
      const decoded = JSON.parse(
        decodeURIComponent(escape(atob(parsed.ciphertextB64))),
      ) as Record<string, string>;
      Object.assign(demoApiKeys, decoded);
    } catch {
      // keep existing demo keys if envelope came from native binary ciphertext
    }
  }
  if (passphrase?.trim()) {
    demoVaultPassword = passphrase.trim();
  }
  demoVaultUnlocked = true;
  return currentDemoVaultStatus();
}

export async function getConsistencyConfig(): Promise<ConsistencyWorkflowConfig> {
  if (isTauriRuntime()) {
    const cfg = await invoke<ConsistencyWorkflowConfig>('get_consistency_config');
    return {
      ...cfg,
      modelOverrides: cfg.modelOverrides ?? [],
    };
  }
  return {
    ...demoConsistencyConfig,
    profiles: demoConsistencyConfig.profiles.map((p) => ({ ...p })),
    modelOverrides: (demoConsistencyConfig.modelOverrides ?? []).map((o) => ({ ...o })),
  };
}

export async function updateConsistencyConfig(
  config: ConsistencyWorkflowConfig,
): Promise<ConsistencyWorkflowConfig> {
  const payload: ConsistencyWorkflowConfig = {
    ...config,
    modelOverrides: config.modelOverrides ?? [],
  };
  if (isTauriRuntime()) {
    const saved = await invoke<ConsistencyWorkflowConfig>('update_consistency_config', {
      config: payload,
    });
    return { ...saved, modelOverrides: saved.modelOverrides ?? [] };
  }
  demoConsistencyConfig = {
    ...payload,
    profiles: payload.profiles.map((p) => ({ ...p })),
    modelOverrides: payload.modelOverrides.map((o) => ({ ...o })),
  };
  return {
    ...demoConsistencyConfig,
    profiles: demoConsistencyConfig.profiles.map((p) => ({ ...p })),
    modelOverrides: demoConsistencyConfig.modelOverrides.map((o) => ({ ...o })),
  };
}

function detectDemoModelFamily(provider?: ProviderConfig): ModelFamily {
  if (!provider) return 'gemini';
  if (provider.kind === 'gemini') return 'gemini';
  const hay = `${provider.name} ${provider.model} ${provider.baseUrl}`.toLowerCase();
  if (hay.includes('deepseek')) return 'deepSeek';
  if (hay.includes('claude') || hay.includes('anthropic')) return 'claude';
  if (hay.includes('127.0.0.1') || hay.includes('localhost') || hay.includes('ollama')) {
    return 'localOllama';
  }
  if (hay.includes('gpt') || hay.includes('openai')) return 'openAi';
  return 'generic';
}

export async function previewConsistencyWorkflow(options?: {
  providerId?: string;
  modelId?: string;
  characterId?: string;
  sampleRawOutput?: string;
}): Promise<ConsistencyPreviewResult> {
  if (isTauriRuntime()) {
    return invoke<ConsistencyPreviewResult>('preview_consistency_workflow', {
      providerId: options?.providerId ?? null,
      modelId: options?.modelId ?? null,
      characterId: options?.characterId ?? null,
      sampleRawOutput: options?.sampleRawOutput ?? null,
    });
  }

  const baseProvider =
    (options?.providerId
      ? demoProviders.find((p) => p.id === options.providerId)
      : undefined) ??
    [...demoProviders]
      .filter((p) => p.enabled)
      .sort((a, b) => a.priority - b.priority)[0] ??
    demoProviders[0];

  const effectiveModelId = options?.modelId?.trim() || baseProvider?.model || '未配置模型';
  const activeProvider: ProviderConfig | undefined = baseProvider
    ? { ...baseProvider, model: effectiveModelId }
    : undefined;

  const family = detectDemoModelFamily(activeProvider);
  const familyProfile =
    demoConsistencyConfig.profiles.find((p) => p.family === family) ??
    demoConsistencyConfig.profiles[0];

  const scopedKey = `${activeProvider?.id ?? 'default'}::${effectiveModelId}`;
  const override =
    (demoConsistencyConfig.modelOverrides ?? []).find((o) => o.modelKey === scopedKey) ??
    (demoConsistencyConfig.modelOverrides ?? []).find((o) => o.modelKey === effectiveModelId);

  const temperatureOffset =
    override?.temperatureOffset ?? familyProfile?.temperatureOffset ?? 0;
  const injectAnchor =
    override?.injectPostHistoryAnchor ?? familyProfile?.injectPostHistoryAnchor ?? true;
  const preferXml =
    override?.preferXmlSections ?? familyProfile?.preferXmlSections ?? false;
  const stripThink =
    demoConsistencyConfig.stripThinkBlocks &&
    (override?.stripThinkTags ?? familyProfile?.stripThinkTags ?? true);
  const customPrompt = override?.customPrompt?.trim() ?? '';

  const character =
    demoCharacters.find((c) => c.id === options?.characterId) ?? demoCharacters[0];
  const charName = character?.name ?? '示例角色';

  const lengthHint =
    demoConsistencyConfig.targetLength === 'short'
      ? '精简紧凑 (120-200字)'
      : demoConsistencyConfig.targetLength === 'detailed'
        ? '细腻沉浸 (350-550字)'
        : '适中自然 (200-350字)';
  const quoteHint =
    demoConsistencyConfig.quoteStyle === 'cornerBrackets'
      ? '使用「直角引号」包裹对白'
      : demoConsistencyConfig.quoteStyle === 'doubleQuotes'
        ? '使用“双引号”包裹对白'
        : '保持原文引号格式';

  const customSectionXml = customPrompt
    ? `\n  <model_tuning model="${effectiveModelId}">${customPrompt}</model_tuning>`
    : '';
  const customSectionMd = customPrompt
    ? `\n\n### 模型专属微调指令（${effectiveModelId}）\n${customPrompt}`
    : '';

  const compiledSystemExcerpt = preferXml
    ? `<mellowlight_contract>\n  <character>${charName}</character>\n  <model>${effectiveModelId}</model>\n  <language>${demoConsistencyConfig.enforceLanguage}</language>\n  <length>${lengthHint}</length>\n  <dialogue_style>${quoteHint}</dialogue_style>\n  <rules>${demoConsistencyConfig.forbidOoc ? '禁止OOC与代写用户动作' : '标准RP'}</rules>${customSectionXml}\n</mellowlight_contract>`
    : `【统一人设契约 · ${charName} (${effectiveModelId})】\n- 输出语言：${demoConsistencyConfig.enforceLanguage}\n- 篇幅目标：${lengthHint}\n- 引号规范：${quoteHint}\n- 深度-1 锚点：${injectAnchor ? '已注入角色口吻巩固锚点' : '未注入'}${customSectionMd}`;

  const rawSample =
    options?.sampleRawOutput?.trim() ||
    `<think>用户看起来有点累，需要保持${charName}的语气，不要代写用户的动作。</think>\n${charName}：“外面雨还没停呢，先喝口热拿铁暖暖手吧。”`;

  let normalized = rawSample;
  const appliedRules: string[] = [];
  let strippedThink = false;
  let repaired = false;

  if (stripThink && /<think>[\s\S]*?<\/think>/i.test(normalized)) {
    normalized = normalized.replace(/<think>[\s\S]*?<\/think>\s*/gi, '');
    strippedThink = true;
    appliedRules.push('已剥离 <think> 推理块');
  }
  if (demoConsistencyConfig.stripSpeakerPrefix) {
    const prefixRe = new RegExp(`^${charName}\\s*[：:]\\s*`);
    if (prefixRe.test(normalized)) {
      normalized = normalized.replace(prefixRe, '');
      repaired = true;
      appliedRules.push(`已剥离「${charName}：」说话人前缀`);
    }
  }
  if (demoConsistencyConfig.quoteStyle === 'cornerBrackets' && /[“”]/.test(normalized)) {
    normalized = normalized.replace(/“/g, '「').replace(/”/g, '」');
    repaired = true;
    appliedRules.push('对白引号已统一为「直角引号」');
  } else if (demoConsistencyConfig.quoteStyle === 'doubleQuotes' && /[「」]/.test(normalized)) {
    normalized = normalized.replace(/「/g, '“').replace(/」/g, '”');
    repaired = true;
    appliedRules.push('对白引号已统一为“双引号”');
  }
  if (demoConsistencyConfig.forbidOoc) {
    appliedRules.push('通过 OOC / 代写用户防线审计');
  }
  if (customPrompt) {
    appliedRules.push(`已注入专属微调 (${override?.templateId ?? 'custom'})`);
  }

  const baseTemp = 0.85;
  const calibratedTemperature = Number(
    Math.max(0.1, Math.min(1.5, baseTemp + temperatureOffset)).toFixed(2),
  );

  return {
    family,
    providerName: `${activeProvider?.name ?? '本地预览'} · ${effectiveModelId}`,
    calibratedTemperature,
    injectedAnchor: injectAnchor,
    compiledSystemExcerpt,
    sampleNormalizedOutput: normalized.trim(),
    report: {
      family,
      score: demoConsistencyConfig.enabled ? 96 : 78,
      appliedRules,
      warnings: [],
      strippedThink,
      repaired,
    },
  };
}

const DEMO_MODEL_TIER_STORAGE_KEY = 'aura_rp_model_tiers_v1';

function cloneModelTierConfig(cfg: ModelTierRoutingConfig): ModelTierRoutingConfig {
  return {
    enabled: cfg.enabled,
    highTier: (cfg.highTier ?? []).map((item) => ({ ...item })),
    lowTier: (cfg.lowTier ?? []).map((item) => ({ ...item })),
    fallbackLowToHigh: cfg.fallbackLowToHigh ?? true,
    fallbackHighToLow: cfg.fallbackHighToLow ?? true,
    taskPolicy: {
      ...DEFAULT_MODEL_TIER_CONFIG.taskPolicy,
      ...(cfg.taskPolicy ?? {}),
    },
  };
}

let demoModelTierConfig: ModelTierRoutingConfig = (() => {
  if (typeof window !== 'undefined' && window.localStorage) {
    try {
      const raw = window.localStorage.getItem(DEMO_MODEL_TIER_STORAGE_KEY);
      if (raw) {
        return cloneModelTierConfig(JSON.parse(raw) as ModelTierRoutingConfig);
      }
    } catch {
      // ignore malformed local cache
    }
  }
  return cloneModelTierConfig(DEFAULT_MODEL_TIER_CONFIG);
})();

export async function getModelTierConfig(): Promise<ModelTierRoutingConfig> {
  if (isTauriRuntime()) {
    const cfg = await invoke<ModelTierRoutingConfig>('get_model_tier_config');
    return cloneModelTierConfig(cfg);
  }
  return cloneModelTierConfig(demoModelTierConfig);
}

export async function updateModelTierConfig(
  config: ModelTierRoutingConfig,
): Promise<ModelTierRoutingConfig> {
  const payload = cloneModelTierConfig(config);
  if (isTauriRuntime()) {
    const saved = await invoke<ModelTierRoutingConfig>('update_model_tier_config', {
      config: payload,
    });
    return cloneModelTierConfig(saved);
  }
  demoModelTierConfig = payload;
  if (typeof window !== 'undefined' && window.localStorage) {
    try {
      window.localStorage.setItem(DEMO_MODEL_TIER_STORAGE_KEY, JSON.stringify(payload));
    } catch {
      // ignore storage quota errors
    }
  }
  return cloneModelTierConfig(demoModelTierConfig);
}

export async function autoTuneLowTierModel(
  request: AutoTuneModelRequest,
): Promise<AutoTuneModelResult> {
  if (isTauriRuntime()) {
    return invoke<AutoTuneModelResult>('auto_tune_low_tier_model', { request });
  }

  const feedback = request.feedback.trim() || '提升日常扮演自然度与防 OOC 稳定性';
  const modelKey = `${request.providerId}::${request.modelId}`;
  const existing = (demoConsistencyConfig.modelOverrides ?? []).find(
    (o) => o.modelKey === modelKey || o.modelKey === request.modelId,
  );
  const needsConcise = /啰嗦|太长|短/.test(feedback);
  const needsStrict = /ooc|跳戏|替我|抢话|客服/i.test(feedback);
  const profile = {
    modelKey,
    templateId: 'high_tier_tuned',
    historyTokenBudget: existing?.historyTokenBudget,
    customPrompt: [
      `针对问题「${feedback.slice(0, 48)}」的定向修正：`,
      needsConcise
        ? '1. 保持口语短句节奏，每轮控制在 2~4 句内。'
        : '1. 保持动作神态与对话自然交织，避免书面总结腔。',
      needsStrict
        ? '2. 严格锁定角色第一人称视角，严禁替用户行动或代写台词。'
        : '2. 紧扣角色设定与当前语境直接回应。',
    ].join('\n'),
    temperatureOffset: needsStrict ? -0.1 : existing?.temperatureOffset ?? -0.05,
    injectPostHistoryAnchor: true,
    stripThinkTags: existing?.stripThinkTags ?? true,
    preferXmlSections: existing?.preferXmlSections ?? false,
    maxTokensScale: needsConcise ? 0.8 : existing?.maxTokensScale ?? 1.0,
  };
  return {
    profile,
    rationale: '已根据反馈问题生成定向约束并开启 Depth-1 后置人设锚点（演示预览）。',
    highTierModelUsed: demoModelTierConfig.highTier[0]?.modelId ?? 'High-Tier Demo',
  };
}

export async function compileCharacterLowTierGuide(
  characterId: string,
  feedback?: string | null,
): Promise<CharacterCard> {
  if (isTauriRuntime()) {
    return invoke<CharacterCard>('compile_character_low_tier_guide', {
      characterId,
      feedback: feedback ?? null,
    });
  }

  const idx = demoCharacters.findIndex((c) => c.id === characterId);
  if (idx < 0) {
    throw new Error(`未找到角色：${characterId}`);
  }
  const target = demoCharacters[idx];
  const guideLines = [
    `【${target.name} · 低档执行铁律】`,
    `1. 性格与语气：紧扣「${target.tagline || target.name}」口吻，保持自然口语与动作穿插。`,
    '2. 边界禁区：严禁跳出角色说教，严禁代替用户做决定或描写用户台词。',
    '3. 格式规范：使用「」包裹对白，避免输出 <think> 或说话人前缀。',
  ];
  if (feedback?.trim()) {
    guideLines.push(`4. 专项修正：${feedback.trim()}`);
  }
  const updated: CharacterCard = {
    ...target,
    lowTierPrompt: guideLines.join('\n'),
    updatedAt: Date.now(),
  };
  demoCharacters[idx] = updated;
  return { ...updated };
}

const SHORT_TERM_MEMORY_MAX_BYTES = 64 * 1024 * 1024;
const LONG_TERM_MEMORY_MAX_BYTES = 16 * 1024 * 1024;
const demoTextEncoder = new TextEncoder();

const demoMemories: Record<string, MemoryEntry[]> = {};

function estimateMemoryBytes(entry: MemoryEntry): number {
  const payload = `${entry.title}\n${entry.keywords.join(',')}\n${entry.content}`;
  return demoTextEncoder.encode(payload).byteLength;
}

function cloneMemoryEntry(entry: MemoryEntry): MemoryEntry {
  return {
    ...entry,
    keywords: [...entry.keywords],
  };
}

function computeDemoMemoryStats(entries: MemoryEntry[]): MemoryBudgetStats {
  let shortTermCount = 0;
  let shortTermBytes = 0;
  let longTermCount = 0;
  let longTermBytes = 0;

  for (const entry of entries) {
    const bytes = estimateMemoryBytes(entry);
    if (entry.tier === 'shortTerm') {
      shortTermCount += 1;
      shortTermBytes += bytes;
    } else {
      longTermCount += 1;
      longTermBytes += bytes;
    }
  }

  return {
    shortTermCount,
    shortTermBytes,
    shortTermMaxBytes: SHORT_TERM_MEMORY_MAX_BYTES,
    longTermCount,
    longTermBytes,
    longTermMaxBytes: LONG_TERM_MEMORY_MAX_BYTES,
  };
}

function pruneTierInPlace(
  entries: MemoryEntry[],
  tier: MemoryTier,
  maxBytes: number,
): MemoryEntry[] {
  const matching = entries.filter((e) => e.tier === tier);
  const others = entries.filter((e) => e.tier !== tier);
  let total = matching.reduce((sum, e) => sum + estimateMemoryBytes(e), 0);

  if (total <= maxBytes) {
    return entries;
  }

  // Keep pinnedCore first, then higher importance and newer updates
  const sorted = [...matching].sort((a, b) => {
    if (a.pinnedCore !== b.pinnedCore) return a.pinnedCore ? 1 : -1;
    if (a.importance !== b.importance) return a.importance - b.importance;
    return a.updatedAt - b.updatedAt;
  });

  const droppedIds = new Set<string>();
  for (const candidate of sorted) {
    if (total <= maxBytes) break;
    if (candidate.pinnedCore) continue;
    droppedIds.add(candidate.id);
    total -= estimateMemoryBytes(candidate);
  }

  return [...others, ...matching.filter((e) => !droppedIds.has(e.id))];
}

export async function listSessionMemories(
  sessionId: string,
  tier?: MemoryTier,
): Promise<MemoryEntry[]> {
  if (isTauriRuntime()) {
    return invoke<MemoryEntry[]>('list_session_memories', {
      sessionId,
      tier: tier ?? null,
    });
  }

  const list = demoMemories[sessionId] ?? [];
  return list
    .filter((entry) => !tier || entry.tier === tier)
    .sort((a, b) => {
      if (a.pinnedCore !== b.pinnedCore) return a.pinnedCore ? -1 : 1;
      return b.updatedAt - a.updatedAt;
    })
    .map(cloneMemoryEntry);
}

export async function getMemoryBudgetStats(
  sessionId: string,
): Promise<MemoryBudgetStats> {
  if (isTauriRuntime()) {
    return invoke<MemoryBudgetStats>('get_memory_budget_stats', { sessionId });
  }
  return computeDemoMemoryStats(demoMemories[sessionId] ?? []);
}

export async function consolidateSessionMemories(
  sessionId: string,
): Promise<MemoryBudgetStats> {
  if (isTauriRuntime()) {
    return invoke<MemoryBudgetStats>('consolidate_session_memories', {
      sessionId,
    });
  }

  const sess = demoSessions.find((s) => s.id === sessionId);
  const characterId = sess?.characterId ?? 'unknown';
  const msgs = demoMessages[sessionId] ?? [];
  const existing = demoMemories[sessionId] ?? [];
  const lastCoveredTs = existing.reduce(
    (maxTs, item) => Math.max(maxTs, item.sourceEndTs),
    0,
  );
  const uncompacted = msgs.filter((m) => m.createdAt > lastCoveredTs);

  let next = [...existing];
  if (uncompacted.length > 0) {
    const now = Date.now();
    const snippets = uncompacted
      .slice(-6)
      .map((m) => {
        const text =
          m.branches[m.activeBranch]?.content ?? m.branches[0]?.content ?? '';
        const roleLabel = m.role === 'user' ? '用户' : '角色';
        return `${roleLabel}: ${text.replace(/\s+/g, ' ').slice(0, 64)}`;
      })
      .join(' | ');
    const startTs = uncompacted[0].createdAt;
    const endTs = uncompacted[uncompacted.length - 1].createdAt;
    next.push({
      id: `mem-demo-${now}`,
      sessionId,
      characterId,
      tier: 'shortTerm',
      title: `剧情阶段摘要 (${uncompacted.length} 条消息)`,
      keywords: [sess?.title ?? '对话', '阶段摘要'],
      content: snippets,
      importance: uncompacted.length >= 4 ? 75 : 55,
      pinnedCore: false,
      sourceStartTs: startTs,
      sourceEndTs: endTs,
      tokenEstimate: Math.max(16, Math.ceil(snippets.length / 2)),
      createdAt: now,
      updatedAt: now,
    });
  }

  // Promote eligible short-term entries (importance >= 70) to longTerm
  next = next.map((entry) =>
    entry.tier === 'shortTerm' && entry.importance >= 70
      ? { ...entry, tier: 'longTerm', updatedAt: Date.now() }
      : entry,
  );
  next = pruneTierInPlace(next, 'shortTerm', SHORT_TERM_MEMORY_MAX_BYTES);
  next = pruneTierInPlace(next, 'longTerm', LONG_TERM_MEMORY_MAX_BYTES);

  demoMemories[sessionId] = next;
  return computeDemoMemoryStats(next);
}

export async function deleteMemoryEntry(memoryId: string): Promise<void> {
  if (isTauriRuntime()) {
    return invoke<void>('delete_memory_entry', { memoryId });
  }

  for (const [sid, list] of Object.entries(demoMemories)) {
    const idx = list.findIndex((item) => item.id === memoryId);
    if (idx >= 0) {
      demoMemories[sid] = list.filter((item) => item.id !== memoryId);
      return;
    }
  }
}

export async function subscribeChatEvents(
  onChunk: (chunk: ChatChunk) => void,
  onDone: (payload: { sessionId: string; messageId: string }) => void,
): Promise<() => void> {
  if (!isTauriRuntime()) {
    return () => {};
  }
  const unlisteners: UnlistenFn[] = [];
  try {
    unlisteners.push(
      await listen<ChatChunk>('chat:chunk', (event) => {
        onChunk(event.payload);
      }),
    );
    unlisteners.push(
      await listen<{ sessionId: string; messageId: string }>('chat:done', (event) => {
        onDone(event.payload);
      }),
    );
  } catch {
    // Gracefully ignore if event capability is absent
  }
  return () => {
    for (const unlisten of unlisteners) {
      unlisten();
    }
  };
}

/**
 * Parses a SillyTavern V2 JSON file or PNG file containing a `tEXt` chunk with keyword `chara`.
 */
export async function parseSillyTavernCardFile(
  file: File,
): Promise<Partial<CharacterCard> & { worldBooks?: WorldBook[] }> {
  if (file.name.toLowerCase().endsWith('.json')) {
    const text = await file.text();
    return extractStFieldsFromJson(text);
  }

  if (file.name.toLowerCase().endsWith('.png')) {
    const buffer = await file.arrayBuffer();
    const bytes = new Uint8Array(buffer);
    const jsonText = extractPngCharaText(bytes);
    if (!jsonText) {
      throw new Error('PNG 中未找到 SillyTavern chara 元数据块');
    }
    const parsed = extractStFieldsFromJson(jsonText);
    const avatarDataUrl = await readImageFileAsDataUrl(file, 256);
    const refDataUrl = await readImageFileAsDataUrl(file, 768);
    return {
      ...parsed,
      avatar: avatarDataUrl,
      referenceImages: refDataUrl ? [refDataUrl] : [],
    };
  }

  throw new Error('仅支持 .json 或 .png 格式的 SillyTavern V2 角色卡');
}

/**
 * Reads an image file and resizes it cleanly using an offscreen canvas so
 * avatars stay <= 256px and reference images stay <= 768px.
 */
export async function readImageFileAsDataUrl(
  file: File,
  maxDim = 768,
): Promise<string> {
  const rawDataUrl = await fileToDataUrl(file);
  if (typeof document === 'undefined') return rawDataUrl;

  return new Promise((resolve) => {
    const img = new Image();
    img.onload = () => {
      const { naturalWidth: w, naturalHeight: h } = img;
      if (!w || !h || (w <= maxDim && h <= maxDim)) {
        resolve(rawDataUrl);
        return;
      }
      const scale = Math.min(maxDim / w, maxDim / h);
      const targetW = Math.max(1, Math.round(w * scale));
      const targetH = Math.max(1, Math.round(h * scale));
      const canvas = document.createElement('canvas');
      canvas.width = targetW;
      canvas.height = targetH;
      const ctx = canvas.getContext('2d');
      if (!ctx) {
        resolve(rawDataUrl);
        return;
      }
      ctx.drawImage(img, 0, 0, targetW, targetH);
      const mime = file.type === 'image/png' ? 'image/png' : 'image/jpeg';
      resolve(canvas.toDataURL(mime, 0.88));
    };
    img.onerror = () => resolve(rawDataUrl);
    img.src = rawDataUrl;
  });
}

function fileToDataUrl(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result ?? ''));
    reader.onerror = () => reject(new Error('读取图片头像失败'));
    reader.readAsDataURL(file);
  });
}

function extractStFieldsFromJson(
  rawJson: string,
): Partial<CharacterCard> & { worldBooks?: WorldBook[] } {
  const parsed = JSON.parse(rawJson) as Record<string, unknown>;
  const data = (parsed.data && typeof parsed.data === 'object'
    ? parsed.data
    : parsed) as Record<string, unknown>;

  const name = typeof data.name === 'string' && data.name.trim() ? data.name.trim() : '导入角色';
  const description = typeof data.description === 'string' ? data.description : '';
  const personality = typeof data.personality === 'string' ? data.personality : '';
  const systemPrompt =
    typeof data.system_prompt === 'string' && data.system_prompt.trim()
      ? data.system_prompt
      : [description, personality].filter(Boolean).join('\n\n');
  const firstMessage = typeof data.first_mes === 'string' ? data.first_mes : '';
  const tags = Array.isArray(data.tags)
    ? data.tags.filter((t): t is string => typeof t === 'string')
    : [];

  const rawBook = (data.character_book ?? data.characterBook) as
    | Record<string, unknown>
    | undefined;
  const rawEntries = Array.isArray(rawBook?.entries) ? rawBook.entries : [];
  const bookId = `st-world-${crypto.getRandomValues(new Uint32Array(4)).join('-')}`;
  const entries: WorldBookEntry[] = rawEntries.flatMap((value, index) => {
    if (!value || typeof value !== 'object') return [];
    const raw = value as Record<string, unknown>;
    const extensions =
      raw.extensions && typeof raw.extensions === 'object'
        ? (raw.extensions as Record<string, unknown>)
        : {};
    const stringList = (value: unknown): string[] =>
      Array.isArray(value)
        ? value.filter((item): item is string => typeof item === 'string')
        : typeof value === 'string'
          ? [value]
          : [];
    const alwaysActive = (raw.constant ?? extensions.constant) === true;
    const regex = raw.use_regex ?? raw.useRegex ?? extensions.use_regex ?? extensions.useRegex;
    const caseSensitive = raw.case_sensitive ?? extensions.case_sensitive;
    const keys = alwaysActive ? [String.raw`/[\s\S]*/`] : stringList(raw.keys);
    const content = typeof raw.content === 'string' ? raw.content : '';
    return [{
      id: `${bookId}-entry-${index}`,
      title:
        (typeof raw.comment === 'string' && raw.comment) ||
        (typeof raw.name === 'string' && raw.name) ||
        `词条 ${index + 1}`,
      keys,
      content,
      enabled: raw.enabled !== false,
      secondaryKeys: alwaysActive || raw.selective === false
        ? [] : stringList(raw.secondary_keys ?? raw.secondaryKeys),
      useRegex: alwaysActive || regex === true,
      priority:
        typeof raw.priority === 'number'
          ? raw.priority
          : typeof raw.insertion_order === 'number'
            ? raw.insertion_order
            : undefined,
      caseSensitive: typeof caseSensitive === 'boolean' ? caseSensitive : undefined,
    }];
  });
  const importedWorldBooks: WorldBook[] =
    rawBook
      ? [{
          id: bookId,
          title:
            (typeof rawBook.name === 'string' && rawBook.name) || `${name} 的世界书`,
          entries,
        }]
      : [];

  return {
    name,
    tagline:
      (typeof data.creator_notes === 'string' && data.creator_notes.slice(0, 42)) ||
      (description ? description.slice(0, 42) : 'SillyTavern V2 导入角色'),
    systemPrompt,
    firstMessage,
    appearanceTags: tags.slice(0, 6),
    worldInfoIds: importedWorldBooks.map((book) => book.id),
    worldBooks: importedWorldBooks,
  };
}

function extractPngCharaText(bytes: Uint8Array): string | null {
  // Verify PNG signature (8 bytes)
  const sig = [137, 80, 78, 71, 13, 10, 26, 10];
  if (bytes.length < 8 || !sig.every((b, i) => bytes[i] === b)) {
    throw new Error('无效的 PNG 文件');
  }

  let offset = 8;
  const decoder = new TextDecoder('latin1');

  while (offset + 12 <= bytes.length) {
    const length =
      ((bytes[offset] << 24) |
        (bytes[offset + 1] << 16) |
        (bytes[offset + 2] << 8) |
        bytes[offset + 3]) >>>
      0;
    const type = decoder.decode(bytes.subarray(offset + 4, offset + 8));
    const dataStart = offset + 8;
    const dataEnd = dataStart + length;

    if (dataEnd + 4 > bytes.length) break;

    if (type === 'tEXt') {
      const chunkData = bytes.subarray(dataStart, dataEnd);
      const sepIdx = chunkData.indexOf(0);
      if (sepIdx > 0) {
        const keyword = decoder.decode(chunkData.subarray(0, sepIdx));
        if (keyword === 'chara') {
          const b64 = decoder.decode(chunkData.subarray(sepIdx + 1));
          const binary = atob(b64);
          const utf8Bytes = new Uint8Array(binary.length);
          for (let i = 0; i < binary.length; i += 1) {
            utf8Bytes[i] = binary.charCodeAt(i);
          }
          return new TextDecoder('utf-8').decode(utf8Bytes);
        }
      }
    }

    if (type === 'IEND') break;
    offset = dataEnd + 4;
  }

  return null;
}

const previewLanState: LanSyncSnapshot = {
  discoveryEnabled: true,
  autoSyncPaired: false,
  localDevice: {
    deviceId: 'preview-local-device',
    deviceName: '本地预览设备',
    platform: 'windows',
    syncPort: 47921,
    localIp: '127.0.0.1',
  },
  peers: [],
};

function cloneLanSnapshot(): LanSyncSnapshot {
  return {
    ...previewLanState,
    localDevice: { ...previewLanState.localDevice },
    peers: previewLanState.peers.map((p) => ({ ...p })),
  };
}

export async function getLanSyncState(): Promise<LanSyncSnapshot> {
  if (isTauriRuntime()) {
    return invoke<LanSyncSnapshot>('get_lan_sync_state');
  }
  return cloneLanSnapshot();
}

export async function setLanSyncConfig(
  discoveryEnabled: boolean,
  autoSyncPaired: boolean,
  deviceName?: string,
): Promise<LanSyncSnapshot> {
  if (isTauriRuntime()) {
    return invoke<LanSyncSnapshot>('set_lan_sync_config', {
      discoveryEnabled,
      autoSyncPaired,
      deviceName: deviceName ?? null,
    });
  }
  previewLanState.discoveryEnabled = discoveryEnabled;
  previewLanState.autoSyncPaired = autoSyncPaired;
  if (deviceName?.trim()) {
    previewLanState.localDevice.deviceName = deviceName.trim();
  }
  return cloneLanSnapshot();
}

export async function scanLanDevices(): Promise<LanSyncSnapshot> {
  if (isTauriRuntime()) {
    return invoke<LanSyncSnapshot>('scan_lan_devices');
  }
  return cloneLanSnapshot();
}

export async function addManualLanPeer(address: string): Promise<LanSyncSnapshot> {
  if (isTauriRuntime()) {
    return invoke<LanSyncSnapshot>('add_manual_lan_peer', { address });
  }
  const trimmed = address.trim();
  if (!trimmed) {
    throw new Error('请输入设备 IP 地址');
  }
  const normalized = trimmed.includes(':') ? trimmed : `${trimmed}:47921`;
  const now = Date.now();
  const existing = previewLanState.peers.find((p) => p.address === normalized);
  if (!existing) {
    const peer: LanPeerInfo = {
      deviceId: `preview-peer-${now}`,
      deviceName: `局域网设备 (${normalized})`,
      platform: 'android',
      address: normalized,
      status: 'discovered',
      online: true,
      pairingCode: null,
      lastSeenAt: now,
      pairedAt: null,
      lastSyncedAt: null,
      lastSyncSummary: null,
    };
    previewLanState.peers.push(peer);
  } else {
    existing.online = true;
    existing.lastSeenAt = now;
  }
  return cloneLanSnapshot();
}

export async function requestLanPair(peerId: string): Promise<LanSyncSnapshot> {
  if (isTauriRuntime()) {
    return invoke<LanSyncSnapshot>('request_lan_pair', { peerId });
  }
  const peer = previewLanState.peers.find((p) => p.deviceId === peerId);
  if (!peer) {
    throw new Error('未找到设备');
  }
  const code = String(Math.floor(100000 + Math.random() * 900000));
  peer.status = 'pairingOutgoing';
  peer.pairingCode = code;
  return cloneLanSnapshot();
}

export async function respondLanPair(
  peerId: string,
  accept: boolean,
): Promise<LanSyncSnapshot> {
  if (isTauriRuntime()) {
    return invoke<LanSyncSnapshot>('respond_lan_pair', { peerId, accept });
  }
  const peer = previewLanState.peers.find((p) => p.deviceId === peerId);
  if (!peer) {
    throw new Error('未找到设备');
  }
  if (accept) {
    peer.status = 'paired';
    peer.pairingCode = null;
    peer.pairedAt = Date.now();
  } else {
    peer.status = 'discovered';
    peer.pairingCode = null;
  }
  return cloneLanSnapshot();
}

export async function unpairLanDevice(peerId: string): Promise<LanSyncSnapshot> {
  if (isTauriRuntime()) {
    return invoke<LanSyncSnapshot>('unpair_lan_device', { peerId });
  }
  const peer = previewLanState.peers.find((p) => p.deviceId === peerId);
  if (peer) {
    peer.status = 'discovered';
    peer.pairedAt = null;
    peer.pairingCode = null;
  }
  return cloneLanSnapshot();
}

export async function syncWithLanPeer(peerId: string): Promise<LanSyncResult> {
  if (isTauriRuntime()) {
    return invoke<LanSyncResult>('sync_with_lan_peer', { peerId });
  }
  const peer = previewLanState.peers.find((p) => p.deviceId === peerId);
  if (!peer || peer.status !== 'paired') {
    throw new Error('该设备尚未完成配对，请先配对连接后再同步');
  }
  const now = Date.now();
  const summary = '已同步：角色 0 · 会话 0 · 消息 0 · 记忆 0';
  peer.lastSyncedAt = now;
  peer.lastSyncSummary = summary;
  return {
    peerId: peer.deviceId,
    peerName: peer.deviceName,
    charactersMerged: 0,
    sessionsMerged: 0,
    messagesMerged: 0,
    memoriesMerged: 0,
    syncedAt: now,
    summary,
  };
}
