import { Check, Plus, X } from 'lucide-react';
import { useState } from 'react';

interface ProviderModelsRowProps {
  models: string[];
  activeModel: string;
  onSelectModel: (modelId: string) => void;
  onAddModel: (modelId: string) => void;
  onRemoveModel: (modelId: string) => void;
}

export function ProviderModelsRow({
  models,
  activeModel,
  onSelectModel,
  onAddModel,
  onRemoveModel,
}: ProviderModelsRowProps) {
  const [adding, setAdding] = useState(false);
  const [draft, setDraft] = useState('');

  const handleConfirmAdd = () => {
    const trimmed = draft.trim();
    if (!trimmed) return;
    onAddModel(trimmed);
    setDraft('');
    setAdding(false);
  };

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
