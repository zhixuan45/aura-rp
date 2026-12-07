export type MessageRole = 'user' | 'assistant' | 'system';

export type MediaKind = 'illustration' | 'pvVideo' | 'voice';

export type MediaStatus = 'pending' | 'generating' | 'ready' | 'failed';

export type ProviderKind = 'gemini' | 'openAiCompat';

export type LayoutMode = 'efficiency' | 'classic';

export type ThemePreference = 'light' | 'dark' | 'system';

export type AccentTheme = 'teal' | 'qqBlue' | 'violet' | 'amber';

export type SendKeyMode = 'enter' | 'ctrlEnter';

export type ThemeMode = 'light' | 'dark';

export type NavTab = 'messages' | 'characters' | 'gallery' | 'settings';

export interface TokenUsage {
  promptTokens: number;
  completionTokens: number;
  cachedTokens?: number;
  cacheWriteTokens?: number;
}

export type MemoryTier = 'shortTerm' | 'longTerm';

export interface MemoryEntry {
  id: string;
  sessionId: string;
  characterId: string;
  tier: MemoryTier;
  title: string;
  keywords: string[];
  content: string;
  importance: number;
  pinnedCore: boolean;
  sourceStartTs: number;
  sourceEndTs: number;
  tokenEstimate: number;
  createdAt: number;
  updatedAt: number;
}

export interface MemoryBudgetStats {
  shortTermCount: number;
  shortTermBytes: number;
  shortTermMaxBytes: number;
  longTermCount: number;
  longTermBytes: number;
  longTermMaxBytes: number;
}

export interface MediaAttachment {
  id: string;
  kind: MediaKind;
  urlOrHash: string;
  prompt: string;
  status: MediaStatus;
}

export interface StickerSettings {
  chatStickersEnabled: boolean;
}

export interface StickerClassification {
  category: string;
  keywords: string[];
  description: string;
}

export interface Sticker extends StickerClassification {
  id: string;
  mimeType: string;
}

export interface ClassifyStickerInput {
  dataUrl: string;
  providerId: string;
  modelId: string;
}

export interface ConfirmStickerInput extends StickerClassification {
  dataUrl: string;
}

export interface ListStickersInput {
  query?: string;
  category?: string;
}

export interface GetStickerImageInput {
  id: string;
}

export interface MessageBranch {
  id: string;
  content: string;
  mediaAttachments: MediaAttachment[];
  modelUsed?: string | null;
  tokenUsage?: TokenUsage | null;
  stickerDescriptions?: Record<string, string>;
  createdAt: number;
}

export interface Message {
  id: string;
  sessionId: string;
  role: MessageRole;
  branches: MessageBranch[];
  activeBranch: number;
  createdAt: number;
}

export interface CharacterCard {
  id: string;
  name: string;
  avatar: string;
  tagline: string;
  systemPrompt: string;
  lowTierPrompt?: string;
  firstMessage: string;
  appearanceTags: string[];
  worldInfoIds: string[];
  referenceImages: string[];
  userPersonaName?: string;
  userPersona?: string;
  createdAt: number;
  updatedAt: number;
}

export interface WorldBookEntry {
  id: string;
  title: string;
  keys: string[];
  content: string;
  enabled: boolean;
  secondaryKeys?: string[];
  useRegex?: boolean;
  priority?: number;
  caseSensitive?: boolean;
}

export interface WorldBook {
  id: string;
  title: string;
  entries: WorldBookEntry[];
}

export type MediaProviderKind =
  | 'cloudImage'
  | 'comfyUi'
  | 'openAiImage'
  | 'cloudVideo'
  | 'tts';

export type MediaCapability =
  | 'imageOnly'
  | 'videoOnly'
  | 'imageAndVideo'
  | 'tts';

export interface MediaProviderConfig {
  id: string;
  name: string;
  kind: MediaProviderKind;
  capability: MediaCapability;
  baseUrl: string;
  model: string;
  models: string[];
  useReferenceImage: boolean;
  priority: number;
  enabled: boolean;
}

export interface Session {
  id: string;
  characterId: string;
  title: string;
  pinned: boolean;
  unreadCount: number;
  lastMessagePreview: string;
  userPersonaName?: string;
  userPersona?: string;
  updatedAt: number;
}

export interface ModelRateLimitConfig {
  rpmLimit: number;
  tpmLimit: number;
  rpdLimit: number;
}

export interface ProviderConfig {
  id: string;
  name: string;
  kind: ProviderKind;
  baseUrl: string;
  model: string;
  models: string[];
  rpmLimit: number;
  tpmLimit: number;
  rpdLimit?: number;
  modelRateLimits?: Record<string, ModelRateLimitConfig>;
  safetyBlockNone: boolean;
  priority: number;
  enabled: boolean;
}

export interface PlatformInfo {
  os: string;
  arch: string;
  isMobile: boolean;
  appVersion: string;
}

export interface ChatChunk {
  sessionId?: string;
  messageId?: string;
  delta: string;
  modelUsed?: string | null;
  done?: boolean;
}

export interface WorldInfoSummary {
  id: string;
  title: string;
  keywords: string[];
  summary: string;
  active: boolean;
}

export interface WorldInfoDraft {
  title: string;
  keywords: string[];
  content: string;
}

export interface CharacterDraftSnapshot {
  name: string;
  tagline: string;
  systemPrompt: string;
  lowTierPrompt?: string;
  firstMessage: string;
  appearanceTags: string[];
  worldInfo: WorldInfoDraft[];
  userPersonaName?: string;
  userPersona?: string;
}

export interface CharacterDraftRequest {
  sourceText: string;
  fileName?: string | null;
  styleHint?: string | null;
  generateWorldInfo: boolean;
  generateAppearanceTags: boolean;
  generateUserPersona?: boolean;
  generateLowTierPrompt?: boolean;
  refineInstruction?: string | null;
  currentDraft?: CharacterDraftSnapshot | null;
}

export interface UserPersonaDraftResult {
  userPersonaName: string;
  userPersona: string;
  modelUsed?: string | null;
}

export interface CharacterDraftResult {
  card: CharacterCard;
  worldInfo: WorldInfoDraft[];
  agentSteps: string[];
  usedLlm: boolean;
  modelUsed?: string | null;
}

export interface ProviderTestResult {
  ok: boolean;
  latencyMs: number;
  message: string;
}

export interface MediaApiSettings {
  imageApiType: 'cloud' | 'comfyui';
  imageEndpoint: string;
  imageModel: string;
  ttsEnabled: boolean;
  ttsProvider: string;
  pvFps: number;
}

export interface SyncSettings {
  crdtEnabled: boolean;
  lanMdns: boolean;
  autoSyncPaired: boolean;
  webdavUrl: string;
  s3Endpoint: string;
  e2eeEnabled: boolean;
}

export interface LanDeviceIdentity {
  deviceId: string;
  deviceName: string;
  platform: string;
  syncPort: number;
  localIp: string;
}

export type LanPeerStatus =
  | 'discovered'
  | 'pairingOutgoing'
  | 'pairingIncoming'
  | 'paired';

export interface LanPeerInfo {
  deviceId: string;
  deviceName: string;
  platform: string;
  address: string;
  status: LanPeerStatus;
  online: boolean;
  pairingCode?: string | null;
  lastSeenAt: number;
  pairedAt?: number | null;
  lastSyncedAt?: number | null;
  lastSyncSummary?: string | null;
}

export interface LanSyncSnapshot {
  discoveryEnabled: boolean;
  autoSyncPaired: boolean;
  localDevice: LanDeviceIdentity;
  peers: LanPeerInfo[];
}

export interface LanSyncResult {
  peerId: string;
  peerName: string;
  charactersMerged: number;
  sessionsMerged: number;
  messagesMerged: number;
  memoriesMerged: number;
  syncedAt: number;
  summary: string;
}

export interface AppSettings {
  layoutMode: LayoutMode;
  themePreference: ThemePreference;
  accentTheme: AccentTheme;
  sendKey: SendKeyMode;
  doubleClickSeparateWindow: boolean;
  newWindowBehavior: 'merge' | 'separate';
  autoSuggestIllustration: boolean;
  slashShortcutEnabled: boolean;
  slashCommandScope: 'roleplay' | 'system';
  notifyNewMessage: boolean;
  notifyMediaReady: boolean;
  notifySound: boolean;
  nightDnd: boolean;
  sqlCipherEnabled: boolean;
  defaultSafePolicy: boolean;
  failoverOn429: boolean;
  failoverOn5xx: boolean;
  failoverOnRefusal: boolean;
  mediaApi: MediaApiSettings;
  sync: SyncSettings;
}

export type VaultKdfMode = 'deviceKey' | 'argon2id';

export interface VaultStatus {
  initialized: boolean;
  unlocked: boolean;
  hasMasterPassword: boolean;
  secretCount: number;
  cipher: string;
  kdf: VaultKdfMode;
  vaultPath: string;
}

export type ModelFamily =
  | 'gemini'
  | 'deepSeek'
  | 'claude'
  | 'openAi'
  | 'localOllama'
  | 'generic';

export type TargetLength = 'short' | 'medium' | 'detailed';

export type DialogueQuoteStyle = 'cornerBrackets' | 'doubleQuotes' | 'preserve';

export interface ModelProfileCalibration {
  family: ModelFamily;
  temperatureOffset: number;
  injectPostHistoryAnchor: boolean;
  stripThinkTags: boolean;
  preferXmlSections: boolean;
  maxTokensScale: number;
}

export interface ModelTuningProfile {
  historyTokenBudget?: number;
  modelKey: string;
  templateId: string;
  customPrompt: string;
  temperatureOffset: number;
  injectPostHistoryAnchor: boolean;
  stripThinkTags: boolean;
  preferXmlSections: boolean;
  maxTokensScale: number;
}

export interface ModelTuningTemplate {
  id: string;
  label: string;
  description: string;
  customPrompt: string;
  temperatureOffset: number;
  injectPostHistoryAnchor: boolean;
  stripThinkTags: boolean;
  preferXmlSections: boolean;
  maxTokensScale: number;
}

export interface ConsistencyWorkflowConfig {
  enabled: boolean;
  enforceLanguage: string;
  targetLength: TargetLength;
  quoteStyle: DialogueQuoteStyle;
  forbidOoc: boolean;
  forbidSpeakingForUser: boolean;
  stripThinkBlocks: boolean;
  stripSpeakerPrefix: boolean;
  autoFailoverOnDrift: boolean;
  profiles: ModelProfileCalibration[];
  modelOverrides: ModelTuningProfile[];
}

export interface ConsistencyReport {
  family: ModelFamily;
  score: number;
  appliedRules: string[];
  warnings: string[];
  strippedThink: boolean;
  repaired: boolean;
}

export interface ConsistencyPreviewResult {
  family: ModelFamily;
  providerName: string;
  calibratedTemperature: number;
  injectedAnchor: boolean;
  compiledSystemExcerpt: string;
  sampleNormalizedOutput: string;
  report: ConsistencyReport;
}

export type ModelTier = 'high' | 'low';

export interface TierModelRef {
  providerId: string;
  modelId: string;
}

export interface TaskTierPolicy {
  dailyChat: ModelTier;
  characterDesign: ModelTier;
  promptTuning: ModelTier;
  shortTermMemory: ModelTier;
  longTermMemory: ModelTier;
}

export interface ModelTierRoutingConfig {
  enabled: boolean;
  highTier: TierModelRef[];
  lowTier: TierModelRef[];
  fallbackLowToHigh: boolean;
  fallbackHighToLow: boolean;
  taskPolicy: TaskTierPolicy;
}

export interface AutoTuneModelRequest {
  providerId: string;
  modelId: string;
  feedback: string;
  sampleExchanges?: string[];
}

export interface AutoTuneModelResult {
  profile: ModelTuningProfile;
  rationale: string;
  highTierModelUsed?: string | null;
}
