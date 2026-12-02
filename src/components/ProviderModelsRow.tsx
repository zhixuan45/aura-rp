import { Check, ChevronDown, ChevronUp, Gauge, Plus, X } from 'lucide-react';
import { useState } from 'react';
import type { ModelRateLimitConfig } from '../types/models';
import {
  formatRateLimitSummary,
  ModelRateLimitEditor,
} from './ModelRateLimitEditor';

interface ProviderModelsRowProps {
  models: string[];
  activeModel: string;
  onSelectModel: (modelId: string) => void;
  onAddModel: (modelId: string) => void;
  onRemoveModel: (modelId: string) => void;
  enableRateLimitCard?: boolean;
  defaultRateLimit?: ModelRateLimitConfig;
  modelRateLimits?: Record<string, ModelRateLimitConfig>;
  onUpdateModelRateLimit?: (
    modelId: string,
    limit: ModelRateLimitConfig | null,
  ) => void;
}

export function ProviderModelsRow({
  models,
  activeModel,
  onSelectModel,
  onAddModel,
  onRemoveModel,
  enableRateLimitCard = false,
  defaultRateLimit,
  modelRateLimits,
  onUpdateModelRateLimit,
}: ProviderModelsRowProps) {
  const [adding, setAdding] = useState(false);
  const [draft, setDraft] = useState('');
  const [expandedModel, setExpandedModel] = useState<string | null>(null);

  const handleConfirmAdd = () => {
    const trimmed = draft.trim();
    if (!trimmed) return;
    onAddModel(trimmed);
    setDraft('');
    setAdding(false);
  };

  if (enableRateLimitCard) {
    const fallbackLimit: ModelRateLimitConfig = defaultRateLimit ?? {
      rpmLimit: 60,
      tpmLimit: 120_000,
      rpdLimit: 0,
    };

    return (
      <div className="space-y-2">
        <div className="flex flex-wrap items-center justify-between gap-2 text-[11px] text-slate-400">
          <span>
            模型列表（点击模型卡片可展开配置 RPM / TPM / RPD 限流参数，到达限流自动分流同档下一模型）
          </span>
        </div>

        <div className="space-y-1.5">
          {models.map((modelId) => {
            const isActive = modelId === activeModel;
            const isExpanded = expandedModel === modelId;
            const override = modelRateLimits?.[modelId];
            const effectiveLimit = override ?? fallbackLimit;

            return (
              <div
                key={modelId}
                className={`overflow-hidden rounded-xl border transition-colors ${
                  isActive
                    ? 'border-teal-500/45 bg-teal-500/[0.04] dark:border-teal-400/35 dark:bg-teal-500/[0.06]'
                    : 'border-[#E5E7EB] bg-[#F7F8FA]/80 dark:border-[#343840] dark:bg-[#222429]'
                }`}
              >
                <div
                  role="button"
                  tabIndex={0}
                  onClick={() =>
                    setExpandedModel((cur) => (cur === modelId ? null : modelId))
                  }
                  onKeyDown={(e) => {
                    if (e.key === 'Enter' || e.key === ' ') {
                      e.preventDefault();
                      setExpandedModel((cur) =>
                        cur === modelId ? null : modelId,
                      );
                    }
                  }}
                  className="flex cursor-pointer flex-wrap items-center justify-between gap-2 px-3 py-2 hover:bg-black/[0.02] dark:hover:bg-white/[0.03]"
                >
                  <div className="flex min-w-0 flex-wrap items-center gap-2">
                    <span className="truncate font-mono text-xs font-semibold text-slate-900 dark:text-slate-100">
                      {modelId}
                    </span>
                    {isActive && (
                      <span className="bg-accent rounded-full px-1.5 py-0.5 font-sans text-[9.5px] font-semibold leading-none text-white">
                        当前主模型
                      </span>
                    )}
                    <span
                      className={`inline-flex items-center gap-1 rounded-md px-1.5 py-0.5 text-[10.5px] ${
                        override
                          ? 'bg-amber-500/12 font-medium text-amber-700 dark:text-amber-300'
                          : 'bg-white text-slate-500 dark:bg-[#2b2e34] dark:text-slate-400'
                      }`}
                    >
                      <Gauge className="h-3 w-3" />
                      <span>
                        {override ? '独立: ' : '默认: '}
                        {formatRateLimitSummary(effectiveLimit)}
                      </span>
                    </span>
                  </div>

                  <div className="flex shrink-0 items-center gap-1.5">
                    {!isActive && (
                      <button
                        type="button"
                        onClick={(e) => {
                          e.stopPropagation();
                          onSelectModel(modelId);
                        }}
                        className="rounded-lg border border-[#E5E7EB] bg-white px-2 py-0.5 text-[11px] font-medium text-slate-600 hover:border-teal-500/50 hover:text-teal-700 dark:border-[#343840] dark:bg-[#2b2e34] dark:text-slate-300 dark:hover:text-teal-300"
                      >
                        设为当前
                      </button>
                    )}

                    {models.length > 1 && (
                      <button
                        type="button"
                        title={`移除模型 ${modelId}`}
                        aria-label={`移除模型 ${modelId}`}
                        onClick={(e) => {
                          e.stopPropagation();
                          if (expandedModel === modelId) {
                            setExpandedModel(null);
                          }
                          onRemoveModel(modelId);
                        }}
                        className="rounded p-1 text-slate-400 hover:bg-black/10 hover:text-rose-500 dark:hover:bg-white/10"
                      >
                        <X className="h-3.5 w-3.5" />
                      </button>
                    )}

                    {isExpanded ? (
                      <ChevronUp className="h-4 w-4 text-slate-400" />
                    ) : (
                      <ChevronDown className="h-4 w-4 text-slate-400" />
                    )}
                  </div>
                </div>

                {isExpanded && onUpdateModelRateLimit && (
                  <div className="border-t border-[#E5E7EB] p-2.5 dark:border-[#2e3239]">
                    <ModelRateLimitEditor
                      modelId={modelId}
                      effectiveLimit={effectiveLimit}
                      defaultLimit={fallbackLimit}
                      hasOverride={Boolean(override)}
                      onSave={(limit) => onUpdateModelRateLimit(modelId, limit)}
                      onResetToDefault={() =>
                        onUpdateModelRateLimit(modelId, null)
                      }
                    />
                  </div>
                )}
              </div>
            );
          })}
        </div>

        <div>
          {!adding ? (
            <button
              type="button"
              title="添加新模型"
              aria-label="添加新模型"
              onClick={() => setAdding(true)}
              className="inline-flex items-center gap-1 rounded-xl border border-dashed border-[#CBD5E1] px-2.5 py-1 text-[11px] font-medium text-slate-500 transition-colors hover:border-teal-500 hover:text-teal-600 dark:border-[#475569] dark:text-slate-400 dark:hover:text-teal-300"
            >
              <Plus className="h-3.5 w-3.5" />
              <span>添加模型 ID</span>
            </button>
          ) : (
            <div className="inline-flex items-center gap-1 rounded-xl border border-teal-500/50 bg-[#F7F8FA] px-2.5 py-1 dark:bg-[#1a1c21]">
              <input
                autoFocus
                value={draft}
                onChange={(e) => setDraft(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === 'Enter') {
                    e.preventDefault();
                    handleConfirmAdd();
                  } else if (e.key === 'Escape') {
                    setAdding(false);
                    setDraft('');
                  }
                }}
                placeholder="输入 Model ID，回车添加"
                className="w-44 bg-transparent font-mono text-[11.5px] text-slate-900 outline-none placeholder:font-sans placeholder:text-slate-400 dark:text-slate-100"
              />
              <button
                type="button"
                onClick={handleConfirmAdd}
                title="确认添加"
                className="text-accent rounded p-0.5 hover:bg-black/5 dark:hover:bg-white/10"
              >
                <Check className="h-3.5 w-3.5" />
              </button>
              <button
                type="button"
                onClick={() => {
                  setAdding(false);
                  setDraft('');
                }}
                title="取消"
                className="rounded p-0.5 text-slate-400 hover:text-slate-600"
              >
                <X className="h-3.5 w-3.5" />
              </button>
            </div>
          )}
        </div>
      </div>
    );
  }

  return (
    <div className="space-y-1.5">
      <div className="text-[11px] text-slate-400">
        模型列表（点击切换当前启用模型，支持 `+` 添加多模型）
      </div>

      <div className="flex flex-wrap items-center gap-1.5">
        {models.map((modelId) => {
          const isActive = modelId === activeModel;
          return (
            <div
              key={modelId}
              className={`inline-flex items-center gap-1 rounded-xl border px-2.5 py-1 text-xs transition-all ${
                isActive
                  ? 'ring-accent bg-accent-soft text-accent border-transparent font-medium'
                  : 'border-[#E5E7EB] bg-[#F7F8FA] text-slate-700 hover:border-slate-300 dark:border-[#343840] dark:bg-[#2b2e34] dark:text-slate-200'
              }`}
            >
              <button
                type="button"
                onClick={() => onSelectModel(modelId)}
                className="inline-flex items-center gap-1.5 font-mono text-[11.5px]"
              >
                <span>{modelId}</span>
                {isActive && (
                  <span className="bg-accent rounded-full px-1.5 py-0.5 font-sans text-[9.5px] font-semibold leading-none text-white">
                    当前
                  </span>
                )}
              </button>

              {models.length > 1 && (
                <button
                  type="button"
                  title={`移除模型 ${modelId}`}
                  aria-label={`移除模型 ${modelId}`}
                  onClick={() => onRemoveModel(modelId)}
                  className="ml-0.5 rounded p-0.5 text-slate-400 hover:bg-black/10 hover:text-rose-500 dark:hover:bg-white/10"
                >
                  <X className="h-3 w-3" />
                </button>
              )}
            </div>
          );
        })}

        {!adding ? (
          <button
            type="button"
            title="添加新模型"
            aria-label="添加新模型"
            onClick={() => setAdding(true)}
            className="inline-flex h-7 w-7 items-center justify-center rounded-xl border border-dashed border-[#CBD5E1] text-slate-500 transition-colors hover:border-teal-500 hover:text-teal-600 dark:border-[#475569] dark:text-slate-400 dark:hover:text-teal-300"
          >
            <Plus className="h-3.5 w-3.5" />
          </button>
        ) : (
          <div className="inline-flex items-center gap-1 rounded-xl border border-teal-500/50 bg-[#F7F8FA] px-2 py-0.5 dark:bg-[#1a1c21]">
            <input
              autoFocus
              value={draft}
              onChange={(e) => setDraft(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === 'Enter') {
                  e.preventDefault();
                  handleConfirmAdd();
                } else if (e.key === 'Escape') {
                  setAdding(false);
                  setDraft('');
                }
              }}
              placeholder="输入 Model ID，回车添加"
              className="w-40 bg-transparent font-mono text-[11.5px] text-slate-900 outline-none placeholder:font-sans placeholder:text-slate-400 dark:text-slate-100"
            />
            <button
              type="button"
              onClick={handleConfirmAdd}
              title="确认添加"
              className="text-accent rounded p-0.5 hover:bg-black/5 dark:hover:bg-white/10"
            >
              <Check className="h-3.5 w-3.5" />
            </button>
            <button
              type="button"
              onClick={() => {
                setAdding(false);
                setDraft('');
              }}
              title="取消"
              className="rounded p-0.5 text-slate-400 hover:text-slate-600"
            >
              <X className="h-3.5 w-3.5" />
            </button>
          </div>
        )}
      </div>
    </div>
  );
}
