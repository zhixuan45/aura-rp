import { ImageOff } from 'lucide-react';
import { useEffect, useState } from 'react';
import ReactMarkdown from 'react-markdown';
import remarkGfm from 'remark-gfm';
import { getStickerImage } from '../services/stickers';

const stickerImageCache = new Map<string, string>();
const stickerInFlight = new Map<string, Promise<string>>();

export function loadStickerImage(id: string): Promise<string> {
  const cached = stickerImageCache.get(id);
  if (cached) {
    return Promise.resolve(cached);
  }
  const existing = stickerInFlight.get(id);
  if (existing) {
    return existing;
  }
  const promise = getStickerImage({ id })
    .then((dataUrl) => {
      stickerImageCache.set(id, dataUrl);
      stickerInFlight.delete(id);
      return dataUrl;
    })
    .catch((err) => {
      stickerInFlight.delete(id);
      throw err;
    });
  stickerInFlight.set(id, promise);
  return promise;
}

export function StickerThumbnail({
  id,
  alt,
  className = 'h-16 w-16 object-contain',
}: {
  id: string;
  alt: string;
  className?: string;
}) {
  const [src, setSrc] = useState<string | null>(
    () => stickerImageCache.get(id) ?? null,
  );
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    let active = true;
    const cached = stickerImageCache.get(id);
    if (cached) {
      setSrc(cached);
      setFailed(false);
      return () => {
        active = false;
      };
    }
    setSrc(null);
    setFailed(false);
    loadStickerImage(id)
      .then((dataUrl) => {
        if (active) {
          setSrc(dataUrl);
          setFailed(false);
        }
      })
      .catch(() => {
        if (active) {
          setSrc(null);
          setFailed(true);
        }
      });
    return () => {
      active = false;
    };
  }, [id]);

  if (failed || !src) {
    return (
      <div
        className={`flex flex-col items-center justify-center rounded-lg bg-slate-100 text-[10px] text-slate-400 dark:bg-slate-800/70 dark:text-slate-500 ${className}`}
      >
        <ImageOff className="h-4 w-4" />
        {failed && <span className="mt-0.5 px-1 text-center leading-tight">缺图</span>}
      </div>
    );
  }

  return (
    <img
      src={src}
      alt={alt}
      onError={() => setFailed(true)}
      className={className}
    />
  );
}

type ContentPart =
  | { type: 'text'; text: string }
  | { type: 'sticker'; id: string };

const STICKER_SEGMENT_REGEX = /(\[\[sticker:[A-Za-z0-9_-]{1,128}\]\])/g;
const STICKER_ID_EXTRACT_REGEX = /^\[\[sticker:([A-Za-z0-9_-]{1,128})\]\]$/;

function splitContentByStickerMarkers(content: string): ContentPart[] {
  const segments = content.split(STICKER_SEGMENT_REGEX);
  const parts: ContentPart[] = [];
  for (const segment of segments) {
    if (!segment) continue;
    const match = segment.match(STICKER_ID_EXTRACT_REGEX);
    if (match) {
      parts.push({ type: 'sticker', id: match[1] });
    } else {
      parts.push({ type: 'text', text: segment });
    }
  }
  return parts;
}

interface MessageContentWithStickersProps {
  content: string;
  stickerDescriptions?: Record<string, string>;
  isUser: boolean;
  onPreviewSticker?: (dataUrl: string, description: string) => void;
}

export function MessageContentWithStickers({
  content,
  stickerDescriptions,
  isUser,
  onPreviewSticker,
}: MessageContentWithStickersProps) {
  if (!content.includes('[[sticker:')) {
    return (
      <div className="ml-markdown">
        <ReactMarkdown remarkPlugins={[remarkGfm]}>{content}</ReactMarkdown>
      </div>
    );
  }

  const parts = splitContentByStickerMarkers(content);
  type RenderBlock =
    | { type: 'text'; text: string; key: string }
    | { type: 'stickers'; items: { id: string; key: string }[]; key: string };

  const blocks: RenderBlock[] = [];
  parts.forEach((part, index) => {
    if (part.type === 'text') {
      if (!part.text.trim()) return;
      blocks.push({ type: 'text', text: part.text, key: `txt-${index}` });
    } else {
      const prev = blocks[blocks.length - 1];
      if (prev && prev.type === 'stickers') {
        prev.items.push({ id: part.id, key: `stk-${index}-${part.id}` });
      } else {
        blocks.push({
          type: 'stickers',
          items: [{ id: part.id, key: `stk-${index}-${part.id}` }],
          key: `stk-grp-${index}`,
        });
      }
    }
  });

  if (blocks.length === 0) {
    return (
      <div className="ml-markdown">
        <ReactMarkdown remarkPlugins={[remarkGfm]}>{content}</ReactMarkdown>
      </div>
    );
  }

  return (
    <div className="space-y-2">
      {blocks.map((block) => {
        if (block.type === 'text') {
          return (
            <div key={block.key} className="ml-markdown">
              <ReactMarkdown remarkPlugins={[remarkGfm]}>{block.text}</ReactMarkdown>
            </div>
          );
        }
        return (
          <div key={block.key} className="flex flex-wrap items-center gap-2">
            {block.items.map((item) => (
              <InlineStickerItem
                key={item.key}
                id={item.id}
                historicalDescription={stickerDescriptions?.[item.id]}
                isUser={isUser}
                onPreviewSticker={onPreviewSticker}
              />
            ))}
          </div>
        );
      })}
    </div>
  );
}

function InlineStickerItem({
  id,
  historicalDescription,
  isUser,
  onPreviewSticker,
}: {
  id: string;
  historicalDescription?: string;
  isUser: boolean;
  onPreviewSticker?: (dataUrl: string, description: string) => void;
}) {
  const [src, setSrc] = useState<string | null>(
    () => stickerImageCache.get(id) ?? null,
  );
  const [missing, setMissing] = useState(false);

  const description = historicalDescription?.trim() || '未知表情';
  const semanticLabel = `〔表情：${description}〕`;

  useEffect(() => {
    let active = true;
    const cached = stickerImageCache.get(id);
    if (cached) {
      setSrc(cached);
      setMissing(false);
      return () => {
        active = false;
      };
    }
    setSrc(null);
    setMissing(false);
    loadStickerImage(id)
      .then((dataUrl) => {
        if (active) {
          setSrc(dataUrl);
          setMissing(false);
        }
      })
      .catch(() => {
        if (active) {
          setSrc(null);
          setMissing(true);
        }
      });
    return () => {
      active = false;
    };
  }, [id]);

  if (missing) {
    return (
      <span
        className={`inline-flex items-center gap-1.5 rounded-xl border px-2.5 py-1.5 text-xs ${
          isUser
            ? 'border-white/25 bg-white/15 text-white'
            : 'border-amber-500/35 bg-amber-500/10 text-amber-800 dark:text-amber-200'
        }`}
      >
        <ImageOff className="h-3.5 w-3.5 shrink-0 opacity-80" />
        <span>{semanticLabel}</span>
        <span
          className={`rounded px-1.5 py-0.5 text-[10px] font-medium ${
            isUser
              ? 'bg-white/20 text-white'
              : 'bg-amber-500/20 text-amber-700 dark:text-amber-300'
          }`}
        >
          图片已缺失
        </span>
      </span>
    );
  }

  if (!src) {
    return (
      <span
        className={`inline-flex h-24 w-24 items-center justify-center rounded-xl border text-[11px] ${
          isUser
            ? 'border-white/20 bg-white/10 text-white/80'
            : 'border-[#E5E7EB] bg-[#F7F8FA] text-slate-400 dark:border-[#27323f] dark:bg-[#1f2933]'
        }`}
      >
        加载中…
      </span>
    );
  }

  return (
    <button
      type="button"
      title={semanticLabel}
      onClick={() => onPreviewSticker?.(src, semanticLabel)}
      className="group relative inline-flex overflow-hidden rounded-xl border border-black/10 bg-white/80 p-1 transition-transform hover:scale-[1.02] dark:border-white/10 dark:bg-slate-900/40"
    >
      <img
        src={src}
        alt={semanticLabel}
        onError={() => setMissing(true)}
        className="max-h-32 max-w-[160px] rounded-lg object-contain"
      />
    </button>
  );
}
