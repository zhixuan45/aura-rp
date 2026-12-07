import {
  AlertCircle,
  Check,
  FlaskConical,
  ImagePlus,
  Loader2,
  Maximize2,
  Search,
  Sparkles,
  Upload,
  X,
} from 'lucide-react';
import { useEffect, useMemo, useRef, useState } from 'react';
import {
  classifySticker,
  confirmSticker,
  listStickers,
} from '../services/stickers';
import { effectiveModels } from '../services/tauriBridge';
import type {
  ProviderConfig,
  Sticker,
  StickerSettings,
} from '../types/models';
import { loadStickerImage, StickerThumbnail } from './MessageContentWithStickers';

interface ExperimentalStickersPanelProps {
  providers: ProviderConfig[];
  stickerSettings: StickerSettings;
  onToggleChatStickers: (enabled: boolean) => Promise<void>;
  onStickerConfirmed: () => void;
  onOpenApiSettings: () => void;
  onShowToast: (msg: string) => void;
}

function readRawFileAsDataUrl(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result ?? ''));
    reader.onerror = () => reject(new Error('读取表情图片文件失败'));
    reader.readAsDataURL(file);
  });
}

function parseKeywords(raw: string): string[] {
  return Array.from(
    new Set(
      raw
        .split(/[,，、\s]+/)
        .map((item) => item.trim())
        .filter(Boolean),
    ),
  );
}

export function ExperimentalStickersPanel({
  providers,
  stickerSettings,
  onToggleChatStickers,
  onStickerConfirmed,
  onOpenApiSettings,
  onShowToast,
}: ExperimentalStickersPanelProps) {
  const [toggling, setToggling] = useState(false);

  // Import & classification draft state
  const [pendingDataUrl, setPendingDataUrl] = useState<string>('');
  const [pendingFileName, setPendingFileName] = useState<string>('');
  const [selectedModelKey, setSelectedModelKey] = useState<string>('');
  const [classifying, setClassifying] = useState(false);
  const [classifyError, setClassifyError] = useState<string | null>(null);
  const [category, setCategory] = useState('');
  const [keywordsText, setKeywordsText] = useState('');
  const [description, setDescription] = useState('');
  const [confirming, setConfirming] = useState(false);
  const [confirmError, setConfirmError] = useState<string | null>(null);

  // Sticker library search & preview state
  const [query, setQuery] = useState('');
  const [filterCategory, setFilterCategory] = useState('');
  const [categories, setCategories] = useState<string[]>([]);
  const [stickers, setStickers] = useState<Sticker[]>([]);
  const [loadingList, setLoadingList] = useState(false);
  const [listError, setListError] = useState<string | null>(null);
  const [libraryRefreshKey, setLibraryRefreshKey] = useState(0);
  const [previewModal, setPreviewModal] = useState<{
    src: string;
    sticker: Sticker;
  } | null>(null);

  const fileInputRef = useRef<HTMLInputElement | null>(null);

  const enabledModelOptions = useMemo(() => {
    const options: Array<{
      key: string;
      providerId: string;
      providerName: string;
      modelId: string;
    }> = [];
    const sorted = [...providers]
      .filter((p) => p.enabled)
      .sort((a, b) => a.priority - b.priority);
    for (const prov of sorted) {
      for (const modelId of effectiveModels(prov)) {
        options.push({
          key: `${prov.id}::${modelId}`,
          providerId: prov.id,
          providerName: prov.name,
          modelId,
        });
      }
    }
    return options;
  }, [providers]);

  useEffect(() => {
    if (enabledModelOptions.length === 0) {
      setSelectedModelKey('');
      return;
    }
    if (!enabledModelOptions.some((o) => o.key === selectedModelKey)) {
      setSelectedModelKey(enabledModelOptions[0].key);
    }
  }, [enabledModelOptions, selectedModelKey]);

  useEffect(() => {
    let active = true;
    listStickers()
      .then((all) => {
        if (!active) return;
        setCategories(
          Array.from(new Set(all.map((s) => s.category.trim()).filter(Boolean))),
        );
      })
      .catch(() => {});
    return () => {
      active = false;
    };
  }, [libraryRefreshKey]);

  useEffect(() => {
    let active = true;
    setLoadingList(true);
    setListError(null);
    listStickers({
      query: query.trim() || undefined,
      category: filterCategory || undefined,
    })
      .then((list) => {
        if (active) setStickers(list);
      })
      .catch((err) => {
        if (active) {
          setListError(err instanceof Error ? err.message : '加载表情库失败');
        }
      })
      .finally(() => {
        if (active) setLoadingList(false);
      });
    return () => {
      active = false;
    };
  }, [query, filterCategory, libraryRefreshKey]);

  const handleToggle = async () => {
    if (toggling) return;
    setToggling(true);
    try {
      await onToggleChatStickers(!stickerSettings.chatStickersEnabled);
    } finally {
      setToggling(false);
    }
  };

  const handleFileSelected = async (file: File) => {
    setClassifyError(null);
    setConfirmError(null);
    try {
      const dataUrl = await readRawFileAsDataUrl(file);
      setPendingDataUrl(dataUrl);
      setPendingFileName(file.name);
    } catch (err) {
      setConfirmError(err instanceof Error ? err.message : '读取文件失败');
    }
  };

  const handleClassify = async () => {
    if (!pendingDataUrl || classifying) return;
    const selected = enabledModelOptions.find((o) => o.key === selectedModelKey);
    if (!selected) {
      setClassifyError('请先在 API 设置中启用至少一个支持视觉的模型，或直接手工填写下方字段');
      return;
    }
    setClassifying(true);
    setClassifyError(null);
    try {
      const result = await classifySticker({
        dataUrl: pendingDataUrl,
        providerId: selected.providerId,
        modelId: selected.modelId,
      });
      setCategory(result.category);
      setKeywordsText((result.keywords ?? []).join(', '));
      setDescription(result.description);
    } catch (err) {
      setClassifyError(
        err instanceof Error ? err.message : '视觉分类失败，请手工填写分类、关键词和描述',
      );
    } finally {
      setClassifying(false);
    }
  };

  const handleConfirm = async () => {
    if (!pendingDataUrl || confirming) return;
    setConfirmError(null);
    if (!category.trim() || !description.trim()) {
      setConfirmError('请填写表情分类和语义描述后再确认入库');
      return;
    }
    setConfirming(true);
    try {
      const existingBefore = stickers.some((s) => s.category === category.trim());
      const saved = await confirmSticker({
        dataUrl: pendingDataUrl,
        category: category.trim(),
        keywords: parseKeywords(keywordsText),
        description: description.trim(),
      });
      setPendingDataUrl('');
      setPendingFileName('');
      setCategory('');
      setKeywordsText('');
      setDescription('');
      setClassifyError(null);
      setConfirmError(null);
      setLibraryRefreshKey((v) => v + 1);
      onStickerConfirmed();
      onShowToast(
        existingBefore
          ? `表情已入库：${saved.description}（若为重复图片已自动去重）`
          : `表情已入库：${saved.description}`,
      );
    } catch (err) {
      setConfirmError(err instanceof Error ? err.message : '确认入库失败');
    } finally {
      setConfirming(false);
    }
  };

  const handlePreviewSticker = async (sticker: Sticker) => {
    try {
      const src = await loadStickerImage(sticker.id);
      setPreviewModal({ src, sticker });
    } catch (err) {
      onShowToast(err instanceof Error ? err.message : '加载表情图片失败');
    }
  };

  return (
    <div className="space-y-6">
      {/* Experimental Toggle Card */}
      <div>
        <div className="mb-2 flex items-center gap-1.5 text-xs font-medium text-slate-500 dark:text-slate-400">
          <FlaskConical className="text-accent h-3.5 w-3.5" />
          <span>实验性功能</span>
        </div>

        <div className="overflow-hidden rounded-2xl border border-[#E5E7EB] bg-white dark:border-[#27323f] dark:bg-[#1f2329]">
          <div className="flex items-center justify-between gap-4 px-4 py-3.5">
            <div className="min-w-0">
              <div className="flex items-center gap-2 text-[13.5px] font-medium text-slate-900 dark:text-slate-100">
                <span>聊天表情包</span>
                <span className="rounded-full bg-amber-500/12 px-2 py-0.5 text-[10px] font-medium text-amber-700 dark:text-amber-300">
                  实验性
                </span>
              </div>
              <p className="mt-1 text-xs leading-relaxed text-slate-500 dark:text-slate-400">
                开启后允许在聊天中新插入与发送表情，并向 AI 开放表情检索与发送工具。关闭时仅禁止新增表情与 AI 工具，导入、视觉分类、搜索及历史表情回看仍可正常使用。
              </p>
            </div>
            <button
              type="button"
              role="switch"
              aria-label="聊天表情包"
              aria-checked={stickerSettings.chatStickersEnabled}
              disabled={toggling}
              onClick={() => void handleToggle()}
              className={`relative inline-flex h-6 w-11 shrink-0 items-center rounded-full transition-colors disabled:opacity-60 ${
                stickerSettings.chatStickersEnabled
                  ? 'bg-accent'
                  : 'bg-slate-300 dark:bg-slate-600'
              }`}
            >
              <span
                className={`inline-block h-4 w-4 transform rounded-full bg-white shadow-xs transition-transform ${
                  stickerSettings.chatStickersEnabled
                    ? 'translate-x-6'
                    : 'translate-x-1'
                }`}
              />
            </button>
          </div>
        </div>
      </div>

      {/* Import & Classify Card */}
      <div>
        <div className="mb-2 text-xs font-medium text-slate-500 dark:text-slate-400">
          导入表情包（PNG / JPEG / GIF / WebP，最大 5 MiB）
        </div>
        <div className="space-y-4 rounded-2xl border border-[#E5E7EB] bg-white p-4 dark:border-[#27323f] dark:bg-[#1f2329]">
          <input
            ref={fileInputRef}
            type="file"
            accept="image/png,image/jpeg,image/gif,image/webp,.png,.jpg,.jpeg,.gif,.webp"
            className="hidden"
            onChange={(e) => {
              const file = e.target.files?.[0];
              if (file) void handleFileSelected(file);
              e.target.value = '';
            }}
          />

          {!pendingDataUrl ? (
            <div
              onDragOver={(e) => e.preventDefault()}
              onDrop={(e) => {
                e.preventDefault();
                const file = e.dataTransfer.files?.[0];
                if (file) void handleFileSelected(file);
              }}
              onClick={() => fileInputRef.current?.click()}
              className="flex cursor-pointer flex-col items-center justify-center rounded-xl border-2 border-dashed border-[#E5E7EB] bg-[#F7F8FA] px-4 py-7 text-center transition-colors hover:border-teal-500/60 dark:border-[#343840] dark:bg-[#161d24]"
            >
              <Upload className="text-accent mb-2 h-6 w-6" />
              <p className="text-xs font-medium text-slate-800 dark:text-slate-100">
                点击或拖入表情图片
              </p>
              <p className="mt-1 text-[11px] text-slate-400 dark:text-slate-500">
                支持 PNG、JPEG、GIF、WebP，入库自动按图像内容去重
              </p>
            </div>
          ) : (
            <div className="space-y-4">
              {/* Preview + Model picker */}
              <div className="flex flex-col gap-4 sm:flex-row sm:items-start">
                <div className="relative flex h-32 w-32 shrink-0 items-center justify-center overflow-hidden rounded-xl border border-[#E5E7EB] bg-[#F7F8FA] p-2 dark:border-[#343840] dark:bg-[#161d24]">
                  <img
                    src={pendingDataUrl}
                    alt={pendingFileName || '待导入表情'}
                    className="max-h-full max-w-full rounded-lg object-contain"
                  />
                  <button
                    type="button"
                    aria-label="清除当前待导入图片"
                    onClick={() => {
                      setPendingDataUrl('');
                      setPendingFileName('');
                      setClassifyError(null);
                      setConfirmError(null);
                    }}
                    className="absolute top-1.5 right-1.5 rounded-full bg-black/60 p-1 text-white hover:bg-rose-600"
                  >
                    <X className="h-3 w-3" />
                  </button>
                </div>

                <div className="min-w-0 flex-1 space-y-2.5">
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <span className="truncate text-xs font-medium text-slate-700 dark:text-slate-200">
                      已选择：{pendingFileName || '表情图片'}
                    </span>
                    <button
                      type="button"
                      onClick={() => fileInputRef.current?.click()}
                      className="text-accent text-[11px] font-medium hover:underline"
                    >
                      更换图片
                    </button>
                  </div>

                  <div>
                    <label className="mb-1 block text-[11px] font-medium text-slate-500 dark:text-slate-400">
                      选择视觉分类模型（已启用的 Provider / Model）
                    </label>
                    <div className="flex flex-wrap items-center gap-2">
                      {enabledModelOptions.length > 0 ? (
                        <select
                          value={selectedModelKey}
                          onChange={(e) => setSelectedModelKey(e.target.value)}
                          className="min-w-0 flex-1 rounded-xl border border-[#E5E7EB] bg-[#F7F8FA] px-3 py-1.5 text-xs text-slate-800 outline-none focus:border-teal-500 dark:border-[#343840] dark:bg-[#161d24] dark:text-slate-100"
                        >
                          {enabledModelOptions.map((opt) => (
                            <option key={opt.key} value={opt.key}>
                              {opt.providerName} · {opt.modelId}
                            </option>
                          ))}
                        </select>
                      ) : (
                        <div className="flex flex-1 items-center justify-between rounded-xl border border-dashed border-[#E5E7EB] bg-[#F7F8FA] px-3 py-1.5 text-[11px] text-slate-500 dark:border-[#343840] dark:bg-[#161d24] dark:text-slate-400">
                          <span>暂无已启用的模型节点</span>
                          <button
                            type="button"
                            onClick={onOpenApiSettings}
                            className="text-accent font-medium hover:underline"
                          >
                            前往 API 设置
                          </button>
                        </div>
                      )}

                      <button
                        type="button"
                        disabled={classifying || enabledModelOptions.length === 0}
                        onClick={() => void handleClassify()}
                        className="inline-flex shrink-0 items-center gap-1.5 rounded-xl border border-teal-500/40 bg-teal-500/10 px-3 py-1.5 text-xs font-medium text-teal-700 hover:bg-teal-500/20 disabled:cursor-not-allowed disabled:opacity-50 dark:text-teal-300"
                      >
                        {classifying ? (
                          <Loader2 className="h-3.5 w-3.5 animate-spin" />
                        ) : (
                          <Sparkles className="h-3.5 w-3.5" />
                        )}
                        <span>{classifying ? '分类中…' : 'AI 视觉分类'}</span>
                      </button>
                    </div>
                  </div>

                  {classifyError && (
                    <div className="flex items-start gap-2 rounded-xl border border-amber-500/35 bg-amber-500/10 px-3 py-2 text-[11.5px] text-amber-800 dark:text-amber-200">
                      <AlertCircle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
                      <span>{classifyError}</span>
                    </div>
                  )}
                </div>
              </div>

              {/* Editable classification metadata */}
              <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                <div>
                  <label className="mb-1 block text-xs font-medium text-slate-600 dark:text-slate-300">
                    分类 *
                  </label>
                  <input
                    value={category}
                    onChange={(e) => setCategory(e.target.value)}
                    placeholder="例如：开心、傲娇、惊讶、日常"
                    className="w-full rounded-xl border border-[#E5E7EB] bg-[#F7F8FA] px-3 py-2 text-xs text-slate-900 outline-none focus:border-teal-500 dark:border-[#343840] dark:bg-[#161d24] dark:text-slate-100"
                  />
                </div>
                <div>
                  <label className="mb-1 block text-xs font-medium text-slate-600 dark:text-slate-300">
                    关键词（逗号或空格分隔）
                  </label>
                  <input
                    value={keywordsText}
                    onChange={(e) => setKeywordsText(e.target.value)}
                    placeholder="例如：微笑, 期待, 眨眼"
                    className="w-full rounded-xl border border-[#E5E7EB] bg-[#F7F8FA] px-3 py-2 text-xs text-slate-900 outline-none focus:border-teal-500 dark:border-[#343840] dark:bg-[#161d24] dark:text-slate-100"
                  />
                </div>
              </div>

              <div>
                <label className="mb-1 block text-xs font-medium text-slate-600 dark:text-slate-300">
                  语义描述 *（将作为消息发出时的语义快照）
                </label>
                <input
                  value={description}
                  onChange={(e) => setDescription(e.target.value)}
                  placeholder="例如：角色双手比心并露出灿烂笑容"
                  className="w-full rounded-xl border border-[#E5E7EB] bg-[#F7F8FA] px-3 py-2 text-xs text-slate-900 outline-none focus:border-teal-500 dark:border-[#343840] dark:bg-[#161d24] dark:text-slate-100"
                />
              </div>

              {confirmError && (
                <div className="flex items-start gap-2 rounded-xl border border-rose-500/35 bg-rose-500/10 px-3 py-2 text-[11.5px] text-rose-700 dark:text-rose-300">
                  <AlertCircle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
                  <span>{confirmError}</span>
                </div>
              )}

              <div className="flex justify-end gap-2">
                <button
                  type="button"
                  disabled={confirming}
                  onClick={() => void handleConfirm()}
                  className="bg-accent inline-flex items-center gap-1.5 rounded-xl px-4 py-2 text-xs font-semibold text-white disabled:opacity-50"
                >
                  {confirming ? (
                    <Loader2 className="h-3.5 w-3.5 animate-spin" />
                  ) : (
                    <Check className="h-3.5 w-3.5" />
                  )}
                  <span>{confirming ? '入库中…' : '确认入库'}</span>
                </button>
              </div>
            </div>
          )}
        </div>
      </div>

      {/* Library Search & Preview */}
      <div>
        <div className="mb-2 flex items-center justify-between text-xs font-medium text-slate-500 dark:text-slate-400">
          <span>表情库搜索与预览（{stickers.length}）</span>
        </div>

        <div className="space-y-3 rounded-2xl border border-[#E5E7EB] bg-white p-4 dark:border-[#27323f] dark:bg-[#1f2329]">
          <div className="flex flex-wrap items-center gap-2">
            <div className="flex min-w-[200px] flex-1 items-center gap-2 rounded-xl border border-[#E5E7EB] bg-[#F7F8FA] px-3 py-1.5 dark:border-[#343840] dark:bg-[#161d24]">
              <Search className="h-3.5 w-3.5 shrink-0 text-slate-400" />
              <input
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                placeholder="按分类、关键词或描述搜索…"
                className="w-full bg-transparent text-xs text-slate-800 outline-none placeholder:text-slate-400 dark:text-slate-100"
              />
              {query && (
                <button
                  type="button"
                  onClick={() => setQuery('')}
                  className="text-slate-400 hover:text-slate-600"
                >
                  <X className="h-3 w-3" />
                </button>
              )}
            </div>
          </div>

          {categories.length > 0 && (
            <div className="flex flex-wrap gap-1.5">
              <button
                type="button"
                onClick={() => setFilterCategory('')}
                className={`rounded-full px-2.5 py-1 text-[11px] font-medium transition-colors ${
                  filterCategory === ''
                    ? 'bg-accent text-white'
                    : 'bg-[#F7F8FA] text-slate-600 hover:bg-slate-200/70 dark:bg-[#161d24] dark:text-slate-300'
                }`}
              >
                全部
              </button>
              {categories.map((cat) => (
                <button
                  key={cat}
                  type="button"
                  onClick={() =>
                    setFilterCategory((prev) => (prev === cat ? '' : cat))
                  }
                  className={`rounded-full px-2.5 py-1 text-[11px] font-medium transition-colors ${
                    filterCategory === cat
                      ? 'bg-accent text-white'
                      : 'bg-[#F7F8FA] text-slate-600 hover:bg-slate-200/70 dark:bg-[#161d24] dark:text-slate-300'
                  }`}
                >
                  {cat}
                </button>
              ))}
            </div>
          )}

          {listError ? (
            <div className="rounded-xl bg-rose-500/10 p-3 text-center text-xs text-rose-600 dark:text-rose-300">
              {listError}
            </div>
          ) : loadingList ? (
            <div className="py-8 text-center text-xs text-slate-400">
              正在加载表情库…
            </div>
          ) : stickers.length === 0 ? (
            <div className="rounded-xl border border-dashed border-[#E5E7EB] bg-[#F7F8FA]/60 py-8 text-center dark:border-[#343840] dark:bg-[#161d24]/50">
              <ImagePlus className="mx-auto h-6 w-6 text-slate-400" />
              <p className="mt-2 text-xs text-slate-500 dark:text-slate-400">
                {query || filterCategory
                  ? '没有匹配当前筛选条件的表情'
                  : '尚未导入任何表情，可在上方上传并确认入库'}
              </p>
            </div>
          ) : (
            <div className="grid grid-cols-2 gap-3 sm:grid-cols-3 md:grid-cols-4">
              {stickers.map((sticker) => (
                <button
                  key={sticker.id}
                  type="button"
                  onClick={() => void handlePreviewSticker(sticker)}
                  className="group relative flex flex-col items-center rounded-xl border border-[#E5E7EB] bg-[#F7F8FA]/70 p-2.5 text-left transition-colors hover:border-teal-500/45 dark:border-[#343840] dark:bg-[#161d24]"
                >
                  <div className="relative flex h-20 w-full items-center justify-center">
                    <StickerThumbnail
                      id={sticker.id}
                      alt={sticker.description}
                      className="max-h-20 max-w-full rounded-lg object-contain"
                    />
                    <span className="absolute top-0 right-0 rounded-md bg-black/50 p-1 text-white opacity-0 transition-opacity group-hover:opacity-100">
                      <Maximize2 className="h-3 w-3" />
                    </span>
                  </div>
                  <div className="mt-2 w-full">
                    <div className="truncate text-xs font-medium text-slate-800 dark:text-slate-100">
                      {sticker.description}
                    </div>
                    <div className="mt-0.5 flex items-center justify-between gap-1 text-[10.5px] text-slate-500 dark:text-slate-400">
                      <span className="truncate">{sticker.category}</span>
                      <span className="shrink-0">{sticker.mimeType.replace('image/', '').toUpperCase()}</span>
                    </div>
                    {sticker.keywords.length > 0 && (
                      <div className="mt-1 flex flex-wrap gap-1">
                        {sticker.keywords.slice(0, 3).map((kw) => (
                          <span
                            key={kw}
                            className="rounded bg-white px-1.5 py-0.5 text-[9.5px] text-slate-500 dark:bg-[#1f2329] dark:text-slate-400"
                          >
                            {kw}
                          </span>
                        ))}
                      </div>
                    )}
                  </div>
                </button>
              ))}
            </div>
          )}
        </div>
      </div>

      {/* Preview Lightbox */}
      {previewModal && (
        <div
          onClick={() => setPreviewModal(null)}
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/75 p-4 backdrop-blur-xs"
        >
          <div
            onClick={(e) => e.stopPropagation()}
            className="w-full max-w-md overflow-hidden rounded-2xl border border-[#27323f] bg-white shadow-2xl dark:bg-[#161d24]"
          >
            <div className="flex items-center justify-between border-b border-[#E5E7EB] px-4 py-3 dark:border-[#27323f]">
              <div className="min-w-0">
                <div className="truncate text-sm font-semibold text-slate-900 dark:text-slate-100">
                  {previewModal.sticker.description}
                </div>
                <div className="text-[11px] text-slate-500 dark:text-slate-400">
                  分类：{previewModal.sticker.category}
                  {previewModal.sticker.keywords.length > 0
                    ? ` · ${previewModal.sticker.keywords.join(' / ')}`
                    : ''}
                </div>
              </div>
              <button
                type="button"
                onClick={() => setPreviewModal(null)}
                className="rounded-lg p-1 text-slate-400 hover:bg-slate-100 dark:hover:bg-white/10"
              >
                <X className="h-4 w-4" />
              </button>
            </div>
            <div className="flex items-center justify-center bg-[#F7F8FA] p-6 dark:bg-[#0f1419]">
              <img
                src={previewModal.src}
                alt={previewModal.sticker.description}
                className="max-h-72 max-w-full rounded-xl object-contain"
              />
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
