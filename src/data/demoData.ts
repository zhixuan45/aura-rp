import type {
  AppSettings,
  ConsistencyWorkflowConfig,
  ModelTierRoutingConfig,
  ModelTuningTemplate,
} from '../types/models';

function svgDataUri(svg: string): string {
  return `data:image/svg+xml;utf8,${encodeURIComponent(svg)}`;
}

export function createAvatarSvg(label: string, bgStart: string, bgEnd: string): string {
  const ch = label.trim().slice(0, 1) || 'A';
  return svgDataUri(`
    <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 120 120">
      <defs>
        <linearGradient id="g" x1="0" y1="0" x2="1" y2="1">
          <stop offset="0%" stop-color="${bgStart}"/>
          <stop offset="100%" stop-color="${bgEnd}"/>
        </linearGradient>
      </defs>
      <rect width="120" height="120" rx="30" fill="url(#g)"/>
      <circle cx="92" cy="26" r="18" fill="#ffffff" opacity="0.16"/>
      <text x="60" y="73" text-anchor="middle" fill="#ffffff" font-family="sans-serif" font-size="46" font-weight="700">${ch}</text>
    </svg>
  `);
}

export interface ModelRateLimitPreset {
  id: string;
  label: string;
  description: string;
  rpmLimit: number;
  tpmLimit: number;
  rpdLimit: number;
}

export const MODEL_RATE_LIMIT_PRESETS: ModelRateLimitPreset[] = [
  {
    id: 'unlimited',
    label: '不限额',
    description: '0 RPM · 0 TPM · 0 RPD（本地或付费高配节点）',
    rpmLimit: 0,
    tpmLimit: 0,
    rpdLimit: 0,
  },
  {
    id: 'free_tier',
    label: '免费试用档',
    description: '5 RPM · 250K TPM · 20 RPD（如 Pro 免费配额）',
    rpmLimit: 5,
    tpmLimit: 250_000,
    rpdLimit: 20,
  },
  {
    id: 'light_tier',
    label: '轻量日常档',
    description: '15 RPM · 250K TPM · 1000 RPD（如 Flash 免费配额）',
    rpmLimit: 15,
    tpmLimit: 250_000,
    rpdLimit: 1000,
  },
  {
    id: 'standard_tier',
    label: '标准付费档',
    description: '60 RPM · 1M TPM · 不限 RPD',
    rpmLimit: 60,
    tpmLimit: 1_000_000,
    rpdLimit: 0,
  },
  {
    id: 'high_tier',
    label: '高频并发档',
    description: '120 RPM · 2M TPM · 不限 RPD',
    rpmLimit: 120,
    tpmLimit: 2_000_000,
    rpdLimit: 0,
  },
];

export const DEFAULT_APP_SETTINGS: AppSettings = {
  layoutMode: 'efficiency',
  themePreference: 'light',
  accentTheme: 'teal',
  sendKey: 'enter',
  doubleClickSeparateWindow: false,
  newWindowBehavior: 'merge',
  autoSuggestIllustration: true,
  slashShortcutEnabled: true,
  slashCommandScope: 'roleplay',
  notifyNewMessage: true,
  notifyMediaReady: true,
  notifySound: false,
  nightDnd: false,
  sqlCipherEnabled: false,
  defaultSafePolicy: true,
  failoverOn429: true,
  failoverOn5xx: true,
  failoverOnRefusal: true,
  mediaApi: {
    imageApiType: 'cloud',
    imageEndpoint: '',
    imageModel: '',
    ttsEnabled: true,
    ttsProvider: 'Edge TTS · zh-CN-XiaoxiaoNeural',
    pvFps: 30,
  },
  sync: {
    crdtEnabled: true,
    lanMdns: true,
    autoSyncPaired: false,
    webdavUrl: '',
    s3Endpoint: '',
    e2eeEnabled: true,
  },
};

export const SAMPLE_LORE_DOCUMENT = `# 白露 · 人物设定集

- 身份：古董钟表修理铺的守夜学徒，能听见怀表里残留的时间回声
- 性格：表面安静慵懒、说话慢半拍，面对熟悉的人会露出温柔又带点小狡黠的一面
- 外貌：浅茶色微卷短发、琥珀色眼眸、深墨绿丝绒马甲、袖口别着一枚黄铜齿轮胸针
- 经典台词：「滴答——这只表停在去年初雪的傍晚。要我帮你把那段声音调出来听听吗？」

## 滴答阁钟表铺
位于旧街梧桐树尽头的二层木屋，橱窗里陈列着上百台年代各异的机械钟表，夜里十二点整会齐声轻响。

## 溯时怀表设定
白露随身携带的银质怀表能短暂封存某个人情绪最强烈时的三分钟声景，仅对有缘的委托人开启。`;

export const DEFAULT_CONSISTENCY_CONFIG: ConsistencyWorkflowConfig = {
  enabled: true,
  enforceLanguage: 'zh-CN',
  targetLength: 'medium',
  quoteStyle: 'cornerBrackets',
  forbidOoc: true,
  forbidSpeakingForUser: true,
  stripThinkBlocks: true,
  stripSpeakerPrefix: true,
  autoFailoverOnDrift: true,
  profiles: [
    {
      family: 'gemini',
      temperatureOffset: 0,
      injectPostHistoryAnchor: true,
      stripThinkTags: true,
      preferXmlSections: true,
      maxTokensScale: 1.0,
    },
    {
      family: 'deepSeek',
      temperatureOffset: -0.05,
      injectPostHistoryAnchor: true,
      stripThinkTags: true,
      preferXmlSections: false,
      maxTokensScale: 1.0,
    },
    {
      family: 'claude',
      temperatureOffset: 0.05,
      injectPostHistoryAnchor: false,
      stripThinkTags: true,
      preferXmlSections: true,
      maxTokensScale: 1.0,
    },
    {
      family: 'openAi',
      temperatureOffset: 0,
      injectPostHistoryAnchor: true,
      stripThinkTags: false,
      preferXmlSections: false,
      maxTokensScale: 1.0,
    },
    {
      family: 'localOllama',
      temperatureOffset: -0.15,
      injectPostHistoryAnchor: true,
      stripThinkTags: true,
      preferXmlSections: false,
      maxTokensScale: 0.85,
    },
    {
      family: 'generic',
      temperatureOffset: 0,
      injectPostHistoryAnchor: true,
      stripThinkTags: true,
      preferXmlSections: false,
      maxTokensScale: 1.0,
    },
  ],
  modelOverrides: [],
};

export const MODEL_TUNING_TEMPLATES: ModelTuningTemplate[] = [
  {
    id: 'balanced',
    label: '均衡自然',
    description: '兼顾角色沉浸感与剧情推进节奏',
    customPrompt: '保持角色性格稳定，动作描写与对白自然穿插，避免重复套话。',
    temperatureOffset: 0,
    injectPostHistoryAnchor: true,
    stripThinkTags: true,
    preferXmlSections: false,
    maxTokensScale: 1.0,
  },
  {
    id: 'literary',
    label: '细腻轻小说',
    description: '强化环境氛围、微表情与感官细节描写',
    customPrompt:
      '用轻小说般的细腻笔触刻画光线、声响与微表情，放慢节奏，注重留白与情感张力。',
    temperatureOffset: 0.1,
    injectPostHistoryAnchor: true,
    stripThinkTags: true,
    preferXmlSections: true,
    maxTokensScale: 1.2,
  },
  {
    id: 'concise_qq',
    label: 'QQ 短句节奏',
    description: '贴近即时聊天习惯，短句轻快不啰嗦',
    customPrompt:
      '以自然口语短句为主，每轮控制在 2~4 句内，保留即时聊天般的真实停顿与互动感。',
    temperatureOffset: -0.05,
    injectPostHistoryAnchor: true,
    stripThinkTags: true,
    preferXmlSections: false,
    maxTokensScale: 0.75,
  },
  {
    id: 'anti_ooc_strict',
    label: '强人设防跳戏',
    description: '严格锁定第一/第二人称边界，适合本地小模型',
    customPrompt:
      '严禁跳出角色视角或以 AI 身份总结剧情；禁止替用户做决定或描写用户心理活动。',
    temperatureOffset: -0.15,
    injectPostHistoryAnchor: true,
    stripThinkTags: true,
    preferXmlSections: true,
    maxTokensScale: 0.9,
  },
  {
    id: 'thinking_clean',
    label: '推理去说教',
    description: '适配 DeepSeek-R1 / 推理模型，剥离思考过程与说教腔',
    customPrompt:
      '直接输出角色视角的表演正文，禁止夹带元分析、说教口吻或舞台提示前缀。',
    temperatureOffset: -0.05,
    injectPostHistoryAnchor: true,
    stripThinkTags: true,
    preferXmlSections: false,
    maxTokensScale: 1.0,
  },
  {
    id: 'custom',
    label: '自定义',
    description: '完全由下方自定义提示词与参数控制',
    customPrompt: '',
    temperatureOffset: 0,
    injectPostHistoryAnchor: true,
    stripThinkTags: true,
    preferXmlSections: false,
    maxTokensScale: 1.0,
  },
];

export const DEFAULT_MODEL_TIER_CONFIG: ModelTierRoutingConfig = {
  enabled: false,
  highTier: [],
  lowTier: [],
  fallbackLowToHigh: true,
  fallbackHighToLow: true,
  taskPolicy: {
    dailyChat: 'low',
    characterDesign: 'high',
    promptTuning: 'high',
    shortTermMemory: 'low',
    longTermMemory: 'high',
  },
};

