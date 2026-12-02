import { Check, Gauge, RotateCcw } from 'lucide-react';
import { useEffect, useState } from 'react';
import { MODEL_RATE_LIMIT_PRESETS } from '../data/demoData';
import type { ModelRateLimitConfig, ProviderConfig } from '../types/models';

export function effectiveModelRateLimit(
  provider: Pick<ProviderConfig, 'rpmLimit' | 'tpmLimit' | 'rpdLimit' | 'modelRateLimits'>,
  modelId: string,
): { limit: ModelRateLimitConfig; hasOverride: boolean } {
  const override = provider.modelRateLimits?.[modelId];
  if (override) {
    return {
      limit: {
        rpmLimit: override.rpmLimit ?? 0,
        tpmLimit: override.tpmLimit ?? 0,
        rpdLimit: override.rpdLimit ?? 0,
      },
      hasOverride: true,
    };
  }
  return {
    limit: {
      rpmLimit: provider.rpmLimit ?? 0,
      tpmLimit: provider.tpmLimit ?? 0,
      rpdLimit: provider.rpdLimit ?? 0,
    },
    hasOverride: false,
  };
}

function formatCompactCount(val: number): string {
  if (val <= 0) return '不限';
  if (val >= 1_000_000) {
    const m = val / 1_000_000;
    return Number.isInteger(m) ? `${m}M` : `${m.toFixed(1)}M`;
  }
  if (val >= 1_000) {
    const k = val / 1_000;
    return Number.isInteger(k) ? `${k}K` : `${k.toFixed(1)}K`;
  }
  return String(val);
}

export function formatRateLimitSummary(limit: ModelRateLimitConfig): string {
  const rpm = limit.rpmLimit > 0 ? `${formatCompactCount(limit.rpmLimit)} RPM` : 'RPM不限';
  const tpm = limit.tpmLimit > 0 ? `${formatCompactCount(limit.tpmLimit)} TPM` : 'TPM不限';
  const rpd = limit.rpdLimit > 0 ? `${formatCompactCount(limit.rpdLimit)} RPD` : 'RPD不限';
  return `${rpm} · ${tpm} · ${rpd}`;
}

interface ModelRateLimitEditorProps {
  modelId: string;
  effectiveLimit: ModelRateLimitConfig;
  defaultLimit: ModelRateLimitConfig;
  hasOverride: boolean;
  onSave: (limit: ModelRateLimitConfig) => void;
  onResetToDefault?: () => void;
}

export function ModelRateLimitEditor({
  modelId,
  effectiveLimit,
  defaultLimit,
  hasOverride,
  onSave,
  onResetToDefault,
}: ModelRateLimitEditorProps) {
  const [rpm, setRpm] = useState(String(effectiveLimit.rpmLimit));
  const [tpm, setTpm] = useState(String(effectiveLimit.tpmLimit));
  const [rpd, setRpd] = useState(String(effectiveLimit.rpdLimit));

  useEffect(() => {
    setRpm(String(effectiveLimit.rpmLimit));
    setTpm(String(effectiveLimit.tpmLimit));
    setRpd(String(effectiveLimit.rpdLimit));
  }, [effectiveLimit.rpmLimit, effectiveLimit.tpmLimit, effectiveLimit.rpdLimit]);

  const parseNonNeg = (raw: string, fallback: number): number => {
    const parsed = Number.parseInt(raw.trim(), 10);
    if (!Number.isFinite(parsed) || parsed < 0) return fallback;
    return parsed;
  };

  const handleApply = () => {
    onSave({
      rpmLimit: parseNonNeg(rpm, effectiveLimit.rpmLimit),
      tpmLimit: parseNonNeg(tpm, effectiveLimit.tpmLimit),
      rpdLimit: parseNonNeg(rpd, effectiveLimit.rpdLimit),
    });
  };

  const currentRpm = parseNonNeg(rpm, effectiveLimit.rpmLimit);
  const currentTpm = parseNonNeg(tpm, effectiveLimit.tpmLimit);
  const currentRpd = parseNonNeg(rpd, effectiveLimit.rpdLimit);

  return (
    <div className="space-y-2.5 rounded-xl border border-[#E5E7EB] bg-white p-3 text-xs dark:border-[#343840] dark:bg-[#1a1c21]">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-1.5 text-[11px] font-semibold text-slate-700 dark:text-slate-200">
          <Gauge className="text-accent h-3.5 w-3.5" />
          <span>{modelId} 限额限流配置（到达限额自动分流同档下一模型）</span>
        </div>
        <span className="text-[10.5px] text-slate-400 dark:text-slate-500">
          填 0 表示不限制 ·{' '}
          {hasOverride
            ? '独立配置'
            : `继承供应商默认 (${formatRateLimitSummary(defaultLimit)})`}
        </span>
      </div>

      {/* Quick Presets */}
      <div className="flex flex-wrap gap-1.5">
        {MODEL_RATE_LIMIT_PRESETS.map((preset) => {
          const matched =
            currentRpm === preset.rpmLimit &&
            currentTpm === preset.tpmLimit &&
            currentRpd === preset.rpdLimit;
          return (
            <button
              key={preset.id}
              type="button"
              title={preset.description}
              onClick={() => {
                setRpm(String(preset.rpmLimit));
                setTpm(String(preset.tpmLimit));
                setRpd(String(preset.rpdLimit));
                onSave({
                  rpmLimit: preset.rpmLimit,
                  tpmLimit: preset.tpmLimit,
                  rpdLimit: preset.rpdLimit,
                });
              }}
              className={`rounded-lg px-2 py-1 text-[11px] font-medium transition-colors ${
                matched
                  ? 'bg-accent text-white'
                  : 'border border-[#E5E7EB] bg-[#F7F8FA] text-slate-600 hover:bg-slate-200/70 dark:border-[#343840] dark:bg-[#222429] dark:text-slate-300 dark:hover:bg-white/10'
              }`}
            >
              {preset.label}
            </button>
          );
        })}
      </div>

      {/* Custom RPM / TPM / RPD Inputs */}
      <div className="grid grid-cols-1 gap-2 sm:grid-cols-3">
        <label className="block rounded-lg border border-[#E5E7EB] bg-[#F7F8FA]/80 px-2.5 py-1.5 dark:border-[#343840] dark:bg-[#222429]">
          <span className="block text-[10.5px] text-slate-500 dark:text-slate-400">
            RPM（每分钟请求）
          </span>
          <input
            type="number"
            min={0}
            value={rpm}
            onChange={(e) => setRpm(e.target.value)}
            className="mt-0.5 w-full bg-transparent font-mono text-xs font-medium text-slate-900 outline-none dark:text-slate-100"
          />
        </label>

        <label className="block rounded-lg border border-[#E5E7EB] bg-[#F7F8FA]/80 px-2.5 py-1.5 dark:border-[#343840] dark:bg-[#222429]">
          <span className="block text-[10.5px] text-slate-500 dark:text-slate-400">
            TPM（每分钟 Token）
          </span>
          <input
            type="number"
            min={0}
            step={1000}
            value={tpm}
            onChange={(e) => setTpm(e.target.value)}
            className="mt-0.5 w-full bg-transparent font-mono text-xs font-medium text-slate-900 outline-none dark:text-slate-100"
          />
        </label>

        <label className="block rounded-lg border border-[#E5E7EB] bg-[#F7F8FA]/80 px-2.5 py-1.5 dark:border-[#343840] dark:bg-[#222429]">
          <span className="block text-[10.5px] text-slate-500 dark:text-slate-400">
            RPD（每日请求上限）
          </span>
          <input
            type="number"
            min={0}
            value={rpd}
            onChange={(e) => setRpd(e.target.value)}
            className="mt-0.5 w-full bg-transparent font-mono text-xs font-medium text-slate-900 outline-none dark:text-slate-100"
          />
        </label>
      </div>

      {/* Actions */}
      <div className="flex flex-wrap items-center justify-between gap-2 pt-0.5">
        {hasOverride && onResetToDefault ? (
          <button
            type="button"
            onClick={onResetToDefault}
            className="inline-flex items-center gap-1 rounded-lg border border-[#E5E7EB] px-2.5 py-1 text-[11px] text-slate-600 hover:bg-[#F7F8FA] dark:border-[#343840] dark:text-slate-300 dark:hover:bg-white/5"
          >
            <RotateCcw className="h-3 w-3" />
            <span>恢复继承供应商默认</span>
          </button>
        ) : (
          <span className="text-[11px] text-slate-400 dark:text-slate-500">
            修改上方数值后点击应用生效
          </span>
        )}

        <button
          type="button"
          onClick={handleApply}
          className="bg-accent inline-flex items-center gap-1 rounded-lg px-3 py-1 text-[11px] font-medium text-white"
        >
          <Check className="h-3 w-3" />
          <span>应用限额</span>
        </button>
      </div>
    </div>
  );
}
