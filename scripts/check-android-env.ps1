# Mellowlight Android Build Environment Verification Script (Windows)
$ErrorActionPreference = "Continue"

Write-Host "=== Mellowlight Android 环境检查 ===" -ForegroundColor Cyan

$expectedJava = "C:\Program Files\Zulu\zulu-21"
$expectedSdk  = "C:\Users\JuziD\AppData\Local\Android\Sdk"
$expectedNdk  = "C:\Users\JuziD\AppData\Local\Android\Sdk\ndk\29.0.14206865"

function Test-Check {
    param([string]$Label, [bool]$Ok, [string]$Detail)
    if ($Ok) {
        Write-Host "[OK]   $Label : $Detail" -ForegroundColor Green
    } else {
        Write-Host "[MISS] $Label : $Detail" -ForegroundColor Red
    }
}

$javaPath = if ($env:JAVA_HOME) { $env:JAVA_HOME } else { $expectedJava }
Test-Check "JAVA_HOME (Zulu 21)" (Test-Path "$javaPath\bin\java.exe") $javaPath

$sdkPath = if ($env:ANDROID_HOME) { $env:ANDROID_HOME } else { $expectedSdk }
Test-Check "Android SDK" (Test-Path "$sdkPath\platform-tools\adb.exe") $sdkPath

$ndkPath = if ($env:NDK_HOME) { $env:NDK_HOME } else { $expectedNdk }
Test-Check "Android NDK" (Test-Path $ndkPath) $ndkPath

$nodeVer = (node -v 2>$null)
Test-Check "Node.js" ($LASTEXITCODE -eq 0) ($nodeVer -join "")

$pnpmVer = (pnpm -v 2>$null)
Test-Check "pnpm" ($LASTEXITCODE -eq 0) ($pnpmVer -join "")

$rustTargets = (rustup target list --installed 2>$null)
$requiredTargets = @("aarch64-linux-android", "armv7-linux-androideabi", "i686-linux-android", "x86_64-linux-android")
foreach ($t in $requiredTargets) {
    $hasTarget = $rustTargets -contains $t
    Test-Check "Rust target $t" $hasTarget $(if ($hasTarget) { "installed" } else { "run: rustup target add $t" })
}

$localTauriCli = Test-Path (Join-Path $PSScriptRoot "..\node_modules\.bin\tauri.cmd")
Test-Check "Local @tauri-apps/cli" $localTauriCli "pnpm tauri"

Write-Host "`n提示：若环境变量未全局生效，可执行：" -ForegroundColor Yellow
Write-Host "`$env:JAVA_HOME = `"$expectedJava`""
Write-Host "`$env:ANDROID_HOME = `"$expectedSdk`""
Write-Host "`$env:NDK_HOME = `"$expectedNdk`""
