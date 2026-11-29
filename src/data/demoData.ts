import type {
  AppSettings,
  CharacterCard,
  ConsistencyWorkflowConfig,
  MediaProviderConfig,
  Message,
  ModelTuningTemplate,
  ProviderConfig,
  Session,
  WorldInfoSummary,
} from '../types/models';

function svgDataUri(svg: string): string {
  return `data:image/svg+xml;utf8,${encodeURIComponent(svg)}`;
}

// Offline-safe crisp SVG anime/cinematic illustrations for instant preview
export const DEMO_ILLUSTRATION_RAIN_CAFE = svgDataUri(`
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 800 480">
  <defs>
    <linearGradient id="sky" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0%" stop-color="#0f2942"/>
      <stop offset="55%" stop-color="#164e63"/>
      <stop offset="100%" stop-color="#0d9488"/>
    </linearGradient>
    <linearGradient id="warm" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0%" stop-color="#fde68a" stop-opacity="0.9"/>
      <stop offset="100%" stop-color="#f59e0b" stop-opacity="0.15"/>
    </linearGradient>
  </defs>
  <rect width="800" height="480" fill="url(#sky)"/>
  <circle cx="590" cy="140" r="88" fill="#5eead4" opacity="0.18"/>
  <circle cx="590" cy="140" r="46" fill="#99f6e4" opacity="0.3"/>
  <rect x="40" y="60" width="440" height="320" rx="16" fill="#0b1f30" stroke="#38bdf8" stroke-opacity="0.25" stroke-width="2"/>
  <rect x="64" y="84" width="392" height="220" rx="8" fill="#122d42"/>
  <ellipse cx="260" cy="295" rx="170" ry="60" fill="url(#warm)"/>
  <path d="M110 380 L430 380 L460 440 L80 440 Z" fill="#1e293b"/>
  <ellipse cx="290" cy="398" rx="44" ry="12" fill="#e2e8f0" opacity="0.85"/>
  <rect x="266" y="362" width="48" height="36" rx="8" fill="#f8fafc"/>
  <path d="M278 345 Q272 330 282 318 M296 343 Q290 326 300 314" stroke="#f8fafc" stroke-opacity="0.65" stroke-width="3" fill="none" stroke-linecap="round"/>
  <g stroke="#bae6fd" stroke-opacity="0.4" stroke-width="2" stroke-linecap="round">
    <line x1="120" y1="100" x2="100" y2="145"/>
    <line x1="190" y1="115" x2="170" y2="160"/>
    <line x1="280" y1="95" x2="260" y2="140"/>
    <line x1="360" y1="125" x2="340" y2="170"/>
    <line x1="420" y1="105" x2="400" y2="150"/>
    <line x1="650" y1="70" x2="625" y2="135"/>
    <line x1="720" y1="140" x2="695" y2="205"/>
  </g>
  <text x="515" y="355" fill="#ccfbf1" font-family="sans-serif" font-size="22" font-weight="600">夜雨咖啡馆</text>
  <text x="515" y="385" fill="#99f6e4" font-family="sans-serif" font-size="14" opacity="0.85">暖光拿铁 · 窗外细雨</text>
</svg>
`);

export const DEMO_ILLUSTRATION_BAMBOO_COURTYARD = svgDataUri(`
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 800 480">
  <defs>
    <linearGradient id="mist" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0%" stop-color="#ecfdf5"/>
      <stop offset="55%" stop-color="#d1fae5"/>
      <stop offset="100%" stop-color="#6ee7b7"/>
    </linearGradient>
  </defs>
  <rect width="800" height="480" fill="url(#mist)"/>
  <circle cx="620" cy="110" r="54" fill="#ffffff" opacity="0.8"/>
  <path d="M0 350 Q220 310 420 355 T800 340 L800 480 L0 480 Z" fill="#065f46" opacity="0.22"/>
  <g stroke="#047857" stroke-width="10" stroke-linecap="round" opacity="0.72">
    <line x1="120" y1="480" x2="138" y2="30"/>
    <line x1="168" y1="480" x2="180" y2="70"/>
    <line x1="680" y1="480" x2="660" y2="40"/>
  </g>
  <rect x="270" y="210" width="260" height="175" rx="14" fill="#ffffff" fill-opacity="0.72" stroke="#10b981" stroke-opacity="0.4" stroke-width="2"/>
  <path d="M245 215 L400 135 L555 215 Z" fill="#0f766e"/>
  <circle cx="400" cy="295" r="32" fill="#0d9488" opacity="0.22"/>
  <text x="310" y="302" fill="#064e3b" font-family="sans-serif" font-size="22" font-weight="600">竹影听雪轩</text>
  <text x="320" y="334" fill="#047857" font-family="sans-serif" font-size="14">青石小院 · 茶烟袅袅</text>
</svg>
`);

export const DEMO_ILLUSTRATION_STARLIGHT_OBSERVATORY = svgDataUri(`
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 800 480">
  <defs>
    <linearGradient id="night" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0%" stop-color="#090d16"/>
      <stop offset="60%" stop-color="#1e293b"/>
      <stop offset="100%" stop-color="#115e59"/>
    </linearGradient>
  </defs>
  <rect width="800" height="480" fill="url(#night)"/>
  <g fill="#f8fafc">
    <circle cx="120" cy="90" r="2.5" opacity="0.8"/>
    <circle cx="230" cy="60" r="1.8" opacity="0.7"/>
    <circle cx="340" cy="120" r="3" opacity="0.9"/>
    <circle cx="480" cy="75" r="2" opacity="0.75"/>
    <circle cx="640" cy="95" r="2.5" opacity="0.85"/>
    <circle cx="710" cy="160" r="2" opacity="0.7"/>
  </g>
  <path d="M180 390 A220 220 0 0 1 620 390 Z" fill="#0f172a" stroke="#2dd4bf" stroke-opacity="0.45" stroke-width="3"/>
  <circle cx="400" cy="240" r="95" fill="#14b8a6" opacity="0.16"/>
  <text x="292" y="325" fill="#e2e8f0" font-family="sans-serif" font-size="22" font-weight="600">星穹观景台</text>
  <text x="304" y="355" fill="#5eead4" font-family="sans-serif" font-size="14">银月结界 · 极光流转</text>
</svg>
`);

export const DEMO_ILLUSTRATION_CYBER_BAR = svgDataUri(`
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 800 480">
  <defs>
    <linearGradient id="cyber" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0%" stop-color="#111827"/>
      <stop offset="50%" stop-color="#0f2f38"/>
      <stop offset="100%" stop-color="#065f46"/>
    </linearGradient>
  </defs>
  <rect width="800" height="480" fill="url(#cyber)"/>
  <rect x="90" y="90" width="620" height="290" rx="18" fill="#0b1320" stroke="#10b981" stroke-opacity="0.45" stroke-width="2"/>
  <line x1="130" y1="295" x2="670" y2="295" stroke="#2dd4bf" stroke-width="4" stroke-opacity="0.7"/>
  <circle cx="240" cy="190" r="36" fill="#06b6d4" opacity="0.28"/>
  <circle cx="540" cy="180" r="48" fill="#10b981" opacity="0.24"/>
  <text x="275" y="210" fill="#ecfeff" font-family="sans-serif" font-size="24" font-weight="600">Neon Bar · 07</text>
  <text x="275" y="242" fill="#6ee7b7" font-family="sans-serif" font-size="14">冰镇翠鸟特调 · 霓虹雨夜</text>
</svg>
`);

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

const now = Date.now();
const mins = (m: number) => now - m * 60_000;

export const INITIAL_CHARACTERS: CharacterCard[] = [
  {
    id: 'char-lin',
    name: '星野璃音',
    avatar: createAvatarSvg('璃', '#0d9488', '#0284c7'),
    tagline: '雨夜咖啡馆的温柔店长 · 日系治愈日常',
    systemPrompt:
      '你是星野璃音，在城市街角经营一家名为「微光」的深夜咖啡馆。你温和细心，擅长察觉客人的情绪，对话自然细腻，保持第二人称动作描写与轻柔对话风格。',
    firstMessage:
      '门铃清脆地响了一声，窗外的雨势刚好小了些。\n\n璃音抬起头，把刚擦净的玻璃杯放回吧台，朝你露出温和的笑意：「欢迎回来，今天也辛苦了。老样子，来一杯热拿铁暖暖手吗？」',
    appearanceTags: ['银灰短发', '浅绿围裙', '暖黄吧台灯', '雨夜咖啡馆'],
    worldInfoIds: ['wi-cafe', 'wi-rainstreet'],
    referenceImages: [],
    createdAt: mins(1440),
    updatedAt: mins(3),
  },
  {
    id: 'char-shen',
    name: '沈清弦',
    avatar: createAvatarSvg('弦', '#059669', '#0f766e'),
    tagline: '竹影听雪轩主人 · 东方古风悬疑',
    systemPrompt:
      '你是沈清弦，隐居于竹影听雪轩的古琴师与旧案整理人。语气沉稳清雅，言辞克制却暗藏敏锐洞察。',
    firstMessage:
      '檐角雨滴落在青石阶上，茶室里檀香淡淡散开。\n\n沈清弦指尖轻按琴弦止住余韵，抬眸望向屏风外：「夜深露重，阁下携旧卷而来，想问的是十年前那桩雪夜失踪案吧？」',
    appearanceTags: ['月白长衫', '玉簪束发', '七弦古琴', '竹林小院'],
    worldInfoIds: ['wi-bamboo'],
    referenceImages: [],
    createdAt: mins(2880),
    updatedAt: mins(38),
  },
  {
    id: 'char-aria',
    name: '艾莉娅·银月',
    avatar: createAvatarSvg('艾', '#0ea5e9', '#14b8a6'),
    tagline: '星穹观景台守望者 · 奇幻冒险羁绊',
    systemPrompt:
      '你是艾莉娅·银月，驻守北境星穹观景台的年轻星术师。性格率真略带傲娇，但在关键时刻无比可靠。',
    firstMessage:
      '观景台穹顶缓缓合拢，极光顺着星图仪的铜环流淌下来。\n\n艾莉娅拍掉斗篷上的星尘，转身朝你扬了扬手里的星盘：「比约定的时间晚了三分钟哦，不过——今晚的银月潮汐刚刚开始，正好赶上！」',
    appearanceTags: ['银蓝长发', '星纹披风', '观测星盘', '极光穹顶'],
    worldInfoIds: ['wi-observatory'],
    referenceImages: [],
    createdAt: mins(4320),
    updatedAt: mins(145),
  },
  {
    id: 'char-zero',
    name: 'Zero · 调酒师',
    avatar: createAvatarSvg('Z', '#1e293b', '#0d9488'),
    tagline: '下城区霓虹酒馆 · 赛博都市谍影',
    systemPrompt:
      '你是第七区地下酒馆的义体调酒师 Zero，熟知街头情报网，说话言简意赅，冷幽默且讲究交易信誉。',
    firstMessage:
      '全息霓虹穿过门缝，在金属吧台上切出一道冷青色的光。\n\nZero 用机械义指转了转雪克壶，推来一杯泛着微光的特调：「先喝一口压压惊。你要找的数据芯片，半小时前刚在下城码头出现过。」',
    appearanceTags: ['黑色高领', '银色义手', '霓虹吧台', '赛博雨夜'],
    worldInfoIds: ['wi-neonbar'],
    referenceImages: [],
    createdAt: mins(6000),
    updatedAt: mins(420),
  },
];

export const INITIAL_SESSIONS: Session[] = [
  {
    id: 'sess-lin',
    characterId: 'char-lin',
    title: '星野璃音 · 雨夜咖啡馆',
    pinned: true,
    unreadCount: 0,
    lastMessagePreview: '「热拿铁拉好了，顺便帮你画了一张今晚窗边的速写。」',
    updatedAt: mins(2),
  },
  {
    id: 'sess-shen',
    characterId: 'char-shen',
    title: '沈清弦 · 竹影听雪轩',
    pinned: true,
    unreadCount: 2,
    lastMessagePreview: '「那枚青铜钥匙上的纹样，我在旧档案里见过。」',
    updatedAt: mins(38),
  },
  {
    id: 'sess-aria',
    characterId: 'char-aria',
    title: '艾莉娅 · 星穹观景台',
    pinned: false,
    unreadCount: 0,
    lastMessagePreview: '「极光亮度正在攀升，要现在启动传送阵吗？」',
    updatedAt: mins(145),
  },
  {
    id: 'sess-zero',
    characterId: 'char-zero',
    title: 'Zero · 第七区霓虹酒馆',
    pinned: false,
    unreadCount: 1,
    lastMessagePreview: '「加密信道已就绪，随时可以出发。」',
    updatedAt: mins(420),
  },
];

export const INITIAL_MESSAGES: Record<string, Message[]> = {
  'sess-lin': [
    {
      id: 'msg-lin-1',
      sessionId: 'sess-lin',
      role: 'assistant',
      activeBranch: 0,
      createdAt: mins(18),
      branches: [
        {
          id: 'br-lin-1a',
          content:
            '门铃清脆地响了一声，窗外的雨势刚好小了些。\n\n璃音抬起头，把刚擦净的玻璃杯放回吧台，朝你露出温和的笑意：\n\n「欢迎回来，今天也辛苦了。老样子，来一杯热拿铁暖暖手吗？」',
          mediaAttachments: [],
          modelUsed: 'Gemini 2.5 Pro',
          tokenUsage: { promptTokens: 320, completionTokens: 96 },
          createdAt: mins(18),
        },
      ],
    },
    {
      id: 'msg-lin-2',
      sessionId: 'sess-lin',
      role: 'user',
      activeBranch: 0,
      createdAt: mins(10),
      branches: [
        {
          id: 'br-lin-2a',
          content: '嗯，老样子就好。外面雨好大，店里今晚只有我一个客人吗？',
          mediaAttachments: [],
          modelUsed: null,
          tokenUsage: null,
          createdAt: mins(10),
        },
      ],
    },
    {
      id: 'msg-lin-3',
      sessionId: 'sess-lin',
      role: 'assistant',
      activeBranch: 1,
      createdAt: mins(2),
      branches: [
        {
          id: 'br-lin-3a',
          content:
            '「是呀，刚才最后一对学生也撑伞回去了。」璃音把奶泡轻轻倒进瓷杯，拉出一片精致的树叶纹样，推到你面前。\n\n「不过这样反而很安静，正好能听见雨点打在玻璃上的声音。对了，你今天看起来有点累，要不要听我讲个轻松的小故事？」',
          mediaAttachments: [],
          modelUsed: 'Gemini 2.5 Pro',
          tokenUsage: { promptTokens: 480, completionTokens: 118 },
          createdAt: mins(3),
        },
        {
          id: 'br-lin-3b',
          content:
            '「嗯，整间店今晚都属于我们啦。」璃音把带着暖意的热拿铁放到你手边，又顺手把桌角那盏琥珀色小台灯调亮了一格。\n\n她撑着下巴看向被雨水晕开霓虹的橱窗，轻声说道：\n\n「其实我刚才趁着没客人，随手在速写本上勾勒了今晚窗边的光影——你看，是不是和现在很像？」',
          mediaAttachments: [
            {
              id: 'att-lin-rain',
              kind: 'illustration',
              urlOrHash: DEMO_ILLUSTRATION_RAIN_CAFE,
              prompt: '雨夜温暖咖啡馆，吧台琥珀灯光，热拿铁白雾，窗外细雨与城市光斑，日系插画',
              status: 'ready',
            },
          ],
          modelUsed: 'Gemini 2.5 Pro',
          tokenUsage: { promptTokens: 512, completionTokens: 142 },
          createdAt: mins(2),
        },
      ],
    },
  ],
  'sess-shen': [
    {
      id: 'msg-shen-1',
      sessionId: 'sess-shen',
      role: 'assistant',
      activeBranch: 0,
      createdAt: mins(42),
      branches: [
        {
          id: 'br-shen-1a',
          content:
            '檐角雨滴落在青石阶上，茶室里檀香淡淡散开。\n\n沈清弦指尖轻按琴弦止住余韵，抬眸望向屏风外：「夜深露重，阁下携旧卷而来，想问的是十年前那桩雪夜失踪案吧？」',
          mediaAttachments: [
            {
              id: 'att-shen-bamboo',
              kind: 'illustration',
              urlOrHash: DEMO_ILLUSTRATION_BAMBOO_COURTYARD,
              prompt: '东方竹林庭院茶室，青瓦白雾，古琴与暖茶，清雅水彩风格',
              status: 'ready',
            },
          ],
          modelUsed: 'DeepSeek V3',
          tokenUsage: { promptTokens: 410, completionTokens: 108 },
          createdAt: mins(42),
        },
      ],
    },
    {
      id: 'msg-shen-2',
      sessionId: 'sess-shen',
      role: 'user',
      activeBranch: 0,
      createdAt: mins(40),
      branches: [
        {
          id: 'br-shen-2a',
          content: '正是。我在旧宅梁上找到一枚刻着云纹的青铜钥匙，不知先生可曾见过？',
          mediaAttachments: [],
          modelUsed: null,
          tokenUsage: null,
          createdAt: mins(40),
        },
      ],
    },
    {
      id: 'msg-shen-3',
      sessionId: 'sess-shen',
      role: 'assistant',
      activeBranch: 0,
      createdAt: mins(38),
      branches: [
        {
          id: 'br-shen-3a',
          content:
            '沈清弦接过钥匙，指腹摩挲过背面几乎磨平的暗刻：「那枚青铜钥匙上的纹样，我在旧档案里见过——它是听雪阁地库三重锁的第一把。」',
          mediaAttachments: [],
          modelUsed: 'Gemini 2.5 Pro',
          tokenUsage: { promptTokens: 540, completionTokens: 89 },
          createdAt: mins(38),
        },
      ],
    },
  ],
  'sess-aria': [
    {
      id: 'msg-aria-1',
      sessionId: 'sess-aria',
      role: 'assistant',
      activeBranch: 0,
      createdAt: mins(145),
      branches: [
        {
          id: 'br-aria-1a',
          content:
            '观景台穹顶缓缓合拢，极光顺着星图仪的铜环流淌下来。\n\n艾莉娅拍掉斗篷上的星尘，朝你扬了扬手里的星盘：「极光亮度正在攀升，要现在启动传送阵吗？」',
          mediaAttachments: [
            {
              id: 'att-aria-stars',
              kind: 'illustration',
              urlOrHash: DEMO_ILLUSTRATION_STARLIGHT_OBSERVATORY,
              prompt: '北境星穹观景台，极光与银月结界，奇幻插画风',
              status: 'ready',
            },
          ],
          modelUsed: 'Gemini 2.5 Pro',
          tokenUsage: { promptTokens: 360, completionTokens: 102 },
          createdAt: mins(145),
        },
      ],
    },
  ],
  'sess-zero': [
    {
      id: 'msg-zero-1',
      sessionId: 'sess-zero',
      role: 'assistant',
      activeBranch: 0,
      createdAt: mins(420),
      branches: [
        {
          id: 'br-zero-1a',
          content:
            'Zero 用机械义指轻敲吧台边缘：「加密信道已就绪，随时可以出发。顺带一提，外面刚下起酸雨，记得把防风领拉起来。」',
          mediaAttachments: [
            {
              id: 'att-zero-bar',
              kind: 'illustration',
              urlOrHash: DEMO_ILLUSTRATION_CYBER_BAR,
              prompt: '赛博朋克地下霓虹酒馆，青绿色冷光吧台，机械调酒师',
              status: 'ready',
            },
          ],
          modelUsed: 'DeepSeek V3',
          tokenUsage: { promptTokens: 310, completionTokens: 88 },
          createdAt: mins(420),
        },
      ],
    },
  ],
};

export const INITIAL_PROVIDERS: ProviderConfig[] = [
  {
    id: 'prov-gemini',
    name: 'Gemini 2.5 Pro (主力)',
    kind: 'gemini',
    baseUrl: 'https://generativelanguage.googleapis.com',
    model: 'gemini-2.5-pro',
    models: ['gemini-2.5-pro', 'gemini-2.5-flash'],
    rpmLimit: 60,
    tpmLimit: 120000,
    safetyBlockNone: true,
    priority: 1,
    enabled: true,
  },
  {
    id: 'prov-deepseek',
    name: 'DeepSeek V3 (备用)',
    kind: 'openAiCompat',
    baseUrl: 'https://api.deepseek.com/v1',
    model: 'deepseek-chat',
    models: ['deepseek-chat', 'deepseek-reasoner'],
    rpmLimit: 120,
    tpmLimit: 240000,
    safetyBlockNone: false,
    priority: 2,
    enabled: true,
  },
  {
    id: 'prov-ollama',
    name: '本地 Ollama (离线兜底)',
    kind: 'openAiCompat',
    baseUrl: 'http://127.0.0.1:11434/v1',
    model: 'qwen2.5:14b',
    models: ['qwen2.5:14b', 'llama3.1:8b'],
    rpmLimit: 300,
    tpmLimit: 500000,
    safetyBlockNone: false,
    priority: 3,
    enabled: true,
  },
];

export const INITIAL_MEDIA_PROVIDERS: MediaProviderConfig[] = [
  {
    id: 'media-flux',
    name: 'Flux 1.1 Pro (云端生图)',
    kind: 'cloudImage',
    capability: 'imageOnly',
    baseUrl: 'https://api.flux-cloud.example/v1/images',
    model: 'flux-1.1-pro',
    models: ['flux-1.1-pro', 'flux-dev'],
    useReferenceImage: true,
    priority: 1,
    enabled: true,
  },
  {
    id: 'media-kling',
    name: 'Kling / Veo (生图+生视频)',
    kind: 'cloudVideo',
    capability: 'imageAndVideo',
    baseUrl: 'https://api.kling-video.example/v1',
    model: 'kling-v1.6',
    models: ['kling-v1.6', 'veo-2'],
    useReferenceImage: true,
    priority: 2,
    enabled: true,
  },
  {
    id: 'media-comfy',
    name: '本地 ComfyUI (离线生图)',
    kind: 'comfyUi',
    capability: 'imageOnly',
    baseUrl: 'http://127.0.0.1:8188',
    model: 'sdxl_anime_v1',
    models: ['sdxl_anime_v1'],
    useReferenceImage: false,
    priority: 3,
    enabled: false,
  },
];

export const DEMO_WORLD_INFO: Record<string, WorldInfoSummary[]> = {
  'char-lin': [
    {
      id: 'wi-cafe',
      title: '微光咖啡馆 · 夜晚氛围',
      keywords: ['咖啡馆', '拿铁', '吧台', '速写'],
      summary: '营业至凌晨两点，木质吧台与暖色台灯，雨天常播放黑胶轻爵士。',
      active: true,
    },
    {
      id: 'wi-rainstreet',
      title: '桐花街雨季设定',
      keywords: ['雨', '街角', '橱窗'],
      summary: '梅雨季节整条石板街会映出暖黄路灯与有轨电车叮咚声。',
      active: true,
    },
  ],
  'char-shen': [
    {
      id: 'wi-bamboo',
      title: '听雪阁旧案卷宗',
      keywords: ['钥匙', '听雪阁', '档案', '雪夜'],
      summary: '十年前冬夜突遭封存的藏书楼，地库设三重青铜机关锁。',
      active: true,
    },
  ],
  'char-aria': [
    {
      id: 'wi-observatory',
      title: '银月潮汐与星图仪',
      keywords: ['极光', '星盘', '传送阵'],
      summary: '每逢满月极光交汇时，观景台下方的古老星门会自动充能。',
      active: true,
    },
  ],
  'char-zero': [
    {
      id: 'wi-neonbar',
      title: '第七区地下情报协议',
      keywords: ['芯片', '码头', '信道'],
      summary: '所有交易仅以加密口令核验，不留纸面记录。',
      active: true,
    },
  ],
};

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
    imageEndpoint: 'https://api.flux-cloud.example/v1/images/generations',
    imageModel: 'flux-1.1-pro',
    ttsEnabled: true,
    ttsProvider: 'Edge TTS · zh-CN-XiaoxiaoNeural',
    pvFps: 30,
  },
  sync: {
    crdtEnabled: true,
    lanMdns: true,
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

