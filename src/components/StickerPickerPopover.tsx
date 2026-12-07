import { Search, Settings2, Smile, X } from 'lucide-react';
import { useEffect, useState } from 'react';
import { listStickers } from '../services/stickers';
import type { Sticker } from '../types/models';
import { StickerThumbnail } from './MessageContentWithStickers';

interface StickerPickerPopoverProps {
  open: boolean;
  enabled: boolean;
  libraryVersion: number;
  onClose: () => void;
  onSelectSticker: (sticker: Sticker) => void;
  onOpenExperimentalSettings: () => void;
}

export function StickerPickerPopover({
  open,
  enabled,
  libraryVersion,
  onClose,
  onSelectSticker,
  onOpenExperimentalSettings,
}: StickerPickerPopoverProps) {
  const [query, setQuery] = useState('');
  const [selectedCategory, setSelectedCategory] = useState<string>('');
  const [categories, setCategories] = useState<string[]>([]);
  const [stickers, setStickers] = useState<Sticker[]>([]);
  const [loading, setLoading] = useState(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    let active = true;
    listStickers()
      .then((all) => {
        if (!active) return;
        const uniqueCategories = Array.from(
          new Set(all.map((s) => s.category.trim()).filter(Boolean)),
        );
        setCategories(uniqueCategories);
      })
      .catch(() => {});
    return () => {
      active = false;
    };
  }, [open, libraryVersion]);

  useEffect(() => {
    if (!open) return;
    let active = true;
    setLoading(true);
    setErrorMsg(null);
    listStickers({
      query: query.trim() || undefined,
      category: selectedCategory || undefined,
    })
      .then((list) => {
        if (active) {
          setStickers(list);
        }
      })
      .catch((err) => {
        if (active) {
          setErrorMsg(err instanceof Error ? err.message : '加载表情库失败');
        }
      })
      .finally(() => {
        if (active) {
          setLoading(false);
        }
      });
    return () => {
      active = false;
    };
  }, [open, query, selectedCategory, libraryVersion]);

  if (!open) return null;

  return (
    <>
      <div
        className="fixed inset-0 z-10 md:hidden bg-black/25 backdrop-blur-[1px]"
        onClick={onClose}
      />
      <div className="pb-safe fixed inset-x-0 bottom-0 z-20 flex max-h-[72vh] flex-col rounded-t-3xl border border-[#E5E7EB] bg-white shadow-2xl md:absolute md:inset-x-auto md:bottom-16 md:left-5 md:max-h-[420px] md:w-88 md:rounded-2xl dark:border-[#27323f] dark:bg-[#161d24]">
        {/* Header */}
        <div className="flex items-center justify-between border-b border-[#E5E7EB] px-3.5 py-2.5 dark:border-[#27323f]">
          <div className="flex items-center gap-1.5 text-xs font-semibold text-slate-800 dark:text-slate-100">
            <Smile className="text-accent h-4 w-4" />
            <span>聊天表情包</span>
          </div>
          <div className="flex items-center gap-1">
            <button
              type="button"
              onClick={() => {
                onClose();
                onOpenExperimentalSettings();
              }}
              className="inline-flex items-center gap-1 rounded-lg px-2 py-1 text-[11px] font-medium text-teal-600 hover:bg-teal-500/10 dark:text-teal-400"
            >
              <Settings2 className="h-3 w-3" />
              <span>导入与管理</span>
            </button>
            <button
              type="button"
              onClick={onClose}
              aria-label="关闭表情面板"
              className="rounded-lg p-1 text-slate-400 hover:bg-slate-100 hover:text-slate-700 dark:hover:bg-white/10 dark:hover:text-slate-200"
            >
              <X className="h-3.5 w-3.5" />
            </button>
          </div>
        </div>

        {/* Search & Category */}
        <div className="space-y-2 border-b border-[#E5E7EB] px-3 py-2.5 dark:border-[#27323f]">
          <div className="flex items-center gap-2 rounded-xl border border-[#E5E7EB] bg-[#F7F8FA] px-2.5 py-1.5 dark:border-[#27323f] dark:bg-[#1f2933]">
            <Search className="h-3.5 w-3.5 shrink-0 text-slate-400" />
            <input
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="搜索分类、关键词或描述…"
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

          {categories.length > 0 && (
            <div className="flex flex-wrap gap-1">
              <button
                type="button"
                onClick={() => setSelectedCategory('')}
                className={`rounded-full px-2 py-0.5 text-[10.5px] font-medium transition-colors ${
                  selectedCategory === ''
                    ? 'bg-accent text-white'
                    : 'bg-[#F7F8FA] text-slate-600 hover:bg-slate-200/70 dark:bg-[#1f2933] dark:text-slate-300'
                }`}
              >
                全部
              </button>
              {categories.map((cat) => (
                <button
                  key={cat}
                  type="button"
                  onClick={() =>
                    setSelectedCategory((prev) => (prev === cat ? '' : cat))
                  }
                  className={`rounded-full px-2 py-0.5 text-[10.5px] font-medium transition-colors ${
                    selectedCategory === cat
                      ? 'bg-accent text-white'
                      : 'bg-[#F7F8FA] text-slate-600 hover:bg-slate-200/70 dark:bg-[#1f2933] dark:text-slate-300'
                  }`}
                >
                  {cat}
                </button>
              ))}
            </div>
          )}
        </div>

        {/* Disabled banner if turned off */}
        {!enabled && (
          <div className="border-b border-amber-500/20 bg-amber-500/10 px-3 py-2 text-[11px] text-amber-800 dark:text-amber-200">
            聊天表情包已关闭，当前仅可浏览，无法向消息新插入表情。
          </div>
        )}

        {/* Sticker grid */}
        <div className="ml-scroll flex-1 overflow-y-auto p-3">
          {errorMsg ? (
            <div className="rounded-xl bg-rose-500/10 p-3 text-center text-xs text-rose-600 dark:text-rose-300">
              {errorMsg}
            </div>
          ) : loading ? (
            <div className="py-10 text-center text-xs text-slate-400">
              正在加载表情…
            </div>
          ) : stickers.length === 0 ? (
            <div className="py-8 text-center">
              <p className="text-xs text-slate-500 dark:text-slate-400">
                {query || selectedCategory
                  ? '没有匹配当前搜索条件的表情'
                  : '还没有已入库的表情包'}
              </p>
              <button
                type="button"
                onClick={() => {
                  onClose();
                  onOpenExperimentalSettings();
                }}
                className="text-accent mt-2 text-xs font-medium hover:underline"
              >
                前往实验性功能导入表情 →
              </button>
            </div>
          ) : (
            <div className="grid grid-cols-3 gap-2">
              {stickers.map((sticker) => (
                <button
                  key={sticker.id}
                  type="button"
                  disabled={!enabled}
                  title={`${sticker.category} · ${sticker.description}`}
                  onClick={() => onSelectSticker(sticker)}
                  className="group flex flex-col items-center rounded-xl border border-[#E5E7EB] bg-[#F7F8FA]/70 p-2 text-center transition-colors hover:border-teal-500/50 hover:bg-white disabled:cursor-not-allowed disabled:opacity-50 dark:border-[#27323f] dark:bg-[#1f2933]/60 dark:hover:bg-[#1f2933]"
                >
                  <StickerThumbnail
                    id={sticker.id}
                    alt={sticker.description}
                    className="h-16 w-16 rounded-lg object-contain"
                  />
                  <span className="mt-1.5 line-clamp-1 w-full text-[10.5px] font-medium text-slate-700 dark:text-slate-200">
                    {sticker.description}
                  </span>
                  <span className="line-clamp-1 w-full text-[9.5px] text-slate-400">
                    {sticker.category}
                  </span>
                </button>
              ))}
            </div>
          )}
        </div>
      </div>
    </>
  );
}
