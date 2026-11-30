# Mellowlight 界面设计规范 (`DESIGN_SPEC.md`)

> 设计目标：**像 QQ / WhatsApp 一样直观极简，原生同步支持 Windows 与 Android 双端。**  
> 彻底告别传统 SillyTavern 堆砌滑块、嵌套面板和复杂提示词表单的“仪表盘式”交互，将 AI 角色扮演回归到熟悉的即时通讯体验。

---

## 1. 视觉风格与核心原则

### 1.1 Daylight Minimalist（晴空极简 · QQ NT / WhatsApp 美学）
- **低认知负担**：主界面仅保留“会话切换 + 对话流 + 底部输入栏”，所有低频能力（画廊、模型路由、世界书）收敛在左侧导航栏（桌面）或底部导航 / `+` 快捷抽屉（移动端）。
- **零滑块主界面**：不在聊天页面暴露 `Temperature`、`Top-P`、`Repetition Penalty` 等参数滑块；模型只用状态胶囊（如 `Gemini Pro · 自动容灾`）表达可用性。
- **富媒体轻量内嵌**：剧情插画作为圆角卡片直接嵌入对话气泡内部，分支切换收敛为气泡下方极小的 `< 2 / 3 >` 胶囊控件。

### 1.2 色彩系统（Color Tokens）

| Token | 色值 | 用途 |
| :--- | :--- | :--- |
| `--bg-canvas` | `#F7F8FA` | 主窗口画布、聊天流底色 |
| `--bg-surface` | `#FFFFFF` | 对话列表区、AI 消息气泡、顶栏/底栏、设置卡片 |
| `--bg-rail` | `#F1F3F6` | Windows 左侧 56px 导航栏、标题栏背景 |
| `--bg-active` | `#F0FDFA` / `#E6F4F1` | 选中会话高亮背景、导航激活态底色 |
| `--border-hairline` | `#E5E7EB` | 1px 极细分割线与卡片描边 |
| `--accent-primary` | `#0D9488` | 主强调色（用户消息气泡、发送按钮、未读角标、开关激活态） |
| `--accent-soft` | `#ECFDF5` / `#CCFBF1` | 状态胶囊底色、PV 推荐卡片高亮底色 |
| `--status-ok` | `#10B981` | 模型链路在线 / 自动容灾就绪圆点 |
| `--text-primary` | `#111827` | 角色名称、正文标题 |
| `--text-secondary` | `#4B5563` | 摘要预览、辅助说明 |
| `--text-muted` | `#9CA3AF` | 时间戳、输入占位符 |

### 1.3 字体与圆角规范
- **字体栈**：`"Microsoft YaHei UI", "PingFang SC", "Segoe UI", system-ui, sans-serif`（Windows 与 Android 均优先使用系统原生无衬线字体，保证中文清晰锐利）。
- **圆角尺度**：消息气泡 `16px`（发送端尾角 `4px`）、卡片容器 `16px–22px`、行内插画 `12px`、搜索栏与胶囊徽章 `999px`。

---

## 2. 多端响应式与原生平台适配规则（Windows & Android 优先）

### 2.1 Windows 11 原生桌面端（`>= 900px` 宽屏三栏布局）
对应设计稿：[design-windows-desktop.png](./design/design-windows-desktop.png)
- **三栏结构（无多余右侧属性栏）**：
  1. **最左导航轨（56px 固定宽度）**：顶部当前用户头像与在线点，垂直排列 4 个极简图标入口（`消息`、`角色`、`画廊`、`设置`），底部显示云端/本地同步状态。
  2. **中间会话列表（296px 固定宽度）**：胶囊搜索框 + `+` 新建按钮，单行紧凑展示角色头像、名称、时间戳、最后一条剧情预览及未读角标。
  3. **右侧沉浸对话区（自适应余下宽度）**：顶栏展示角色名与绿色 `Gemini Pro · 自动容灾` 状态胶囊；中间保留充足留白的消息流；底部为标准 QQ/WhatsApp 样式输入框（`+` 扩展按钮 + 输入框 + 表情 + 发送按钮）。
- **窗口适配**：支持 Windows 11 原生标题栏集成与键鼠快捷键（`Enter` 发送、`Shift+Enter` 换行）。

### 2.2 Android 原生移动端（`< 768px` 单页路由 + 底部导航）
对应设计稿：[design-android-mobile.png](./design/design-android-mobile.png)
- **信息架构拆分（单栏页面栈）**：
  - **一级页面（`消息` 主页）**：顶部搜索栏 + 全屏角色对话列表 + 底部 4-Tab 导航栏（`消息`、`角色`、`画廊`、`我的`）。
  - **二级页面（沉浸对话页）**：隐藏底部导航栏，顶栏左侧显示 `<` 返回箭头与当前角色/模型胶囊；底栏保留 `+` 按钮、输入框与发送键。
  - **底部 `+` 快捷能力抽屉**：点击 `+` 后平滑展开 4 个高频圆角图标瓷砖（`生成插画`、`剧情 PV`、`切换模型`、`世界书`），单手拇指即可触达。
- **Android 安全区与触控规范**：
  - `index.html` 启用 `viewport-fit=cover`，顶部状态栏与底部导航/抽屉均应用 `env(safe-area-inset-top)` 与 `env(safe-area-inset-bottom)`，完整避让挖孔屏与 Android 手势指示条。
  - 所有主要触控热区（列表项、返回键、抽屉瓷砖、发送键）不小于 `44×44px`。

---

## 3. 多模态网关与画廊极简设计

对应设计稿：[design-multimodal-gateway.png](./design/design-multimodal-gateway.png)

### 3.1 模型与故障转移（Failover Chain）
- **可视化优先级链路**：用纵向连接的 3 张简洁卡片代替复杂配置文件：
  1. `1. Gemini Pro (主力 · BLOCK_NONE)` — 显示绿色健康点、`RPM 28/60` 用量胶囊与开关。
  2. `2. DeepSeek V3 (备用)` — 当主节点触发 HTTP `429`、超时或拒答时自动秒切接管。
  3. `3. 本地 Ollama (兜底)` — 本地离线模型兜底，确保剧情永不中断。
- **密钥安全托管**：由应用内纯 Rust 加密密钥库（`XChaCha20-Poly1305 + Argon2id`）独立加密落盘，Windows 与 Android 行为完全一致，不依赖系统密钥库。

### 3.2 剧情画廊 & 自动 PV
- **2×2 轻量画廊网格**：按幕次或角色自动归档对话中生成的场景插画，统一左上角 `剧情插画` 标签与 `HD` 标识。
- **一键合成剧情 PV**：底部高亮卡片直接预览并导出 15 秒短片（`Ken Burns 运镜` + `TTS 配音字幕`），将多模态视频合成压缩为单次点击。

---

## 4. QQ NT 风格设置中心与 API 设置规范

对应设计稿：[design-settings-redesign.png](./design/design-settings-redesign.png)

### 4.1 左侧固定导航 + 右侧分组卡片架构
- **夜间深色主题 Token（对标 QQ NT Dark Mode）**：
  - 侧边导航栏：`#222428`（激活胶囊 `#35373D`，右分割线 `#2D2F36`）
  - 右侧内容画布：`#18191C`，分组容器 `#222428`，行间极细分隔线 `#2C2E35`
  - 交互高亮色：`#0099FF`（选中外框、开关激活态、`+ 添加供应商` 主按钮）
- **左侧 9 项精简导航**：`通用`、`API 设置`、`消息通知`、`存储管理`、`快捷键`、`权限与安全`、`多端同步`、`主题调色盘`、`关于 Mellowlight`。

### 4.2 「通用」与「API 设置」视图
- **「通用」视图**：
  - **界面模式**：提供可视化缩略图选择器（`效率模式` 三栏并排 / `经典模式` 独立窄窗）。
  - **外观设置**：提供可视化缩略图选择器（`白天` / `夜间` / `跟随系统`）及 `切换色彩主题` 快捷入口。
  - **聊天与文件**：收敛为单一分组卡片，包含发送键（`Enter`）、双击开窗、合并窗口策略、`根据剧情情绪推荐生成插画`、`使用 "/" 快捷打开`（`- 指令内容：角色/剧情指令`）及缓存目录管理。
- **「API 设置」视图**：
  - 顶部右上角提供 `+ 添加供应商` 入口。
  - **优先级故障转移链**：可视化卡片展示 `1. Gemini 2.5 Pro (主力 · BLOCK_NONE · 380ms)` → `2. DeepSeek V3 (备用)` → `3. 本地 Ollama (兜底)`，支持单卡展开 `Base URL` / `Model`、`Key 已安全托管` 徽章与一键 `测试连接`。
  - **RPM / TPM 限流与多模态接口**：统一分组配置请求速率上限（`60 RPM` / `1,000k TPM`）、429/拒答自动切链开关，以及 `ComfyUI / Flux 生图`、`TTS 角色配音`、`剧情 PV 合成` 三项多模态端点状态卡。

---

## 5. 角色管理 & 智能体造卡工作台（AI Agent Character Creator）

对应设计稿：[design-character-agent.png](./design/design-character-agent.png)

### 5.1 Windows 桌面端（双栏造卡工作台）
- **三标签页模态框**：`添加角色` 顶部切换 `✨ 智能体造卡`（默认）、`手动创建`、`导入 ST 角色卡`。
- **左栏（文档导入与 Agent 流水线）**：
  - 拖拽/上传 Markdown、TXT 或人设设定集（如 `白露_人物设定集.md`），展示文档摘要预览与两个轻量开关（`自动提炼外观生图词`、`自动拆解世界书词条`）。
  - 点击 `由智能体设计角色` 后，实时展示 4 步结构化进度：`1. 解析设定文档` → `2. 提取性格与 Prompt` → `3. 提炼外观生图 Tags` → `4. 生成开场白与世界书`。
- **右栏（实时预览与微调闭环）**：
  - 即时呈现生成的角色头像、标语、`Appearance Tags` 胶囊、系统人设卡、对话气泡样式开场白预览，以及自动拆解的世界书词条卡片。
  - 底部提供自然语言微调框（如 `微调指令：说话更慵懒随性一点`）与 `保存并开始对话` 主按钮。

### 5.2 Android 移动端（单列造卡抽屉）
- 保持 Windows 端同等核心能力：顶部 `< 智能体造卡` + `4 / 4 完成` 状态胶囊，中部展示已解析文档条与生成后的角色预览卡片，底部在 `safe-area-inset-bottom` 之上固定微调输入框与全宽 `保存并开始对话` 按钮，确保双端体验一致。

---

## 6. 应用内纯 Rust 加密密钥库 & 跨模型一致性工作流

对应设计稿：[design-vault-consistency.png](./design/design-vault-consistency.png)

### 6.1 权限与安全 · 应用内纯 Rust 加密密钥库（`AuraVault`）
- **零系统密钥库依赖**：彻底移除对操作系统 Keyring / Keystore 的耦合，在应用沙盒内使用纯 Rust 实现的 `XChaCha20-Poly1305` + `Argon2id` 加密存储所有供应商 API 密钥，Windows 与 Android 双端加密格式与体验完全一致。
- **核心状态与交互**：
  - 顶部状态卡展示加密算法徽章（`XChaCha20-Poly1305 · Argon2id`）、`已解锁 · 零系统密钥库依赖（Win/Android 一致）` 绿色胶囊与已落盘密钥数量。
  - 访问控制支持一键 `立即锁定`（清除内存明文句柄）、`主密码保护` 开关及 `修改主密码`。
  - 提供 `.mlvault 加密迁移` 卡片，支持 `导出加密包` 与 `导入恢复`，实现 Windows ↔ Android 无缝加密换机。

### 6.2 API 设置 · 跨模型一致性工作流（4-Stage Consistency Pipeline）
- **4 阶段横向流水线**：`1. 统一人设文风契约` → `2. 分模型编译与深度锚点` → `3. 清洗 <think>/OOC/引号` → `4. 审计评分与自动切换`。
- **分模型家族校准**：针对 `Gemini 2.5 Pro`（XML 结构 + `0.0` 温偏）、`DeepSeek V3 / R1`（深度-1 锚点 + 剥离 `<think>` 思维链）、`本地 Ollama`（强格式约束 + 温偏 `-0.15`）等家族自动差异化编译。
- **统一输出规范与实时审计预览**：提供 `「」引号统一`、`禁止 OOC 与代写`、`偏离自动容灾` 开关，并内置“清洗前 vs 归一化后”对比条与 `一致性评分 96/100` 实时预览。

---

## 7. 设计资产清单

- [design-windows-desktop.png](./design/design-windows-desktop.png) — Windows 11 桌面端三栏极简对话界面
- [design-android-mobile.png](./design/design-android-mobile.png) — Android 双视图设计（消息主页 + 对话与 `+` 快捷抽屉）
- [design-multimodal-gateway.png](./design/design-multimodal-gateway.png) — 多模型故障转移链路 & 剧情画廊与一键 PV 面板
- [design-settings-redesign.png](./design/design-settings-redesign.png) — QQ NT 风格夜间设置中心（「通用」与「API 设置」双窗对照）
- [design-character-agent.png](./design/design-character-agent.png) — 角色管理 & 智能体造卡工作台（Windows 桌面端 + Android 移动端）
- [design-vault-consistency.png](./design/design-vault-consistency.png) — 应用内纯 Rust 加密密钥库（「权限与安全」）& 跨模型一致性工作流（「API 设置」）
