# Mellowlight Android 原生构建指南 (Windows 主机)

本文档说明如何在 Windows 环境下初始化并构建 **Mellowlight** 的 Android 原生应用（基于 Tauri v2 Mobile）。

## 1. 已验证的本地环境路径

| 组件 | 路径 / 版本 |
| :--- | :--- |
| JDK (`JAVA_HOME`) | `C:\Program Files\Zulu\zulu-21` (Zulu JDK 21) |
| Android SDK (`ANDROID_HOME`) | `C:\Users\JuziD\AppData\Local\Android\Sdk` |
| Android NDK (`NDK_HOME`) | `C:\Users\JuziD\AppData\Local\Android\Sdk\ndk\29.0.14206865` |
| Node / pnpm | Node v24.11.1 / pnpm v11.21.0 |

## 2. 一次性环境检查

运行项目内置的 PowerShell 检查脚本：

```powershell
.\scripts\check-android-env.ps1
```

若尚未安装 Rust Android 编译目标，请执行：

```powershell
rustup target add aarch64-linux-android armv7-linux-androideabi i686-linux-android x86_64-linux-android
```

## 3. 设置环境变量（当前会话或系统环境变量）

```powershell
$env:JAVA_HOME = "C:\Program Files\Zulu\zulu-21"
$env:ANDROID_HOME = "C:\Users\JuziD\AppData\Local\Android\Sdk"
$env:NDK_HOME = "C:\Users\JuziD\AppData\Local\Android\Sdk\ndk\29.0.14206865"
$env:Path = "$env:JAVA_HOME\bin;$env:ANDROID_HOME\platform-tools;$env:Path"
```

## 4. 初始化与构建 Android 工程

> 注意：本机使用项目本地 `@tauri-apps/cli`（通过 `pnpm` 调用），无需全局安装 `cargo-tauri`。

1. 安装前端依赖：
   ```powershell
   pnpm install
   ```

2. 初始化 Tauri Android 原生工程（生成 `src-tauri/gen/android`）：
   ```powershell
   pnpm tauri:android:init
   ```

3. 启动真机或模拟器开发调试（需开启 USB 调试或启动 AVD）：
   ```powershell
   pnpm tauri:android:dev
   ```

4. 构建 Release APK / AAB：
   ```powershell
   pnpm tauri:android:build
   ```

## 5. 原生架构说明

- `src-tauri/Cargo.toml` 已配置 `[lib] name = "mellowlight_lib"` 与 `crate-type = ["staticlib", "cdylib", "rlib"]`，桌面端专属依赖通过 `#[cfg(not(any(target_os = "android", target_os = "ios")))]` 隔离。
- `crates/storage` 的 `keyring` 密钥库已对 `android` / `ios` 做条件编译隔离，移动端提供 `MobileSecretStore` 桥接实现。
- 内置 SQLite 通过 `sqlx 0.8` 的 `sqlite` 特性（启用 `sqlx-sqlite/bundled` 与 `libsqlite3-sys/bundled`，在 Android 下自动启用 `SQLITE_TEMP_STORE=3` 并由 NDK `cc` 编译 `sqlite3.c`）全平台静态/内嵌打包，无系统 `libsqlite3` 依赖；连接层启用 `WAL`、`synchronous=NORMAL`、`busy_timeout=5s` 与 `temp_store=MEMORY` 以兼容桌面与移动端 `app_data_dir`。
- `index.html` 已启用 `viewport-fit=cover`，前端通过 `env(safe-area-inset-top)` 与 `env(safe-area-inset-bottom)` 适配 Android 状态栏与手势导航条。
