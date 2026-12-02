import {
  ArrowDown,
  ArrowUp,
  ChevronDown,
  ChevronUp,
  Crown,
  Gauge,
  Layers,
  MessageCircle,
  Trash2,
} from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';
import { DEFAULT_MODEL_TIER_CONFIG } from '../data/demoData';
import {
  effectiveModels,
  getModelTierConfig,
  updateModelTierConfig,
} from '../services/tauriBridge';
import type {
  ModelRateLimitConfig,
  ModelTier,
  ModelTierRoutingConfig,
  ProviderConfig,
  TierModelRef,
} from '../types/models';
import {
  effectiveModelRateLimit,
  formatRateLimitSummary,
  ModelRateLimitEditor,
} from './ModelRateLimitEditor';

interface ModelTierRoutingPanelProps {
  providers: ProviderConfig[];
  onSaveProvider?: (config: ProviderConfig, apiKey?: string) => Promise<void>;
  onShowToast?: (msg: string) => void;
}

function refEquals(a: TierModelRef, b: TierModelRef): boolean {
  return a.providerId === b.providerId && a.modelId === b.modelId;
}

export function ModelTierRoutingPanel({
  providers,
  onSaveProvider,
  onShowToast,
}: ModelTierRoutingPanelProps) {
  const [config, setConfig] = useState<ModelTierRoutingConfig>(
    DEFAULT_MODEL_TIER_CONFIG,
  );
  const [saving, setSaving] = useState(false);
  const [expandedRateKey, setExpandedRateKey] = useState<string | null>(null);

  useEffect(() => {
    void getModelTierConfig()
      .then(setConfig)
      .catch(() => {});
  }, []);

  const enabledModels = useMemo(() => {
    const sorted = [...providers]
      .filter((p) => p.enabled)
      .sort((a, b) => a.priority - b.priority);
    const items: Array<{
      key: string;
      provider: ProviderConfig;
      modelId: string;
    }> = [];
    for (const provider of sorted) {
      for (const modelId of effectiveModels(provider)) {
        items.push({
          key: `${provider.id}::${modelId}`,
          provider,
          modelId,
        });
      }
    }
    return items;
  }, [providers]);

  const providerMap = useMemo(() => {
    const map = new Map<string, ProviderConfig>();
    for (const p of providers) {
      map.set(p.id, p);
    }
    return map;
  }, [providers]);

  const persistConfig = async (next: ModelTierRoutingConfig, notice?: string) => {
    setConfig(next);
    setSaving(true);
    try {
      const saved = await updateModelTierConfig(next);
      setConfig(saved);
      if (notice) {
        onShowToast?.(notice);
      }
    } catch (err) {
      onShowToast?.(
        err instanceof Error ? err.message : '保存模型分层配置失败',
      );
    } finally {
      setSaving(false);
    }
  };

  const getAssignedTier = (
    providerId: string,
    modelId: string,
  ): ModelTier | 'unassigned' => {
    const target: TierModelRef = { providerId, modelId };
    if (config.highTier.some((item) => refEquals(item, target))) return 'high';
    if (config.lowTier.some((item) => refEquals(item, target))) return 'low';
    return 'unassigned';
  };

  const setModelTier = (
    providerId: string,
    modelId: string,
    tier: ModelTier | 'unassigned',
  ) => {
    const target: TierModelRef = { providerId, modelId };
    const nextHigh = config.highTier.filter((item) => !refEquals(item, target));
    const nextLow = config.lowTier.filter((item) => !refEquals(item, target));

    if (tier === 'high') {
      nextHigh.push(target);
    } else if (tier === 'low') {
      nextLow.push(target);
    }

    void persistConfig({
      ...config,
      highTier: nextHigh,
      lowTier: nextLow,
    });
  };

  const moveInPool = (tier: ModelTier, index: number, direction: -1 | 1) => {
    const pool = tier === 'high' ? [...config.highTier] : [...config.lowTier];
    const targetIdx = index + direction;
    if (targetIdx < 0 || targetIdx >= pool.length) return;
    [pool[index], pool[targetIdx]] = [pool[targetIdx], pool[index]];
    void persistConfig({
      ...config,
      highTier: tier === 'high' ? pool : config.highTier,
      lowTier: tier === 'low' ? pool : config.lowTier,
    });
  };

  const removeFromPool = (tier: ModelTier, ref: TierModelRef) => {
    void persistConfig({
      ...config,
      highTier:
        tier === 'high'
          ? config.highTier.filter((item) => !refEquals(item, ref))
          : config.highTier,
      lowTier:
        tier === 'low'
          ? config.lowTier.filter((item) => !refEquals(item, ref))
          : config.lowTier,
    });
  };

  const handleSaveModelRateLimit = async (
    provider: ProviderConfig,
    modelId: string,
    limit: ModelRateLimitConfig | null,
  ) => {
    if (!onSaveProvider) return;
    const nextLimits = { ...(provider.modelRateLimits ?? {}) };
    if (limit === null) {
      delete nextLimits[modelId];
    } else {
      nextLimits[modelId] = limit;
    }
    await onSaveProvider({
      ...provider,
      modelRateLimits: nextLimits,
    });
    onShowToast?.(
      limit === null
        ? `已恢复 ${modelId} 继承供应商默认限额`
        : `已更新 ${modelId} 限流参数`,
    );
  };

  return (
    <div className="space-y-3">
      <div className="flex items-center justify-between">
        <div className="flex items-center gap-2">
          <Layers className="text-accent h-4 w-4" />
          <h3 className="text-xs font-semibold uppercase tracking-wide text-slate-500 dark:text-slate-400">
            高 / 低两档模型分层路由（手动划定）
          </h3>
        </div>
        <button
          type="button"
          role="switch"
          aria-checked={config.enabled}
          onClick={() =>
            void persistConfig(
              { ...config, enabled: !config.enabled },
              !config.enabled
                ? '已启用高/低两档模型分层'
                : '已关闭模型分层，恢复全局优先级路由',
            )
          }
          className={`inline-flex items-center gap-1.5 rounded-full px-3 py-1 text-xs font-medium transition-colors ${
            config.enabled
              ? 'bg-accent text-white'
              : 'bg-slate-200 text-slate-600 dark:bg-[#2b2e34] dark:text-slate-300'
          }`}
        >
          <span>
            {config.enabled ? '分层路由已启用' : '未启用（按供应商优先级）'}
          </span>
        </button>
      </div>

      <div className="space-y-4 rounded-2xl border border-[#E5E7EB] bg-white p-4 dark:border-[#2e3239] dark:bg-[#222429]">
        <p className="text-xs leading-relaxed text-slate-500 dark:text-slate-400">
          由于部分高 Agent/推理能力模型在角色扮演上的沉浸感未必理想，本系统
          <strong className="font-semibold text-slate-700 dark:text-slate-200">
            完全由你手动划定
          </strong>
          每个模型的档位归属：
          <span className="ml-1 font-medium text-amber-600 dark:text-amber-400">
            高档
          </span>
          负责撰写人设、编译低档强化指令、微调低档参数与深度重生成；
          <span className="ml-1 font-medium text-teal-600 dark:text-teal-400">
            低档
          </span>
          负责日常高频聊天与常规短期记忆提炼。
          同一档位内当某个模型达到 RPM / TPM / RPD 限额或收到上游 429 时，自动分流到同档位下一个模型。
        </p>

        {/* Manual assignment matrix */}
        <div className="space-y-2">
          <div className="flex items-center justify-between text-[11px] font-medium text-slate-500 dark:text-slate-400">
            <span>
              手动分配已启用模型 ({enabledModels.length}) · 点击模型卡片可展开修改 RPM / TPM / RPD
            </span>
            {saving && (
              <span className="text-teal-600 dark:text-teal-400">保存中…</span>
            )}
          </div>

          {enabledModels.length === 0 ? (
            <div className="rounded-xl bg-[#F7F8FA] p-3 text-xs text-slate-400 dark:bg-[#1a1c21] dark:text-slate-500">
              当前暂无已启用的模型，请先在上方供应商卡片中启用节点并配置模型 ID。
            </div>
          ) : (
            <div className="divide-y divide-[#E5E7EB] overflow-hidden rounded-xl border border-[#E5E7EB] dark:divide-[#2e3239] dark:border-[#343840]">
              {enabledModels.map(({ key, provider, modelId }) => {
                const assigned = getAssignedTier(provider.id, modelId);
                const isExpanded = expandedRateKey === key;
                const { limit, hasOverride } = effectiveModelRateLimit(
                  provider,
                  modelId,
                );
                const defaultLimit: ModelRateLimitConfig = {
                  rpmLimit: provider.rpmLimit ?? 0,
                  tpmLimit: provider.tpmLimit ?? 0,
                  rpdLimit: provider.rpdLimit ?? 0,
                };

                return (
                  <div
                    key={key}
                    className="bg-[#F7F8FA]/60 dark:bg-[#1a1c21]/70"
                  >
                    <div className="flex flex-wrap items-center justify-between gap-2 px-3 py-2">
                      <button
                        type="button"
                        onClick={() =>
                          setExpandedRateKey((cur) =>
                            cur === key ? null : key,
                          )
                        }
                        className="flex min-w-0 flex-1 items-center gap-2 text-left"
                      >
                        <div className="min-w-0 flex-1">
                          <div className="flex flex-wrap items-center gap-2">
                            <span className="truncate font-mono text-xs font-medium text-slate-800 dark:text-slate-100">
                              {modelId}
                            </span>
                            <span
                              className={`inline-flex items-center gap-1 rounded-md px-1.5 py-0.5 text-[10.5px] ${
                                hasOverride
                                  ? 'bg-amber-500/12 font-medium text-amber-700 dark:text-amber-300'
                                  : 'bg-white text-slate-500 dark:bg-[#2b2e34] dark:text-slate-400'
                              }`}
                            >
                              <Gauge className="h-3 w-3" />
                              <span>{formatRateLimitSummary(limit)}</span>
                            </span>
                          </div>
                          <div className="mt-0.5 truncate text-[11px] text-slate-500 dark:text-slate-400">
                            {provider.name}
                          </div>
                        </div>

                        {onSaveProvider &&
                          (isExpanded ? (
                            <ChevronUp className="h-4 w-4 shrink-0 text-slate-400" />
                          ) : (
                            <ChevronDown className="h-4 w-4 shrink-0 text-slate-400" />
                          ))}
                      </button>

                      <div className="inline-flex shrink-0 rounded-lg border border-[#E5E7EB] bg-white p-0.5 text-[11px] dark:border-[#343840] dark:bg-[#222429]">
                        {(
                          [
                            { id: 'unassigned', label: '未分配' },
                            { id: 'low', label: '低档 · 日常' },
                            { id: 'high', label: '高档 · 导演' },
                          ] as const
                        ).map((opt) => {
                          const active = assigned === opt.id;
                          const activeClass =
                            opt.id === 'high'
                              ? 'bg-amber-500 text-white'
                              : opt.id === 'low'
                                ? 'bg-teal-600 text-white'
                                : 'bg-slate-600 text-white dark:bg-slate-500';
                          return (
                            <button
                              key={opt.id}
                              type="button"
                              onClick={() =>
                                setModelTier(provider.id, modelId, opt.id)
                              }
                              className={`rounded-md px-2 py-1 font-medium transition-colors ${
                                active
                                  ? activeClass
                                  : 'text-slate-500 hover:text-slate-800 dark:text-slate-400 dark:hover:text-slate-200'
                              }`}
                            >
                              {opt.label}
                            </button>
                          );
                        })}
                      </div>
                    </div>

                    {isExpanded && onSaveProvider && (
                      <div className="border-t border-[#E5E7EB] bg-white/80 p-3 dark:border-[#2e3239] dark:bg-[#16181d]">
                        <ModelRateLimitEditor
                          modelId={modelId}
                          effectiveLimit={limit}
                          defaultLimit={defaultLimit}
                          hasOverride={hasOverride}
                          onSave={(nextLimit) =>
                            void handleSaveModelRateLimit(
                              provider,
                              modelId,
                              nextLimit,
                            )
                          }
                          onResetToDefault={() =>
                            void handleSaveModelRateLimit(
                              provider,
                              modelId,
                              null,
                            )
                          }
                        />
                      </div>
                    )}
                  </div>
                );
              })}
            </div>
          )}
        </div>

        {/* Ordered Tier Pools */}
        <div className="grid grid-cols-1 gap-3 md:grid-cols-2">
          <TierPoolCard
            title="高档池（人设 / 微调 / 深度重生成）"
            icon={<Crown className="h-3.5 w-3.5 text-amber-500" />}
            emptyText="尚未划定高档模型。未配置时将回退到默认供应商链。"
            items={config.highTier}
            providerMap={providerMap}
            onMoveUp={(idx) => moveInPool('high', idx, -1)}
            onMoveDown={(idx) => moveInPool('high', idx, 1)}
            onRemove={(ref) => removeFromPool('high', ref)}
          />
          <TierPoolCard
            title="低档池（日常聊天 / 短期记忆提炼）"
            icon={
              <MessageCircle className="h-3.5 w-3.5 text-teal-600 dark:text-teal-400" />
            }
            emptyText="尚未划定低档模型。未配置时将回退到默认供应商链。"
            items={config.lowTier}
            providerMap={providerMap}
            onMoveUp={(idx) => moveInPool('low', idx, -1)}
            onMoveDown={(idx) => moveInPool('low', idx, 1)}
            onRemove={(ref) => removeFromPool('low', ref)}
          />
        </div>

        {/* Cross-tier Failover Options */}
        <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
          <button
            type="button"
            onClick={() =>
              void persistConfig({
                ...config,
                fallbackLowToHigh: !config.fallbackLowToHigh,
              })
            }
            className="flex items-center justify-between rounded-xl border border-[#E5E7EB] bg-[#F7F8FA]/80 px-3 py-2 text-left text-xs text-slate-700 dark:border-[#343840] dark:bg-[#1a1c21] dark:text-slate-200"
          >
            <span>低档池全部失效时自动升级高档兜底</span>
            <span
              className={`relative inline-flex h-4 w-8 shrink-0 items-center rounded-full transition-colors ${
                config.fallbackLowToHigh
                  ? 'bg-accent'
                  : 'bg-slate-300 dark:bg-[#3a3e47]'
              }`}
            >
              <span
                className={`inline-block h-3 w-3 transform rounded-full bg-white transition-transform ${
                  config.fallbackLowToHigh
                    ? 'translate-x-[18px]'
                    : 'translate-x-0.5'
                }`}
              />
            </span>
          </button>

          <button
            type="button"
            onClick={() =>
              void persistConfig({
                ...config,
                fallbackHighToLow: !config.fallbackHighToLow,
              })
            }
            className="flex items-center justify-between rounded-xl border border-[#E5E7EB] bg-[#F7F8FA]/80 px-3 py-2 text-left text-xs text-slate-700 dark:border-[#343840] dark:bg-[#1a1c21] dark:text-slate-200"
          >
            <span>高档池不可用时允许回退低档执行</span>
            <span
              className={`relative inline-flex h-4 w-8 shrink-0 items-center rounded-full transition-colors ${
                config.fallbackHighToLow
                  ? 'bg-accent'
                  : 'bg-slate-300 dark:bg-[#3a3e47]'
              }`}
            >
              <span
                className={`inline-block h-3 w-3 transform rounded-full bg-white transition-transform ${
                  config.fallbackHighToLow
                    ? 'translate-x-[18px]'
                    : 'translate-x-0.5'
                }`}
              />
            </span>
          </button>
        </div>
      </div>
    </div>
  );
}

function TierPoolCard({
  title,
  icon,
  emptyText,
  items,
  providerMap,
  onMoveUp,
  onMoveDown,
  onRemove,
}: {
  title: string;
  icon: React.ReactNode;
  emptyText: string;
  items: TierModelRef[];
  providerMap: Map<string, ProviderConfig>;
  onMoveUp: (idx: number) => void;
  onMoveDown: (idx: number) => void;
  onRemove: (ref: TierModelRef) => void;
}) {
  return (
    <div className="rounded-xl border border-[#E5E7EB] bg-[#F7F8FA]/70 p-3 dark:border-[#343840] dark:bg-[#1a1c21]">
      <div className="mb-1 flex items-center gap-1.5 text-xs font-semibold text-slate-700 dark:text-slate-200">
        {icon}
        <span>{title}</span>
      </div>
      <p className="mb-2 text-[10.5px] text-slate-400 dark:text-slate-500">
        按 #1 → #2 顺序调度，触及 RPM / TPM / RPD 上限或 429 自动分流下一节点
      </p>
      {items.length === 0 ? (
        <p className="text-[11px] leading-relaxed text-slate-400 dark:text-slate-500">
          {emptyText}
        </p>
      ) : (
        <div className="space-y-1.5">
          {items.map((item, idx) => {
            const prov = providerMap.get(item.providerId);
            const rateSummary = prov
              ? formatRateLimitSummary(
                  effectiveModelRateLimit(prov, item.modelId).limit,
                )
              : null;

            return (
              <div
                key={`${item.providerId}::${item.modelId}`}
                className="flex items-center justify-between gap-2 rounded-lg border border-[#E5E7EB] bg-white px-2.5 py-1.5 dark:border-[#2e3239] dark:bg-[#222429]"
              >
                <div className="min-w-0 flex-1">
                  <div className="flex items-center gap-1.5">
                    <span className="rounded bg-slate-100 px-1.5 py-0.5 font-mono text-[10px] font-semibold text-slate-600 dark:bg-[#2b2e34] dark:text-slate-300">
                      #{idx + 1}
                    </span>
                    <span className="truncate font-mono text-[11.5px] font-medium text-slate-800 dark:text-slate-100">
                      {item.modelId}
                    </span>
                  </div>
                  <div className="mt-0.5 flex flex-wrap items-center gap-x-2 gap-y-0.5 text-[10.5px] text-slate-400 dark:text-slate-500">
                    <span className="truncate">
                      {prov?.name ?? item.providerId}
                    </span>
                    {rateSummary && (
                      <span className="rounded bg-[#F7F8FA] px-1.5 py-0.5 text-[10px] text-slate-500 dark:bg-[#1a1c21] dark:text-slate-400">
                        {rateSummary}
                      </span>
                    )}
                  </div>
                </div>
                <div className="flex shrink-0 items-center gap-0.5">
                  <button
                    type="button"
                    disabled={idx === 0}
                    onClick={() => onMoveUp(idx)}
                    title="提高优先级"
                    className="rounded p-1 text-slate-400 hover:bg-slate-100 hover:text-slate-700 disabled:opacity-30 dark:hover:bg-white/10 dark:hover:text-slate-200"
                  >
                    <ArrowUp className="h-3 w-3" />
                  </button>
                  <button
                    type="button"
                    disabled={idx === items.length - 1}
                    onClick={() => onMoveDown(idx)}
                    title="降低优先级"
                    className="rounded p-1 text-slate-400 hover:bg-slate-100 hover:text-slate-700 disabled:opacity-30 dark:hover:bg-white/10 dark:hover:text-slate-200"
                  >
                    <ArrowDown className="h-3 w-3" />
                  </button>
                  <button
                    type="button"
                    onClick={() => onRemove(item)}
                    title="移出该档位"
                    className="rounded p-1 text-slate-400 hover:bg-rose-50 hover:text-rose-600 dark:hover:bg-rose-500/10 dark:hover:text-rose-400"
                  >
                    <Trash2 className="h-3 w-3" />
                  </button>
                </div>
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}
