import {
  ArrowDown,
  ArrowUp,
  Check,
  CheckCircle2,
  Image as ImageIcon,
  KeyRound,
  Loader2,
  Plus,
  Sliders,
  Trash2,
  XCircle,
} from 'lucide-react';
import { useState } from 'react';
import {
  effectiveModels,
  hasDemoMediaApiKey,
  isTauriRuntime,
  testMediaProviderConnection,
} from '../services/tauriBridge';
import type {
  MediaCapability,
  MediaProviderConfig,
  MediaProviderKind,
  ProviderTestResult,
} from '../types/models';
import { ProviderModelsRow } from './ProviderModelsRow';

interface MediaProvidersSectionProps {
  mediaProviders: MediaProviderConfig[];
  onSaveMediaProvider: (
    config: MediaProviderConfig,
    apiKey?: string,
  ) => Promise<void>;
  onDeleteMediaProvider: (providerId: string) => Promise<void>;
  onMoveMediaProviderPriority: (
    providerId: string,
    direction: 'up' | 'down',
  ) => Promise<void>;
}

const KIND_PRESETS: Array<{
  kind: MediaProviderKind;
  label: string;
  defaultCapability: MediaCapability;
  defaultName: string;
  defaultBaseUrl: string;
  defaultModel: string;
}> = [
  {
    kind: 'cloudImage',
    label: '云端生图',
    defaultCapability: 'imageOnly',
    defaultName: 'Flux 1.1 Pro (云端生图)',
    defaultBaseUrl: 'https://api.flux-cloud.example/v1/images',
    defaultModel: 'flux-1.1-pro',
  },
  {
    kind: 'cloudVideo',
    label: '云端视频',
    defaultCapability: 'imageAndVideo',
    defaultName: 'Kling / Veo (生图+生视频)',
    defaultBaseUrl: 'https://api.kling-video.example/v1',
    defaultModel: 'kling-v1.6',
  },
  {
    kind: 'openAiImage',
    label: 'OpenAI 兼容生图',
    defaultCapability: 'imageOnly',
    defaultName: 'GPT Image 1',
    defaultBaseUrl: 'https://api.openai.com/v1/images/generations',
    defaultModel: 'gpt-image-1',
  },
  {
    kind: 'comfyUi',
    label: '本地 ComfyUI',
    defaultCapability: 'imageOnly',
    defaultName: '本地 ComfyUI (离线生图)',
    defaultBaseUrl: 'http://127.0.0.1:8188',
    defaultModel: 'sdxl_anime_v1',
  },
  {
    kind: 'tts',
    label: 'TTS 语音',
    defaultCapability: 'tts',
    defaultName: 'Edge / GPT-SoVITS 语音',
    defaultBaseUrl: 'http://127.0.0.1:9880',
    defaultModel: 'zh-CN-XiaoxiaoNeural',
  },
];

const CAPABILITY_OPTIONS: Array<{ value: MediaCapability; label: string }> = [
  { value: 'imageOnly', label: '仅生图' },
  { value: 'videoOnly', label: '仅生视频' },
  { value: 'imageAndVideo', label: '生图 + 生视频' },
  { value: 'tts', label: 'TTS 语音' },
];

export function MediaProvidersSection({
  mediaProviders,
  onSaveMediaProvider,
  onDeleteMediaProvider,
  onMoveMediaProviderPriority,
}: MediaProvidersSectionProps) {
  const [adding, setAdding] = useState(false);
  const [newKind, setNewKind] = useState<MediaProviderKind>('cloudImage');
  const [newCapability, setNewCapability] = useState<MediaCapability>('imageOnly');
  const [newUseRef, setNewUseRef] = useState(true);
  const [newName, setNewName] = useState('');
  const [newBaseUrl, setNewBaseUrl] = useState('https://api.flux-cloud.example/v1/images');
  const [newModel, setNewModel] = useState('flux-1.1-pro');
  const [newApiKey, setNewApiKey] = useState('');

  const [editingKeyId, setEditingKeyId] = useState<string | null>(null);
  const [keyDraft, setKeyDraft] = useState('');
  const [testingId, setTestingId] = useState<string | null>(null);
  const [testResults, setTestResults] = useState<Record<string, ProviderTestResult>>({});

  const sorted = [...mediaProviders].sort((a, b) => a.priority - b.priority);

  const applyPreset = (kind: MediaProviderKind) => {
    const preset = KIND_PRESETS.find((p) => p.kind === kind) ?? KIND_PRESETS[0];
    setNewKind(kind);
    setNewCapability(preset.defaultCapability);
    setNewName(preset.defaultName);
    setNewBaseUrl(preset.defaultBaseUrl);
    setNewModel(preset.defaultModel);
    setNewUseRef(preset.defaultCapability !== 'tts');
  };

  const handleCreate = async (e: React.FormEvent) => {
    e.preventDefault();
    const parsedModels = newModel
      .split(/[,，]/)
      .map((s) => s.trim())
      .filter(Boolean);
    if (!newName.trim() || parsedModels.length === 0) return;
    const nextPriority =
      mediaProviders.reduce((max, p) => Math.max(max, p.priority), 0) + 1;
    const config: MediaProviderConfig = {
      id: `media-${Date.now()}`,
      name: newName.trim(),
      kind: newKind,
      capability: newCapability,
      baseUrl: newBaseUrl.trim(),
      model: parsedModels[0],
      models: parsedModels,
      useReferenceImage: newCapability !== 'tts' && newUseRef,
      priority: nextPriority,
      enabled: true,
    };
    await onSaveMediaProvider(config, newApiKey || undefined);
    setAdding(false);
    setNewApiKey('');
  };

  const handleTest = async (prov: MediaProviderConfig) => {
    setTestingId(prov.id);
    try {
      const pendingKey = editingKeyId === prov.id ? keyDraft : undefined;
      const res = await testMediaProviderConnection(prov, pendingKey);
      setTestResults((prev) => ({ ...prev, [prov.id]: res }));
    } finally {
      setTestingId(null);
    }
  };

  return (
    <div className="space-y-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div>
          <h2 className="text-[13px] font-semibold text-slate-800 dark:text-slate-200">
            多模态供应商列表
          </h2>
          <p className="mt-0.5 text-xs text-slate-500 dark:text-slate-400">
            按序号优先路由生图、视频与 TTS 接口，可独立控制是否向模型传入角色参考图
          </p>
        </div>
        <button
          type="button"
          onClick={() => {
            if (!adding) applyPreset(newKind);
            setAdding((v) => !v);
          }}
          className="bg-accent inline-flex items-center gap-1.5 rounded-xl px-3 py-1.5 text-xs font-medium text-white"
        >
          <Plus className="h-3.5 w-3.5" />
          <span>添加多模态供应商</span>
        </button>
      </div>

      {/* Inline Add Multimodal Provider Panel */}
      {adding && (
        <div className="rounded-2xl border border-[#E5E7EB] bg-white p-4 dark:border-[#2b2e34] dark:bg-[#222429]">
          <form onSubmit={handleCreate} className="space-y-3">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <span className="text-xs font-semibold text-slate-800 dark:text-slate-100">
                新增多模态供应商
              </span>
              <div className="flex flex-wrap gap-1.5">
                {KIND_PRESETS.map((preset) => (
                  <button
                    key={preset.kind}
                    type="button"
                    onClick={() => applyPreset(preset.kind)}
                    className={`rounded-lg px-2.5 py-1 text-[11px] font-medium ${
                      newKind === preset.kind
                        ? 'bg-accent text-white'
                        : 'bg-[#F7F8FA] text-slate-600 dark:bg-[#2b2e34] dark:text-slate-300'
                    }`}
                  >
                    {preset.label}
                  </button>
                ))}
              </div>
            </div>

            <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
              <input
                required
                value={newName}
                onChange={(e) => setNewName(e.target.value)}
                placeholder="供应商名称，如 Flux 1.1 Pro"
                className="rounded-xl border border-[#E5E7EB] bg-[#F7F8FA] px-3 py-2 text-xs text-slate-900 outline-none dark:border-[#343840] dark:bg-[#2b2e34] dark:text-slate-100"
              />
              <input
                required
                value={newModel}
                onChange={(e) => setNewModel(e.target.value)}
                placeholder="模型 / 工作流 ID（支持逗号分隔多个，如 flux-1.1-pro, flux-dev）"
                className="rounded-xl border border-[#E5E7EB] bg-[#F7F8FA] px-3 py-2 text-xs text-slate-900 outline-none dark:border-[#343840] dark:bg-[#2b2e34] dark:text-slate-100"
              />
              <input
                required
                value={newBaseUrl}
                onChange={(e) => setNewBaseUrl(e.target.value)}
                placeholder="Endpoint URL"
                className="rounded-xl border border-[#E5E7EB] bg-[#F7F8FA] px-3 py-2 text-xs text-slate-900 outline-none dark:border-[#343840] dark:bg-[#2b2e34] dark:text-slate-100"
              />
              <input
                type="password"
                value={newApiKey}
                onChange={(e) => setNewApiKey(e.target.value)}
                placeholder="API Key（本地 ComfyUI / TTS 可留空）"
                className="rounded-xl border border-[#E5E7EB] bg-[#F7F8FA] px-3 py-2 text-xs text-slate-900 outline-none dark:border-[#343840] dark:bg-[#2b2e34] dark:text-slate-100"
              />
            </div>

            <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl bg-[#F7F8FA] px-3 py-2 dark:bg-[#1a1c21]">
              <label className="flex items-center gap-2 text-xs text-slate-700 dark:text-slate-200">
                <span>能力范围</span>
                <select
                  value={newCapability}
                  onChange={(e) =>
                    setNewCapability(e.target.value as MediaCapability)
                  }
                  className="rounded-lg border border-[#E5E7EB] bg-white px-2 py-1 text-xs text-slate-800 outline-none dark:border-[#343840] dark:bg-[#2b2e34] dark:text-slate-100"
                >
                  {CAPABILITY_OPTIONS.map((opt) => (
                    <option key={opt.value} value={opt.value}>
                      {opt.label}
                    </option>
                  ))}
                </select>
              </label>

              {newCapability !== 'tts' && (
                <button
                  type="button"
                  onClick={() => setNewUseRef((v) => !v)}
                  className="flex items-center gap-2 text-xs text-slate-700 dark:text-slate-200"
                >
                  <span>使用角色参考图</span>
                  <span
                    className={`relative inline-flex h-5 w-9 shrink-0 items-center rounded-full transition-colors ${
                      newUseRef ? 'bg-accent' : 'bg-slate-300 dark:bg-[#3a3e47]'
                    }`}
                  >
                    <span
                      className={`inline-block h-3.5 w-3.5 transform rounded-full bg-white transition-transform ${
                        newUseRef ? 'translate-x-[18px]' : 'translate-x-1'
                      }`}
                    />
                  </span>
                </button>
              )}
            </div>

            <div className="flex justify-end gap-2">
              <button
                type="button"
                onClick={() => setAdding(false)}
                className="rounded-lg px-3 py-1.5 text-xs text-slate-500 hover:bg-slate-100 dark:text-slate-300 dark:hover:bg-white/10"
              >
                取消
              </button>
              <button
                type="submit"
                className="bg-accent rounded-lg px-3.5 py-1.5 text-xs font-medium text-white"
              >
                添加到供应商列表
              </button>
            </div>
          </form>
        </div>
      )}

      {/* Multimodal Provider Cards */}
      <div className="space-y-3">
        {sorted.length === 0 && !adding ? (
          <div className="rounded-2xl border border-dashed border-[#E5E7EB] bg-white p-6 text-center dark:border-[#2b2e34] dark:bg-[#222429]">
            <ImageIcon className="mx-auto h-7 w-7 text-slate-400" />
            <p className="mt-2.5 text-xs font-semibold text-slate-800 dark:text-slate-100">
              尚未配置多模态供应商（可选）
            </p>
            <p className="mt-1 text-[11.5px] text-slate-500 dark:text-slate-400">
              如需生成剧情插画、动态 PV 或语音播报，可在此接入云端或本地 ComfyUI 节点。
            </p>
            <button
              type="button"
              onClick={() => {
                applyPreset(newKind);
                setAdding(true);
              }}
              className="bg-accent mt-4 inline-flex items-center gap-1.5 rounded-xl px-4 py-2 text-xs font-medium text-white"
            >
              <Plus className="h-3.5 w-3.5" />
              <span>添加多模态供应商</span>
            </button>
          </div>
        ) : (
          sorted.map((prov, index) => {
          const testRes = testResults[prov.id];
          const isTesting = testingId === prov.id;
          const isEditingKey = editingKeyId === prov.id;
          const isKeyConfigured = !isTauriRuntime()
            ? hasDemoMediaApiKey(prov.id)
            : true;
          const supportsRefImage = prov.capability !== 'tts';
          const kindLabel =
            KIND_PRESETS.find((p) => p.kind === prov.kind)?.label ?? prov.kind;

          return (
            <div
              key={prov.id}
              className="rounded-2xl border border-[#E5E7EB] bg-white p-4 dark:border-[#2b2e34] dark:bg-[#222429]"
            >
              <div className="flex flex-wrap items-center justify-between gap-3">
                <div className="flex items-center gap-3">
                  <span className="bg-accent-soft text-accent flex h-7 w-7 items-center justify-center rounded-lg text-xs font-bold">
                    {index + 1}
                  </span>
                  <div>
                    <div className="flex flex-wrap items-center gap-2">
                      <span
                        className={`h-2 w-2 rounded-full ${
                          prov.enabled ? 'bg-emerald-500' : 'bg-slate-400'
                        }`}
                      />
                      <span className="text-sm font-semibold text-slate-900 dark:text-slate-100">
                        {prov.name}
                      </span>
                      <span className="rounded-md bg-[#F7F8FA] px-2 py-0.5 text-[10.5px] font-medium text-slate-600 dark:bg-[#2b2e34] dark:text-slate-300">
                        {kindLabel}
                      </span>
                      {supportsRefImage && prov.useReferenceImage && (
                        <span className="inline-flex items-center gap-1 rounded-full bg-emerald-500/12 px-2 py-0.5 text-[10.5px] font-medium text-emerald-700 dark:text-emerald-300">
                          <ImageIcon className="h-3 w-3" />
                          <span>参考图直连</span>
                        </span>
                      )}
                      {testRes && (
                        <span
                          className={`inline-flex items-center gap-1 rounded-full px-2 py-0.5 text-[10.5px] font-medium ${
                            testRes.ok
                              ? 'bg-emerald-500/12 text-emerald-700 dark:text-emerald-300'
                              : 'bg-rose-500/12 text-rose-700 dark:text-rose-300'
                          }`}
                        >
                          {testRes.ok ? (
                            <CheckCircle2 className="h-3 w-3" />
                          ) : (
                            <XCircle className="h-3 w-3" />
                          )}
                          <span>{testRes.latencyMs}ms</span>
                        </span>
                      )}
                    </div>
                  </div>
                </div>

                <div className="flex items-center gap-1.5">
                  <button
                    type="button"
                    disabled={isTesting}
                    onClick={() => void handleTest(prov)}
                    className="inline-flex items-center gap-1 rounded-lg border border-[#E5E7EB] px-2.5 py-1 text-[11.5px] font-medium text-slate-700 hover:bg-[#F7F8FA] disabled:opacity-50 dark:border-[#343840] dark:text-slate-200 dark:hover:bg-white/5"
                  >
                    {isTesting ? (
                      <Loader2 className="h-3 w-3 animate-spin" />
                    ) : (
                      <Sliders className="h-3 w-3" />
                    )}
                    <span>测试连接</span>
                  </button>
                  <button
                    type="button"
                    disabled={index === 0}
                    onClick={() => void onMoveMediaProviderPriority(prov.id, 'up')}
                    title="上移优先级"
                    className="rounded-lg border border-[#E5E7EB] p-1.5 text-slate-500 hover:bg-[#F7F8FA] disabled:opacity-30 dark:border-[#343840] dark:hover:bg-white/5"
                  >
                    <ArrowUp className="h-3.5 w-3.5" />
                  </button>
                  <button
                    type="button"
                    disabled={index === sorted.length - 1}
                    onClick={() => void onMoveMediaProviderPriority(prov.id, 'down')}
                    title="下移优先级"
                    className="rounded-lg border border-[#E5E7EB] p-1.5 text-slate-500 hover:bg-[#F7F8FA] disabled:opacity-30 dark:border-[#343840] dark:hover:bg-white/5"
                  >
                    <ArrowDown className="h-3.5 w-3.5" />
                  </button>
                  <button
                    type="button"
                    onClick={() => void onDeleteMediaProvider(prov.id)}
                    title="删除多模态供应商"
                    aria-label={`删除 ${prov.name}`}
                    className="rounded-lg border border-[#E5E7EB] p-1.5 text-slate-400 hover:border-rose-200 hover:bg-rose-50 hover:text-rose-600 dark:border-[#343840] dark:hover:bg-rose-500/15 dark:hover:text-rose-400"
                  >
                    <Trash2 className="h-3.5 w-3.5" />
                  </button>
                  <button
                    type="button"
                    role="switch"
                    aria-checked={prov.enabled}
                    onClick={() =>
                      void onSaveMediaProvider({ ...prov, enabled: !prov.enabled })
                    }
                    className={`relative inline-flex h-5 w-10 shrink-0 items-center rounded-full transition-colors ${
                      prov.enabled ? 'bg-accent' : 'bg-slate-300 dark:bg-[#3a3e47]'
                    }`}
                  >
                    <span
                      className={`inline-block h-3.5 w-3.5 transform rounded-full bg-white transition-transform ${
                        prov.enabled ? 'translate-x-[22px]' : 'translate-x-1'
                      }`}
                    />
                  </button>
                </div>
              </div>

              {testRes && (
                <div
                  className={`mt-2.5 rounded-xl px-3 py-1.5 text-[11.5px] ${
                    testRes.ok
                      ? 'bg-emerald-500/10 text-emerald-700 dark:text-emerald-300'
                      : 'bg-rose-500/10 text-rose-700 dark:text-rose-300'
                  }`}
                >
                  {testRes.message}
                </div>
              )}

              <div className="mt-3 space-y-2.5">
                <label className="block">
                  <span className="mb-1 block text-[11px] text-slate-400">
                    Endpoint URL
                  </span>
                  <input
                    defaultValue={prov.baseUrl}
                    onBlur={(e) => {
                      const val = e.target.value.trim();
                      if (val && val !== prov.baseUrl) {
                        void onSaveMediaProvider({ ...prov, baseUrl: val });
                      }
                    }}
                    className="w-full rounded-lg border border-[#E5E7EB] bg-[#F7F8FA] px-2.5 py-1.5 text-xs text-slate-800 outline-none focus:border-teal-500 dark:border-[#343840] dark:bg-[#2b2e34] dark:text-slate-100"
                  />
                </label>

                <ProviderModelsRow
                  models={effectiveModels(prov)}
                  activeModel={prov.model}
                  onSelectModel={(modelId) => {
                    if (modelId !== prov.model) {
                      void onSaveMediaProvider({ ...prov, model: modelId });
                    }
                  }}
                  onAddModel={(modelId) => {
                    const list = effectiveModels(prov);
                    if (list.includes(modelId)) {
                      void onSaveMediaProvider({ ...prov, model: modelId });
                      return;
                    }
                    void onSaveMediaProvider({
                      ...prov,
                      models: [...list, modelId],
                    });
                  }}
                  onRemoveModel={(modelId) => {
                    const remaining = effectiveModels(prov).filter(
                      (m) => m !== modelId,
                    );
                    if (remaining.length === 0) return;
                    void onSaveMediaProvider({
                      ...prov,
                      model:
                        prov.model === modelId ? remaining[0] : prov.model,
                      models: remaining,
                    });
                  }}
                />
              </div>

              <div className="mt-3 flex flex-wrap items-center gap-3 border-t border-[#E5E7EB] pt-3 text-xs dark:border-[#2e3239]">
                <label className="flex items-center gap-1.5 text-slate-600 dark:text-slate-300">
                  <span>能力范围</span>
                  <select
                    value={prov.capability}
                    onChange={(e) => {
                      const cap = e.target.value as MediaCapability;
                      void onSaveMediaProvider({
                        ...prov,
                        capability: cap,
                        useReferenceImage: cap === 'tts' ? false : prov.useReferenceImage,
                      });
                    }}
                    className="rounded-lg border border-[#E5E7EB] bg-[#F7F8FA] px-2 py-1 text-xs text-slate-800 outline-none dark:border-[#343840] dark:bg-[#2b2e34] dark:text-slate-100"
                  >
                    {CAPABILITY_OPTIONS.map((opt) => (
                      <option key={opt.value} value={opt.value}>
                        {opt.label}
                      </option>
                    ))}
                  </select>
                </label>

                {supportsRefImage && (
                  <button
                    type="button"
                    onClick={() =>
                      void onSaveMediaProvider({
                        ...prov,
                        useReferenceImage: !prov.useReferenceImage,
                      })
                    }
                    className={`inline-flex items-center gap-1.5 rounded-lg px-2.5 py-1 text-xs font-medium ${
                      prov.useReferenceImage
                        ? 'bg-emerald-500/12 text-emerald-700 dark:text-emerald-300'
                        : 'bg-[#F7F8FA] text-slate-500 dark:bg-[#2b2e34] dark:text-slate-400'
                    }`}
                  >
                    <ImageIcon className="h-3.5 w-3.5" />
                    <span>
                      使用参考图 {prov.useReferenceImage ? '已开启' : '已关闭'}
                    </span>
                  </button>
                )}

                <button
                  type="button"
                  onClick={() => {
                    setEditingKeyId(isEditingKey ? null : prov.id);
                    setKeyDraft('');
                  }}
                  className="text-accent ml-auto inline-flex items-center gap-1 rounded-lg px-2.5 py-1 text-xs font-medium hover:bg-black/5 dark:hover:bg-white/5"
                >
                  <KeyRound className="h-3.5 w-3.5" />
                  <span>{isKeyConfigured ? '更新 API Key' : '配置 API Key'}</span>
                </button>
              </div>

              {isEditingKey && (
                <div className="mt-3 flex items-center gap-2">
                  <input
                    type="password"
                    value={keyDraft}
                    onChange={(e) => setKeyDraft(e.target.value)}
                    placeholder={`输入 ${prov.name} API Key（写入应用内加密密钥库）`}
                    className="flex-1 rounded-xl border border-[#E5E7EB] bg-[#F7F8FA] px-3 py-1.5 text-xs text-slate-900 outline-none dark:border-[#343840] dark:bg-[#2b2e34] dark:text-slate-100"
                  />
                  <button
                    type="button"
                    onClick={async () => {
                      await onSaveMediaProvider(prov, keyDraft);
                      setEditingKeyId(null);
                      setKeyDraft('');
                    }}
                    className="bg-accent inline-flex items-center gap-1 rounded-xl px-3 py-1.5 text-xs font-medium text-white"
                  >
                    <Check className="h-3.5 w-3.5" />
                    <span>保存</span>
                  </button>
                </div>
              )}
            </div>
          );
        })
        )}
      </div>
    </div>
  );
}
