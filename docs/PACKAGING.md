# Mellowlight 跨平台打包与签名指南

Mellowlight 基于 Tauri v2 构建，所有业务核心（AI 网关、SQLite、纯 Rust XChaCha20-Poly1305 加密密钥库、跨模型一致性工作流）均编译为跨平台原生 Rust 代码，无需系统密钥库或外部运行库即可在多端运行。

打包输出统一归档至 `dist-packages/<platform>/`，并自动生成 `SHA256SUMS.txt` 校验文件。

---

## 1. Windows 打包 (Portable / NSIS / MSI)

### 快速生成便携版（无需安装向导）
```powershell
pnpm package:win:portable
# 或直接运行：
powershell -ExecutionPolicy Bypass -File scripts/build-windows.ps1 -Bundle portable
```
产物位于：
- `dist-packages/windows/portable/mellowlight.exe`（可直接双击运行）
- `dist-packages/windows/Aura-RP-windows-x64-portable.zip`
- `dist-packages/windows/SHA256SUMS.txt`

### 生成全量安装包（便携版 + NSIS `.exe` + `.msi`）
```powershell
pnpm package:win
# 可选跳过测试：
powershell -ExecutionPolicy Bypass -File scripts/build-windows.ps1 -Bundle all -SkipTests
```

---

## 2. Android 打包 (APK / AAB)

### 环境检查（Windows 主机）
```powershell
powershell -ExecutionPolicy Bypass -File scripts/build-android.ps1 -CheckOnly
```
脚本会自动探测 `JAVA_HOME`（Zulu JDK 21）、`ANDROID_HOME`（`%LOCALAPPDATA%\Android\Sdk`）、最新 `NDK_HOME` 及 Rust Android 目标（`aarch64-linux-android`、`armv7-linux-androideabi`、`i686-linux-android`、`x86_64-linux-android`）。

### 构建 Release APK / AAB
```powershell
# 自动安装缺失的 Rust 目标并打包 APK
powershell -ExecutionPolicy Bypass -File scripts/build-android.ps1 -Format apk -AutoInstallTargets

# 同时输出 APK 与 Google Play AAB
powershell -ExecutionPolicy Bypass -File scripts/build-android.ps1 -Format both
```
macOS / Linux 主机请使用 `bash scripts/build-android.sh --format apk`。

### 可选：Android Release 签名环境变量
```powershell
$env:ANDROID_KEYSTORE_PATH     = "C:\path\to\mellowlight-release.jks"
$env:ANDROID_KEYSTORE_PASSWORD = "your-store-password"
$env:ANDROID_KEY_ALIAS         = "mellowlight-key"
$env:ANDROID_KEY_PASSWORD      = "your-key-password"
```
Windows 构建脚本会据此生成 `src-tauri/gen/android/keystore.properties`（已在 `.gitignore` 中排除），Release APK 将输出为 `app-universal-release.apk`。
产物归档于 `dist-packages/android/`。

---

## 3. macOS 打包 (.app / .dmg)

需在 macOS 主机运行：
```bash
bash scripts/build-macos.sh --arch universal
# 支持 --arch aarch64 | x86_64 | universal
```
可选公证环境变量：`APPLE_SIGNING_IDENTITY`、`APPLE_ID`、`APPLE_PASSWORD`、`APPLE_TEAM_ID`。产物归档于 `dist-packages/macos/`。

---

## 4. Linux 打包 (.deb / .rpm / .AppImage)

需在 Linux 主机安装 `libwebkit2gtk-4.1-dev`、`libayatana-appindicator3-dev`、`librsvg2-dev` 等依赖后运行：
```bash
bash scripts/build-linux.sh
```
产物归档于 `dist-packages/linux/`。

---

## 5. iOS 打包 (.ipa)

需在 macOS + Xcode 环境运行：
```bash
bash scripts/build-ios.sh
```
产物归档于 `dist-packages/ios/`。

---

## 6. 密钥迁移说明

由于 Mellowlight 使用纯 Rust `XChaCha20-Poly1305 + Argon2id` 应用内加密密钥库（`secrets.mlvault`），Windows 与 Android 之间可通过 **设置 → 权限与安全 → 导出 / 导入 `.mlvault` 加密包** 无缝迁移 API 密钥，无需依赖各平台系统密钥链。
