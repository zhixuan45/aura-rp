import { Film, Maximize2, Pause, Play, Sparkles, Volume2, X } from 'lucide-react';
import { useMemo, useState } from 'react';
import type { CharacterCard, MediaAttachment, Message, Session } from '../types/models';

export interface GalleryItem {
  attachment: MediaAttachment;
  characterName: string;
  sessionId: string;
  createdAt: number;
}

interface GalleryViewProps {
  sessions: Session[];
  characters: CharacterCard[];
  messagesBySession: Record<string, Message[]>;
  onJumpToSession: (sessionId: string) => void;
}

export function GalleryView({
  sessions,
  characters,
  messagesBySession,
  onJumpToSession,
}: GalleryViewProps) {
  const [selectedItem, setSelectedItem] = useState<GalleryItem | null>(null);
  const [pvOpen, setPvOpen] = useState(false);
  const [pvPlaying, setPvPlaying] = useState(true);
  const [pvSlideIndex, setPvSlideIndex] = useState(0);

  const items = useMemo(() => {
    const charMap = new Map(characters.map((c) => [c.id, c.name]));
    const sessMap = new Map(sessions.map((s) => [s.id, s]));
    const result: GalleryItem[] = [];

    for (const [sessionId, msgList] of Object.entries(messagesBySession)) {
      const sess = sessMap.get(sessionId);
      const characterName =
        (sess ? charMap.get(sess.characterId) : undefined) ?? sess?.title ?? '未知角色';

      for (const msg of msgList) {
        for (const br of msg.branches) {
          for (const att of br.mediaAttachments) {
            if (att.kind === 'illustration') {
              result.push({
                attachment: att,
                characterName,
                sessionId,
                createdAt: br.createdAt || msg.createdAt,
              });
            }
          }
        }
      }
    }

    return result.sort((a, b) => b.createdAt - a.createdAt);
  }, [sessions, characters, messagesBySession]);

  const activePvSlide = items[pvSlideIndex] ?? items[0];

  return (
    <div className="aura-scroll flex-1 overflow-y-auto bg-[#F7F8FA] dark:bg-[#0f1419]">
      <div className="pt-safe mx-auto max-w-5xl px-4 py-5 md:px-8 md:py-7">
        <div className="mb-5 flex flex-wrap items-center justify-between gap-3">
          <div>
            <h1 className="text-lg font-semibold text-slate-900 dark:text-slate-100">
              剧情画廊
            </h1>
            <p className="mt-0.5 text-xs text-slate-500 dark:text-slate-400">
              自动归档剧情插画，支持 Ken Burns 动态运镜 + TTS 字幕一键合成 PV
            </p>
          </div>
        </div>

        {/* Highlighted 1-tap PV Card */}
        <div className="mb-6 overflow-hidden rounded-2xl border border-teal-500/25 bg-gradient-to-r from-teal-950 via-slate-900 to-emerald-950 p-5 text-white shadow-sm">
          <div className="flex flex-col justify-between gap-4 sm:flex-row sm:items-center">
            <div className="space-y-1.5">
              <div className="inline-flex items-center gap-1.5 rounded-full bg-teal-500/20 px-2.5 py-0.5 text-[11px] font-medium text-teal-200">
                <Film className="h-3.5 w-3.5" />
                <span>Media Pipeline · Ken Burns + TTS 旁白</span>
              </div>
              <h2 className="text-base font-semibold">
                一键合成剧情 PV（0:15 精华短片）
              </h2>
              <p className="text-xs text-slate-300">
                已收录 {items.length} 张场景插画，自动对齐角色台词与情感字幕。
              </p>
            </div>

            <button
              type="button"
              disabled={items.length === 0}
              onClick={() => {
                setPvSlideIndex(0);
                setPvPlaying(true);
                setPvOpen(true);
              }}
              className="inline-flex shrink-0 items-center justify-center gap-2 rounded-xl bg-emerald-500 px-4 py-2.5 text-xs font-semibold text-slate-950 transition-colors hover:bg-emerald-400 disabled:opacity-45"
            >
              <Play className="h-4 w-4 fill-current" />
              <span>立即合成并预览 PV</span>
            </button>
          </div>
        </div>

        {/* Illustrations Grid */}
        {items.length === 0 ? (
          <div className="rounded-2xl border border-dashed border-[#E5E7EB] bg-white py-14 text-center text-xs text-slate-400 dark:border-[#27323f] dark:bg-[#161d24] dark:text-slate-500">
            暂无剧情插画，可在对话中点击「+ → 生成场景插画」创建。
          </div>
        ) : (
          <div className="grid grid-cols-1 gap-4 sm:grid-cols-2 lg:grid-cols-3">
            {items.map((item) => (
              <div
                key={item.attachment.id}
                className="group overflow-hidden rounded-2xl border border-[#E5E7EB] bg-white transition-shadow hover:shadow-md dark:border-[#27323f] dark:bg-[#161d24]"
              >
                <button
                  type="button"
                  onClick={() => setSelectedItem(item)}
                  className="relative block w-full overflow-hidden bg-slate-100 dark:bg-slate-800"
                >
                  <img
                    src={item.attachment.urlOrHash}
                    alt={item.attachment.prompt}
                    className="h-44 w-full object-cover transition-transform duration-300 group-hover:scale-105"
                  />
                  <span className="absolute left-2.5 top-2.5 inline-flex items-center gap-1 rounded-full bg-black/55 px-2 py-0.5 text-[10.5px] font-medium text-white backdrop-blur-xs">
                    <Sparkles className="h-3 w-3 text-emerald-300" />
                    {item.characterName}
                  </span>
                  <span className="absolute bottom-2.5 right-2.5 flex h-7 w-7 items-center justify-center rounded-full bg-black/50 text-white opacity-0 transition-opacity group-hover:opacity-100">
                    <Maximize2 className="h-3.5 w-3.5" />
                  </span>
                </button>

                <div className="flex items-center justify-between gap-2 px-3.5 py-2.5">
                  <p className="line-clamp-1 text-xs text-slate-600 dark:text-slate-300">
                    {item.attachment.prompt}
                  </p>
                  <button
                    type="button"
                    onClick={() => onJumpToSession(item.sessionId)}
                    className="shrink-0 text-[11px] font-medium text-teal-600 hover:underline dark:text-teal-400"
                  >
                    回看对话
                  </button>
                </div>
              </div>
            ))}
          </div>
        )}
      </div>

      {/* Illustration Lightbox */}
      {selectedItem && (
        <div
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/80 p-4 backdrop-blur-xs"
          onClick={() => setSelectedItem(null)}
        >
          <div
            className="relative max-h-[90vh] w-full max-w-3xl overflow-hidden rounded-2xl bg-[#11171e] shadow-2xl"
            onClick={(e) => e.stopPropagation()}
          >
            <button
              type="button"
              onClick={() => setSelectedItem(null)}
              className="absolute right-3 top-3 z-10 flex h-8 w-8 items-center justify-center rounded-full bg-black/50 text-white hover:bg-black/75"
            >
              <X className="h-4 w-4" />
            </button>
            <img
              src={selectedItem.attachment.urlOrHash}
              alt={selectedItem.attachment.prompt}
              className="max-h-[75vh] w-full object-contain"
            />
            <div className="flex items-center justify-between gap-3 border-t border-white/10 px-4 py-3 text-xs text-slate-300">
              <span className="truncate">{selectedItem.attachment.prompt}</span>
              <button
                type="button"
                onClick={() => {
                  const sid = selectedItem.sessionId;
                  setSelectedItem(null);
                  onJumpToSession(sid);
                }}
                className="shrink-0 rounded-lg bg-teal-600 px-3 py-1.5 text-xs font-medium text-white hover:bg-teal-500"
              >
                前往该对话
              </button>
            </div>
          </div>
        </div>
      )}

      {/* 1-Tap PV Preview Modal */}
      {pvOpen && activePvSlide && (
        <div
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/80 p-4 backdrop-blur-xs"
          onClick={() => setPvOpen(false)}
        >
          <div
            className="w-full max-w-2xl overflow-hidden rounded-2xl border border-white/10 bg-[#0b1118] text-white shadow-2xl"
            onClick={(e) => e.stopPropagation()}
          >
            <div className="flex items-center justify-between border-b border-white/10 px-4 py-3">
              <div className="flex items-center gap-2 text-xs font-medium text-emerald-300">
                <Film className="h-4 w-4" />
                <span>剧情 PV 预览 · {activePvSlide.characterName}</span>
              </div>
              <button
                type="button"
                onClick={() => setPvOpen(false)}
                className="rounded-lg p-1 text-slate-400 hover:bg-white/10 hover:text-white"
              >
                <X className="h-4 w-4" />
              </button>
            </div>

            <div className="relative h-64 overflow-hidden bg-black sm:h-80">
              <img
                src={activePvSlide.attachment.urlOrHash}
                alt={activePvSlide.attachment.prompt}
                className={`h-full w-full object-cover ${pvPlaying ? 'animate-ken-burns' : ''}`}
              />
              <div className="absolute inset-x-0 bottom-0 bg-gradient-to-t from-black/85 via-black/40 to-transparent px-5 pb-4 pt-10 text-center">
                <p className="text-sm font-medium text-white drop-shadow">
                  「{activePvSlide.attachment.prompt}」
                </p>
                <div className="mt-2 inline-flex items-center gap-1.5 rounded-full bg-white/15 px-2.5 py-0.5 text-[11px] text-teal-200 backdrop-blur-xs">
                  <Volume2 className="h-3 w-3" />
                  <span>TTS 配音轨 · Ken Burns 缓慢推镜</span>
                </div>
              </div>
            </div>

            <div className="flex items-center justify-between px-4 py-3">
              <div className="flex items-center gap-2">
                <button
                  type="button"
                  onClick={() => setPvPlaying((p) => !p)}
                  className="inline-flex items-center gap-1.5 rounded-xl bg-teal-600 px-3 py-1.5 text-xs font-medium text-white hover:bg-teal-500"
                >
                  {pvPlaying ? <Pause className="h-3.5 w-3.5" /> : <Play className="h-3.5 w-3.5" />}
                  <span>{pvPlaying ? '暂停' : '播放'}</span>
                </button>
                <span className="text-xs text-slate-400">
                  镜头 {pvSlideIndex + 1} / {items.length}
                </span>
              </div>

              <div className="flex items-center gap-1.5">
                {items.map((slide, idx) => (
                  <button
                    key={slide.attachment.id}
                    type="button"
                    onClick={() => setPvSlideIndex(idx)}
                    className={`h-2 rounded-full transition-all ${
                      idx === pvSlideIndex
                        ? 'w-5 bg-emerald-400'
                        : 'w-2 bg-slate-600 hover:bg-slate-500'
                    }`}
                    aria-label={`切换到镜头 ${idx + 1}`}
                  />
                ))}
              </div>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
