import {
  Check,
  CheckCircle2,
  Laptop,
  Link2,
  Link2Off,
  Loader2,
  Pencil,
  Plus,
  Radar,
  RefreshCw,
  ShieldCheck,
  Smartphone,
  Unlink,
  Wifi,
  X,
} from 'lucide-react';
import { useCallback, useEffect, useState } from 'react';
import {
  addManualLanPeer,
  getLanSyncState,
  requestLanPair,
  respondLanPair,
  scanLanDevices,
  setLanSyncConfig,
  syncWithLanPeer,
  unpairLanDevice,
} from '../services/tauriBridge';
import type { AppSettings, LanPeerInfo, LanSyncSnapshot } from '../types/models';

interface LanSyncPanelProps {
  settings: AppSettings;
  onUpdateSettings: (patch: Partial<AppSettings>) => void;
  onDataSynced?: () => Promise<void>;
  onShowToast: (msg: string) => void;
}

function formatTime(ts?: number | null): string {
  if (!ts) return '尚未同步';
  return new Date(ts).toLocaleString('zh-CN', {
    month: 'numeric',
    day: 'numeric',
    hour: '2-digit',
    minute: '2-digit',
  });
}

function platformIcon(platform: string) {
  if (platform === 'android' || platform === 'ios') {
    return Smartphone;
  }
  return Laptop;
}

function platformLabel(platform: string): string {
  switch (platform) {
    case 'windows':
      return 'Windows';
    case 'android':
      return 'Android';
    case 'macos':
      return 'macOS';
    case 'ios':
      return 'iOS';
    default:
      return platform || '设备';
  }
}

export function LanSyncPanel({
  settings,
  onUpdateSettings,
  onDataSynced,
  onShowToast,
}: LanSyncPanelProps) {
  const [snapshot, setSnapshot] = useState<LanSyncSnapshot | null>(null);
  const [scanning, setScanning] = useState(false);
  const [editingName, setEditingName] = useState(false);
  const [nameDraft, setNameDraft] = useState('');
  const [manualOpen, setManualOpen] = useState(false);
  const [manualAddress, setManualAddress] = useState('');
  const [addingManual, setAddingManual] = useState(false);
  const [busyPeerId, setBusyPeerId] = useState<string | null>(null);
  const [syncingPeerId, setSyncingPeerId] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    try {
      const next = await getLanSyncState();
      setSnapshot(next);
    } catch {
      // ignore background poll errors
    }
  }, []);

  useEffect(() => {
    void refresh();
    const timer = setInterval(() => {
      void refresh();
    }, 3000);
    return () => clearInterval(timer);
  }, [refresh]);

  const handleToggleDiscovery = async (enabled: boolean) => {
    onUpdateSettings({
      sync: { ...settings.sync, lanMdns: enabled },
    });
    try {
      const next = await setLanSyncConfig(
        enabled,
        settings.sync.autoSyncPaired,
      );
      setSnapshot(next);
      onShowToast(
        enabled
          ? '已开启局域网设备搜寻（发现后需手动配对连接）'
          : '已关闭局域网设备搜寻',
      );
    } catch (err) {
      onShowToast(err instanceof Error ? err.message : '更新发现设置失败');
    }
  };

  const handleToggleAutoSyncPaired = async (enabled: boolean) => {
    onUpdateSettings({
      sync: { ...settings.sync, autoSyncPaired: enabled },
    });
    try {
      const next = await setLanSyncConfig(settings.sync.lanMdns, enabled);
      setSnapshot(next);
      onShowToast(
        enabled
          ? '已开启：仅对已配对且在线的设备自动增量同步'
          : '已关闭自动同步，改为手动点击同步',
      );
    } catch (err) {
      onShowToast(err instanceof Error ? err.message : '更新自动同步设置失败');
    }
  };

  const handleSaveDeviceName = async () => {
    const trimmed = nameDraft.trim();
    if (!trimmed) return;
    try {
      const next = await setLanSyncConfig(
        settings.sync.lanMdns,
        settings.sync.autoSyncPaired,
        trimmed,
      );
      setSnapshot(next);
      setEditingName(false);
      onShowToast(`本机设备名称已更新为「${trimmed}」`);
    } catch (err) {
      onShowToast(err instanceof Error ? err.message : '保存设备名称失败');
    }
  };

  const handleScan = async () => {
    setScanning(true);
    try {
      const next = await scanLanDevices();
      setSnapshot(next);
      onShowToast('已发送局域网设备搜寻广播');
    } catch (err) {
      onShowToast(err instanceof Error ? err.message : '搜寻局域网设备失败');
    } finally {
      setScanning(false);
    }
  };

  const handleAddManual = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!manualAddress.trim()) return;
    setAddingManual(true);
    try {
      const next = await addManualLanPeer(manualAddress.trim());
      setSnapshot(next);
      setManualAddress('');
      setManualOpen(false);
      onShowToast('已添加到附近设备列表，请点击「配对连接」完成验证');
    } catch (err) {
      onShowToast(err instanceof Error ? err.message : '连接该 IP 失败');
    } finally {
      setAddingManual(false);
    }
  };

  const handleRequestPair = async (peer: LanPeerInfo) => {
    setBusyPeerId(peer.deviceId);
    try {
      const next = await requestLanPair(peer.deviceId);
      setSnapshot(next);
      const updated = next.peers.find((p) => p.deviceId === peer.deviceId);
      onShowToast(
        updated?.pairingCode
          ? `已向「${peer.deviceName}」发起配对，核对码 ${updated.pairingCode}，请在对方设备确认`
          : `已向「${peer.deviceName}」发起配对请求`,
      );
    } catch (err) {
      onShowToast(err instanceof Error ? err.message : '发起配对失败');
    } finally {
      setBusyPeerId(null);
    }
  };

  const handleRespondPair = async (peer: LanPeerInfo, accept: boolean) => {
    setBusyPeerId(peer.deviceId);
    try {
      const next = await respondLanPair(peer.deviceId, accept);
      setSnapshot(next);
      onShowToast(
        accept
          ? `已与「${peer.deviceName}」完成配对连接，现在可以同步数据`
          : `已拒绝来自「${peer.deviceName}」的配对请求`,
      );
    } catch (err) {
      onShowToast(err instanceof Error ? err.message : '处理配对请求失败');
    } finally {
      setBusyPeerId(null);
    }
  };

  const handleUnpair = async (peer: LanPeerInfo) => {
    setBusyPeerId(peer.deviceId);
    try {
      const next = await unpairLanDevice(peer.deviceId);
      setSnapshot(next);
      onShowToast(`已解除与「${peer.deviceName}」的配对`);
    } catch (err) {
      onShowToast(err instanceof Error ? err.message : '解除配对失败');
    } finally {
      setBusyPeerId(null);
    }
  };

  const handleSyncPeer = async (peer: LanPeerInfo) => {
    setSyncingPeerId(peer.deviceId);
    try {
      const result = await syncWithLanPeer(peer.deviceId);
      await onDataSynced?.();
      await refresh();
      onShowToast(`${peer.deviceName}：${result.summary}`);
    } catch (err) {
      onShowToast(err instanceof Error ? err.message : '同步失败');
    } finally {
      setSyncingPeerId(null);
    }
  };

  const peers = snapshot?.peers ?? [];
  const incomingPeers = peers.filter((p) => p.status === 'pairingIncoming');
  const pairedPeers = peers.filter((p) => p.status === 'paired');
  const unpairedPeers = peers.filter(
    (p) => p.status === 'discovered' || p.status === 'pairingOutgoing',
  );

  return (
    <div className="space-y-4">
      {/* Sync Policy Toggles */}
      <div className="rounded-2xl border border-[#E5E7EB] bg-white dark:border-[#2b2e34] dark:bg-[#222429]">
        <SyncToggleRow
          label="Loro CRDT 无冲突状态同步"
          subtitle="SHA-256 内容寻址，支持多分支并行合并"
          checked={settings.sync.crdtEnabled}
          onChange={(v) =>
            onUpdateSettings({
              sync: { ...settings.sync, crdtEnabled: v },
            })
          }
        />
        <SyncToggleRow
          label="局域网设备搜寻 (Windows ↔ Android)"
          subtitle="仅搜寻同一 Wi-Fi 下的设备，需点击「配对连接」确认后才会同步"
          checked={settings.sync.lanMdns}
          onChange={(v) => void handleToggleDiscovery(v)}
        />
        <SyncToggleRow
          label="已配对设备自动增量同步"
          subtitle="默认关闭；开启后也仅同步已确认配对且在线的设备，未配对设备绝不同步"
          checked={settings.sync.autoSyncPaired}
          onChange={(v) => void handleToggleAutoSyncPaired(v)}
        />
        <SyncToggleRow
          label="端到端加密 (E2EE)"
          checked={settings.sync.e2eeEnabled}
          onChange={(v) =>
            onUpdateSettings({
              sync: { ...settings.sync, e2eeEnabled: v },
            })
          }
          last
        />
      </div>

      {/* Local Device Identity & Scan Controls */}
      <div className="rounded-2xl border border-[#E5E7EB] bg-white p-4 dark:border-[#2b2e34] dark:bg-[#222429]">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div className="min-w-0">
            <div className="flex flex-wrap items-center gap-2">
              <Wifi className="text-accent h-4 w-4 shrink-0" />
              {editingName ? (
                <div className="flex items-center gap-1.5">
                  <input
                    value={nameDraft}
                    onChange={(e) => setNameDraft(e.target.value)}
                    placeholder="输入本机名称"
                    className="rounded-lg border border-[#E5E7EB] bg-[#F7F8FA] px-2.5 py-1 text-xs text-slate-900 outline-none focus:border-teal-500 dark:border-[#343840] dark:bg-[#2b2e34] dark:text-slate-100"
                  />
                  <button
                    type="button"
                    onClick={() => void handleSaveDeviceName()}
                    className="bg-accent rounded-lg px-2 py-1 text-[11px] font-medium text-white"
                  >
                    保存
                  </button>
                  <button
                    type="button"
                    onClick={() => setEditingName(false)}
                    className="rounded-lg px-2 py-1 text-[11px] text-slate-500 hover:bg-slate-100 dark:text-slate-300 dark:hover:bg-white/10"
                  >
                    取消
                  </button>
                </div>
              ) : (
                <>
                  <span className="text-xs font-semibold text-slate-900 dark:text-slate-100">
                    本机：{snapshot?.localDevice.deviceName ?? '正在获取…'}
                  </span>
                  <button
                    type="button"
                    onClick={() => {
                      setNameDraft(snapshot?.localDevice.deviceName ?? '');
                      setEditingName(true);
                    }}
                    title="修改本机设备名"
                    className="rounded-md p-1 text-slate-400 hover:bg-slate-100 hover:text-slate-700 dark:hover:bg-white/10 dark:hover:text-slate-200"
                  >
                    <Pencil className="h-3 w-3" />
                  </button>
                </>
              )}
            </div>
            <p className="mt-1 font-mono text-[11px] text-slate-500 dark:text-slate-400">
              {snapshot
                ? `${platformLabel(snapshot.localDevice.platform)} · ${snapshot.localDevice.localIp}:${snapshot.localDevice.syncPort}`
                : '检测局域网端口中…'}
            </p>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            <button
              type="button"
              onClick={() => setManualOpen((v) => !v)}
              className="inline-flex items-center gap-1 rounded-xl border border-[#E5E7EB] px-3 py-1.5 text-xs font-medium text-slate-700 hover:bg-[#F7F8FA] dark:border-[#343840] dark:text-slate-200 dark:hover:bg-white/5"
            >
              <Plus className="h-3.5 w-3.5" />
              <span>手动添加 IP</span>
            </button>
            <button
              type="button"
              disabled={scanning || !settings.sync.lanMdns}
              onClick={() => void handleScan()}
              className="bg-accent inline-flex items-center gap-1.5 rounded-xl px-3 py-1.5 text-xs font-medium text-white disabled:opacity-45"
            >
              {scanning ? (
                <Loader2 className="h-3.5 w-3.5 animate-spin" />
              ) : (
                <Radar className="h-3.5 w-3.5" />
              )}
              <span>搜寻附近设备</span>
            </button>
          </div>
        </div>

        {manualOpen && (
          <form
            onSubmit={(e) => void handleAddManual(e)}
            className="mt-3 flex flex-wrap items-center gap-2 border-t border-[#E5E7EB] pt-3 dark:border-[#2e3239]"
          >
            <input
              required
              value={manualAddress}
              onChange={(e) => setManualAddress(e.target.value)}
              placeholder="输入对端局域网 IP 或 IP:端口，如 192.168.1.25:47921"
              className="min-w-[220px] flex-1 rounded-xl border border-[#E5E7EB] bg-[#F7F8FA] px-3 py-1.5 text-xs text-slate-900 outline-none focus:border-teal-500 dark:border-[#343840] dark:bg-[#2b2e34] dark:text-slate-100"
            />
            <button
              type="submit"
              disabled={addingManual}
              className="bg-accent inline-flex items-center gap-1 rounded-xl px-3 py-1.5 text-xs font-medium text-white disabled:opacity-50"
            >
              {addingManual && <Loader2 className="h-3 w-3 animate-spin" />}
              <span>探测并加入列表</span>
            </button>
          </form>
        )}
      </div>

      {/* Incoming Pairing Requests */}
      {incomingPeers.length > 0 && (
        <div className="space-y-2">
          <div className="text-xs font-semibold text-amber-700 dark:text-amber-300">
            待确认的配对请求（{incomingPeers.length}）
          </div>
          {incomingPeers.map((peer) => {
            const Icon = platformIcon(peer.platform);
            const busy = busyPeerId === peer.deviceId;
            return (
              <div
                key={peer.deviceId}
                className="flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-amber-500/40 bg-amber-500/8 p-4"
              >
                <div className="flex items-center gap-3">
                  <div className="flex h-9 w-9 items-center justify-center rounded-xl bg-amber-500/15 text-amber-700 dark:text-amber-300">
                    <Icon className="h-4 w-4" />
                  </div>
                  <div>
                    <div className="flex items-center gap-2">
                      <span className="text-xs font-semibold text-slate-900 dark:text-slate-100">
                        {peer.deviceName}
                      </span>
                      {peer.pairingCode && (
                        <span className="rounded-md bg-amber-500/20 px-2 py-0.5 font-mono text-[11px] font-bold text-amber-800 dark:text-amber-200">
                          核对码 {peer.pairingCode}
                        </span>
                      )}
                    </div>
                    <p className="mt-0.5 font-mono text-[11px] text-slate-500 dark:text-slate-400">
                      {platformLabel(peer.platform)} · {peer.address} · 请求与本机配对同步
                    </p>
                  </div>
                </div>

                <div className="flex items-center gap-2">
                  <button
                    type="button"
                    disabled={busy}
                    onClick={() => void handleRespondPair(peer, false)}
                    className="inline-flex items-center gap-1 rounded-xl border border-[#E5E7EB] bg-white px-3 py-1.5 text-xs font-medium text-slate-600 hover:bg-slate-50 disabled:opacity-50 dark:border-[#343840] dark:bg-[#222429] dark:text-slate-300"
                  >
                    <X className="h-3.5 w-3.5" />
                    <span>拒绝</span>
                  </button>
                  <button
                    type="button"
                    disabled={busy}
                    onClick={() => void handleRespondPair(peer, true)}
                    className="bg-accent inline-flex items-center gap-1 rounded-xl px-3.5 py-1.5 text-xs font-medium text-white disabled:opacity-50"
                  >
                    {busy ? (
                      <Loader2 className="h-3.5 w-3.5 animate-spin" />
                    ) : (
                      <Check className="h-3.5 w-3.5" />
                    )}
                    <span>同意配对</span>
                  </button>
                </div>
              </div>
            );
          })}
        </div>
      )}

      {/* Paired Devices */}
      <div className="rounded-2xl border border-[#E5E7EB] bg-white p-4 dark:border-[#2b2e34] dark:bg-[#222429]">
        <div className="mb-3 flex items-center justify-between">
          <div className="flex items-center gap-1.5 text-xs font-semibold text-slate-800 dark:text-slate-100">
            <ShieldCheck className="h-4 w-4 text-emerald-600 dark:text-emerald-400" />
            <span>已配对设备（{pairedPeers.length}）</span>
          </div>
          <span className="text-[11px] text-slate-400 dark:text-slate-500">
            仅已配对设备可执行同步
          </span>
        </div>

        {pairedPeers.length === 0 ? (
          <div className="rounded-xl border border-dashed border-[#E5E7EB] px-4 py-5 text-center text-xs text-slate-400 dark:border-[#343840] dark:text-slate-500">
            暂无已配对设备。在下方「附近发现的设备」中点击「配对连接」即可建立信任通道。
          </div>
        ) : (
          <div className="space-y-2.5">
            {pairedPeers.map((peer) => {
              const Icon = platformIcon(peer.platform);
              const isBusy = busyPeerId === peer.deviceId;
              const isSyncing = syncingPeerId === peer.deviceId;
              return (
                <div
                  key={peer.deviceId}
                  className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-[#E5E7EB] bg-[#F7F8FA] p-3 dark:border-[#343840] dark:bg-[#1a1c21]"
                >
                  <div className="flex items-center gap-3">
                    <div className="bg-accent-soft text-accent flex h-9 w-9 items-center justify-center rounded-xl">
                      <Icon className="h-4 w-4" />
                    </div>
                    <div>
                      <div className="flex items-center gap-2">
                        <span
                          className={`h-2 w-2 rounded-full ${
                            peer.online ? 'bg-emerald-500' : 'bg-slate-400'
                          }`}
                        />
                        <span className="text-xs font-semibold text-slate-900 dark:text-slate-100">
                          {peer.deviceName}
                        </span>
                        <span className="inline-flex items-center gap-1 rounded-full bg-emerald-500/12 px-2 py-0.5 text-[10px] font-medium text-emerald-700 dark:text-emerald-300">
                          <CheckCircle2 className="h-2.5 w-2.5" />
                          <span>{peer.online ? '已配对 · 在线' : '已配对 · 离线'}</span>
                        </span>
                      </div>
                      <p className="mt-0.5 text-[11px] text-slate-500 dark:text-slate-400">
                        <span className="font-mono">{peer.address}</span> · 最近同步：
                        {formatTime(peer.lastSyncedAt)}
                        {peer.lastSyncSummary ? `（${peer.lastSyncSummary}）` : ''}
                      </p>
                    </div>
                  </div>

                  <div className="flex items-center gap-2">
                    <button
                      type="button"
                      disabled={isSyncing || isBusy}
                      onClick={() => void handleSyncPeer(peer)}
                      className="bg-accent inline-flex items-center gap-1.5 rounded-xl px-3 py-1.5 text-xs font-medium text-white disabled:opacity-50"
                    >
                      {isSyncing ? (
                        <Loader2 className="h-3.5 w-3.5 animate-spin" />
                      ) : (
                        <RefreshCw className="h-3.5 w-3.5" />
                      )}
                      <span>立即同步</span>
                    </button>
                    <button
                      type="button"
                      disabled={isBusy || isSyncing}
                      onClick={() => void handleUnpair(peer)}
                      title="解除配对"
                      className="inline-flex items-center gap-1 rounded-xl border border-[#E5E7EB] px-2.5 py-1.5 text-xs text-slate-600 hover:border-rose-300 hover:bg-rose-50 hover:text-rose-600 disabled:opacity-50 dark:border-[#343840] dark:text-slate-300 dark:hover:bg-rose-500/15 dark:hover:text-rose-400"
                    >
                      <Unlink className="h-3.5 w-3.5" />
                      <span>解除</span>
                    </button>
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </div>

      {/* Discovered Unpaired Devices */}
      <div className="rounded-2xl border border-[#E5E7EB] bg-white p-4 dark:border-[#2b2e34] dark:bg-[#222429]">
        <div className="mb-3 flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-1.5 text-xs font-semibold text-slate-800 dark:text-slate-100">
            <Link2Off className="h-4 w-4 text-slate-400" />
            <span>附近发现的设备 · 未配对（{unpairedPeers.length}）</span>
          </div>
          <span className="text-[11px] text-slate-400 dark:text-slate-500">
            发现后不会自动同步，需点击配对连接
          </span>
        </div>

        {!settings.sync.lanMdns ? (
          <div className="rounded-xl border border-dashed border-[#E5E7EB] px-4 py-5 text-center text-xs text-slate-400 dark:border-[#343840] dark:text-slate-500">
            局域网设备搜寻已关闭，开启上方开关即可在同一 Wi-Fi 下发现其他设备。
          </div>
        ) : unpairedPeers.length === 0 ? (
          <div className="rounded-xl border border-dashed border-[#E5E7EB] px-4 py-5 text-center text-xs text-slate-400 dark:border-[#343840] dark:text-slate-500">
            暂未搜寻到其他未配对设备。请确保手机与电脑处于同一局域网并打开柔光，或点击「手动添加 IP」。
          </div>
        ) : (
          <div className="space-y-2.5">
            {unpairedPeers.map((peer) => {
              const Icon = platformIcon(peer.platform);
              const isBusy = busyPeerId === peer.deviceId;
              const isOutgoing = peer.status === 'pairingOutgoing';
              return (
                <div
                  key={peer.deviceId}
                  className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-[#E5E7EB] bg-[#F7F8FA] p-3 dark:border-[#343840] dark:bg-[#1a1c21]"
                >
                  <div className="flex items-center gap-3">
                    <div className="flex h-9 w-9 items-center justify-center rounded-xl bg-slate-200/80 text-slate-600 dark:bg-[#2b2e34] dark:text-slate-300">
                      <Icon className="h-4 w-4" />
                    </div>
                    <div>
                      <div className="flex items-center gap-2">
                        <span className="text-xs font-semibold text-slate-900 dark:text-slate-100">
                          {peer.deviceName}
                        </span>
                        <span className="rounded-full bg-slate-200/80 px-2 py-0.5 text-[10px] font-medium text-slate-600 dark:bg-[#2b2e34] dark:text-slate-300">
                          {isOutgoing ? '等待对方确认' : '未配对'}
                        </span>
                      </div>
                      <p className="mt-0.5 font-mono text-[11px] text-slate-500 dark:text-slate-400">
                        {platformLabel(peer.platform)} · {peer.address}
                        {isOutgoing && peer.pairingCode
                          ? ` · 核对码 ${peer.pairingCode}`
                          : ''}
                      </p>
                    </div>
                  </div>

                  {isOutgoing ? (
                    <button
                      type="button"
                      disabled={isBusy}
                      onClick={() => void handleRespondPair(peer, false)}
                      className="rounded-xl border border-[#E5E7EB] px-3 py-1.5 text-xs font-medium text-slate-600 hover:bg-slate-100 disabled:opacity-50 dark:border-[#343840] dark:text-slate-300 dark:hover:bg-white/10"
                    >
                      取消配对
                    </button>
                  ) : (
                    <button
                      type="button"
                      disabled={isBusy}
                      onClick={() => void handleRequestPair(peer)}
                      className="bg-accent inline-flex items-center gap-1.5 rounded-xl px-3.5 py-1.5 text-xs font-medium text-white disabled:opacity-50"
                    >
                      {isBusy ? (
                        <Loader2 className="h-3.5 w-3.5 animate-spin" />
                      ) : (
                        <Link2 className="h-3.5 w-3.5" />
                      )}
                      <span>配对连接</span>
                    </button>
                  )}
                </div>
              );
            })}
          </div>
        )}
      </div>

      {/* Cloud WebDAV / S3 Backup Endpoints */}
      <div className="space-y-3 rounded-2xl border border-[#E5E7EB] bg-white p-4 dark:border-[#2b2e34] dark:bg-[#222429]">
        <div className="text-xs font-semibold text-slate-800 dark:text-slate-100">
          云端 WebDAV / S3 备份端点
        </div>
        <input
          value={settings.sync.webdavUrl}
          onChange={(e) =>
            onUpdateSettings({
              sync: { ...settings.sync, webdavUrl: e.target.value },
            })
          }
          placeholder="WebDAV 地址，例如 https://dav.example.com/mellowlight/"
          className="w-full rounded-xl border border-[#E5E7EB] bg-[#F7F8FA] px-3 py-2 text-xs text-slate-800 outline-none dark:border-[#343840] dark:bg-[#2b2e34] dark:text-slate-100"
        />
        <input
          value={settings.sync.s3Endpoint}
          onChange={(e) =>
            onUpdateSettings({
              sync: { ...settings.sync, s3Endpoint: e.target.value },
            })
          }
          placeholder="S3 / Cloudflare R2 Endpoint（可选）"
          className="w-full rounded-xl border border-[#E5E7EB] bg-[#F7F8FA] px-3 py-2 text-xs text-slate-800 outline-none dark:border-[#343840] dark:bg-[#2b2e34] dark:text-slate-100"
        />
      </div>
    </div>
  );
}

function SyncToggleRow({
  label,
  subtitle,
  checked,
  onChange,
  last = false,
}: {
  label: string;
  subtitle?: string;
  checked: boolean;
  onChange: (next: boolean) => void;
  last?: boolean;
}) {
  return (
    <div
      className={`flex items-center justify-between gap-4 px-4 py-3 ${
        last ? '' : 'border-b border-[#E5E7EB] dark:border-[#2b2e34]'
      }`}
    >
      <div className="min-w-0">
        <div className="text-[13px] text-slate-800 dark:text-slate-100">{label}</div>
        {subtitle && (
          <div className="mt-0.5 text-[11.5px] text-slate-400 dark:text-slate-500">
            {subtitle}
          </div>
        )}
      </div>
      <button
        type="button"
        role="switch"
        aria-checked={checked}
        onClick={() => onChange(!checked)}
        className={`relative inline-flex h-5 w-10 shrink-0 items-center rounded-full transition-colors ${
          checked ? 'bg-accent' : 'bg-slate-300 dark:bg-[#3a3e47]'
        }`}
      >
        <span
          className={`inline-block h-3.5 w-3.5 transform rounded-full bg-white transition-transform ${
            checked ? 'translate-x-[22px]' : 'translate-x-1'
          }`}
        />
      </button>
    </div>
  );
}
