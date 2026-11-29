import {
  Check,
  Download,
  KeyRound,
  Lock,
  ShieldAlert,
  ShieldCheck,
  Unlock,
  Upload,
} from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import {
  exportEncryptedVault,
  getVaultStatus,
  importEncryptedVault,
  lockVault,
  setVaultMasterPassword,
  unlockVault,
} from '../services/tauriBridge';
import type { VaultStatus } from '../types/models';

interface VaultSecurityPanelProps {
  onShowToast: (msg: string) => void;
}

export function VaultSecurityPanel({ onShowToast }: VaultSecurityPanelProps) {
  const [status, setStatus] = useState<VaultStatus | null>(null);
  const [busy, setBusy] = useState(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  // Unlock input
  const [unlockPass, setUnlockPass] = useState('');

  // Master password form
  const [passwordFormOpen, setPasswordFormOpen] = useState(false);
  const [currentPass, setCurrentPass] = useState('');
  const [newPass, setNewPass] = useState('');

  // Import .auravault modal/inline
  const [importOpen, setImportOpen] = useState(false);
  const [importJson, setImportJson] = useState('');
  const [importPass, setImportPass] = useState('');

  const fileInputRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    void getVaultStatus()
      .then(setStatus)
      .catch(() => {});
  }, []);

  const runAction = async (fn: () => Promise<VaultStatus>, successToast: string) => {
    setBusy(true);
    setErrorMsg(null);
    try {
      const next = await fn();
      setStatus(next);
      onShowToast(successToast);
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : '密钥库操作失败');
    } finally {
      setBusy(false);
    }
  };

  const handleExport = async () => {
    setBusy(true);
    setErrorMsg(null);
    try {
      const envelopeJson = await exportEncryptedVault();
      const blob = new Blob([envelopeJson], { type: 'application/json' });
      const url = URL.createObjectURL(blob);
      const a = document.createElement('a');
      a.href = url;
      a.download = `aura-secrets-${new Date().toISOString().slice(0, 10)}.auravault`;
      a.click();
      URL.revokeObjectURL(url);
      onShowToast('已导出 .auravault 加密包（可直接迁移到 Windows / Android）');
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : '导出失败');
    } finally {
      setBusy(false);
    }
  };

  const handleLoadVaultFile = async (file: File) => {
    try {
      const text = await file.text();
      setImportJson(text);
      setImportOpen(true);
    } catch {
      setErrorMsg('读取 .auravault 文件失败');
    }
  };

  const kdfLabel = status?.kdf === 'argon2id' ? 'Argon2id 主密码派生' : 'DeviceKey 自动派生';

  return (
    <div className="space-y-4">
      <div className="rounded-2xl border border-[#E5E7EB] bg-white p-4 dark:border-[#2b2e34] dark:bg-[#222429]">
        <div className="flex flex-wrap items-start justify-between gap-3">
          <div className="space-y-1">
            <div className="flex flex-wrap items-center gap-2">
              <h3 className="text-sm font-semibold text-slate-900 dark:text-slate-100">
                应用内加密密钥库（纯 Rust · 零平台依赖）
              </h3>
              <span
                className={`inline-flex items-center gap-1 rounded-full px-2.5 py-0.5 text-[11px] font-medium ${
                  status?.unlocked
                    ? 'bg-emerald-500/12 text-emerald-700 dark:text-emerald-300'
                    : 'bg-amber-500/15 text-amber-700 dark:text-amber-300'
                }`}
              >
                {status?.unlocked ? (
                  <ShieldCheck className="h-3.5 w-3.5" />
                ) : (
                  <ShieldAlert className="h-3.5 w-3.5" />
                )}
                <span>{status?.unlocked ? '已解锁' : '已锁定'}</span>
              </span>
            </div>

            <div className="flex flex-wrap items-center gap-2 text-[11.5px] text-slate-500 dark:text-slate-400">
              <span className="rounded-md bg-[#F7F8FA] px-2 py-0.5 font-mono text-[11px] text-slate-700 dark:bg-[#2b2e34] dark:text-slate-200">
                {status?.cipher ?? 'XChaCha20-Poly1305'} + {kdfLabel}
              </span>
              <span>·</span>
              <span>已加密存储 {status?.secretCount ?? 0} 枚 API 密钥</span>
            </div>

            <p className="text-[11px] text-slate-400 dark:text-slate-500">
              存储路径：{status?.vaultPath ?? 'AppLocalData/aura-rp/secrets.auravault'}（Windows 与 Android 行为完全一致）
            </p>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            {status?.unlocked ? (
              <button
                type="button"
                disabled={busy}
                onClick={() => void runAction(() => lockVault(), '密钥库已安全锁定')}
                className="inline-flex items-center gap-1.5 rounded-xl border border-[#E5E7EB] px-3 py-1.5 text-xs font-medium text-slate-700 hover:bg-[#F7F8FA] disabled:opacity-45 dark:border-[#343840] dark:text-slate-200 dark:hover:bg-white/5"
              >
                <Lock className="h-3.5 w-3.5" />
                <span>立即锁定</span>
              </button>
            ) : null}

            <button
              type="button"
              onClick={() => {
                setPasswordFormOpen((v) => !v);
                setErrorMsg(null);
              }}
              className="bg-accent inline-flex items-center gap-1.5 rounded-xl px-3 py-1.5 text-xs font-medium text-white"
            >
              <KeyRound className="h-3.5 w-3.5" />
              <span>{status?.hasMasterPassword ? '修改 / 清除主密码' : '设置主密码保护'}</span>
            </button>
          </div>
        </div>

        {errorMsg && (
          <div className="mt-3 rounded-xl bg-rose-500/10 px-3 py-2 text-xs text-rose-700 dark:text-rose-300">
            {errorMsg}
          </div>
        )}

        {/* Unlock bar when locked */}
        {status && !status.unlocked && (
          <div className="mt-3 flex flex-wrap items-center gap-2 border-t border-[#E5E7EB] pt-3 dark:border-[#2e3239]">
            <input
              type="password"
              value={unlockPass}
              onChange={(e) => setUnlockPass(e.target.value)}
              placeholder={
                status.hasMasterPassword
                  ? '输入 Argon2id 主密码解锁密钥库'
                  : '点击右侧按钮使用设备密钥解锁'
              }
              className="flex-1 rounded-xl border border-[#E5E7EB] bg-[#F7F8FA] px-3 py-1.5 text-xs text-slate-900 outline-none dark:border-[#343840] dark:bg-[#2b2e34] dark:text-slate-100"
            />
            <button
              type="button"
              disabled={busy}
              onClick={() =>
                void runAction(async () => {
                  const res = await unlockVault(unlockPass);
                  setUnlockPass('');
                  return res;
                }, '密钥库已解锁')
              }
              className="bg-accent inline-flex items-center gap-1.5 rounded-xl px-3.5 py-1.5 text-xs font-medium text-white"
            >
              <Unlock className="h-3.5 w-3.5" />
              <span>解锁</span>
            </button>
          </div>
        )}

        {/* Inline Master Password panel */}
        {passwordFormOpen && (
          <div className="mt-3 space-y-2.5 border-t border-[#E5E7EB] pt-3 dark:border-[#2e3239]">
            <div className="text-xs font-medium text-slate-700 dark:text-slate-200">
              {status?.hasMasterPassword
                ? '更新主密码（留空新密码并点击保存即可切回免密 DeviceKey 模式）'
                : '设置 Argon2id 主密码（设置后将移除本地 .vault.key，每次启动需输入密码解锁）'}
            </div>
            <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
              {status?.hasMasterPassword && (
                <input
                  type="password"
                  value={currentPass}
                  onChange={(e) => setCurrentPass(e.target.value)}
                  placeholder="当前主密码"
                  className="rounded-xl border border-[#E5E7EB] bg-[#F7F8FA] px-3 py-1.5 text-xs text-slate-900 outline-none dark:border-[#343840] dark:bg-[#2b2e34] dark:text-slate-100"
                />
              )}
              <input
                type="password"
                value={newPass}
                onChange={(e) => setNewPass(e.target.value)}
                placeholder="新主密码（留空表示清除主密码）"
                className="rounded-xl border border-[#E5E7EB] bg-[#F7F8FA] px-3 py-1.5 text-xs text-slate-900 outline-none dark:border-[#343840] dark:bg-[#2b2e34] dark:text-slate-100"
              />
            </div>
            <div className="flex justify-end gap-2">
              <button
                type="button"
                onClick={() => setPasswordFormOpen(false)}
                className="rounded-lg px-3 py-1.5 text-xs text-slate-500 hover:bg-slate-100 dark:text-slate-300 dark:hover:bg-white/10"
              >
                取消
              </button>
              <button
                type="button"
                disabled={busy}
                onClick={() =>
                  void runAction(async () => {
                    const res = await setVaultMasterPassword(
                      status?.hasMasterPassword ? currentPass : null,
                      newPass.trim() ? newPass.trim() : null,
                    );
                    setCurrentPass('');
                    setNewPass('');
                    setPasswordFormOpen(false);
                    return res;
                  }, newPass.trim() ? '已启用 Argon2id 主密码保护' : '已切回 DeviceKey 自动加密模式')
                }
                className="bg-accent inline-flex items-center gap-1 rounded-lg px-3.5 py-1.5 text-xs font-medium text-white"
              >
                <Check className="h-3.5 w-3.5" />
                <span>保存加密策略</span>
              </button>
            </div>
          </div>
        )}

        {/* .auravault Export / Import migration */}
        <div className="mt-3 flex flex-wrap items-center justify-between gap-2 border-t border-[#E5E7EB] pt-3 dark:border-[#2e3239]">
          <span className="text-xs text-slate-600 dark:text-slate-300">
            跨设备加密迁移（Windows ↔ Android 密钥同步）
          </span>
          <div className="flex items-center gap-2">
            <input
              ref={fileInputRef}
              type="file"
              accept=".auravault,.json"
              className="hidden"
              onChange={(e) => {
                const f = e.target.files?.[0];
                if (f) void handleLoadVaultFile(f);
                e.target.value = '';
              }}
            />
            <button
              type="button"
              disabled={busy}
              onClick={() => void handleExport()}
              className="inline-flex items-center gap-1 rounded-lg border border-[#E5E7EB] px-2.5 py-1.5 text-xs font-medium text-slate-700 hover:bg-[#F7F8FA] disabled:opacity-45 dark:border-[#343840] dark:text-slate-200 dark:hover:bg-white/5"
            >
              <Download className="h-3.5 w-3.5" />
              <span>导出 .auravault 加密包</span>
            </button>
            <button
              type="button"
              onClick={() => fileInputRef.current?.click()}
              className="inline-flex items-center gap-1 rounded-lg border border-[#E5E7EB] px-2.5 py-1.5 text-xs font-medium text-slate-700 hover:bg-[#F7F8FA] dark:border-[#343840] dark:text-slate-200 dark:hover:bg-white/5"
            >
              <Upload className="h-3.5 w-3.5" />
              <span>导入 .auravault 加密包</span>
            </button>
          </div>
        </div>

        {importOpen && (
          <div className="mt-3 space-y-2 border-t border-[#E5E7EB] pt-3 dark:border-[#2e3239]">
            <textarea
              rows={3}
              value={importJson}
              onChange={(e) => setImportJson(e.target.value)}
              placeholder="粘贴 .auravault 加密包 JSON 内容…"
              className="w-full rounded-xl border border-[#E5E7EB] bg-[#F7F8FA] p-2.5 font-mono text-[11px] text-slate-800 outline-none dark:border-[#343840] dark:bg-[#2b2e34] dark:text-slate-100"
            />
            <div className="flex flex-wrap items-center gap-2">
              <input
                type="password"
                value={importPass}
                onChange={(e) => setImportPass(e.target.value)}
                placeholder="若导出时设置了 Argon2id 主密码，请在此输入"
                className="flex-1 rounded-xl border border-[#E5E7EB] bg-[#F7F8FA] px-3 py-1.5 text-xs text-slate-900 outline-none dark:border-[#343840] dark:bg-[#2b2e34] dark:text-slate-100"
              />
              <button
                type="button"
                onClick={() => setImportOpen(false)}
                className="rounded-lg px-2.5 py-1.5 text-xs text-slate-500"
              >
                取消
              </button>
              <button
                type="button"
                disabled={busy || !importJson.trim()}
                onClick={() =>
                  void runAction(async () => {
                    const res = await importEncryptedVault(
                      importJson,
                      importPass.trim() ? importPass.trim() : null,
                    );
                    setImportOpen(false);
                    setImportJson('');
                    setImportPass('');
                    return res;
                  }, '已导入并合并 .auravault 加密包')
                }
                className="bg-accent rounded-lg px-3.5 py-1.5 text-xs font-medium text-white disabled:opacity-45"
              >
                确认导入恢复
              </button>
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
