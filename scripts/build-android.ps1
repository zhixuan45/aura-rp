param(
    [ValidateSet('apk', 'aab', 'both')]
    [string]$Format = 'apk',
    [switch]$Debug,
    [switch]$Universal,
    [switch]$AutoInstallTargets,
    [switch]$CheckOnly
)

$ErrorActionPreference = 'Stop'

$RepoRoot = Split-Path -Parent $PSScriptRoot
$OutRoot = Join-Path $RepoRoot 'dist-packages\android'
$GenAndroid = Join-Path $RepoRoot 'src-tauri\gen\android'
$KeystoreProperties = Join-Path $GenAndroid 'keystore.properties'
$RequiredTargets = @('aarch64-linux-android', 'armv7-linux-androideabi', 'i686-linux-android', 'x86_64-linux-android')

function Find-JavaHome {
    if ($env:JAVA_HOME -and (Test-Path (Join-Path $env:JAVA_HOME 'bin\java.exe'))) {
        return $env:JAVA_HOME
    }
    $Candidates = @(
        'C:\Program Files\Zulu\zulu-21',
        'C:\Program Files\Android\Android Studio\jbr'
    )
    if (Test-Path 'C:\Program Files\Java') {
        $Candidates += (Get-ChildItem 'C:\Program Files\Java' -Directory | Sort-Object Name -Descending | ForEach-Object { $_.FullName })
    }
    foreach ($C in $Candidates) {
        if ($C -and (Test-Path (Join-Path $C 'bin\java.exe'))) {
            return $C
        }
    }
    return $null
}

function Find-AndroidSdk {
    foreach ($C in @($env:ANDROID_HOME, $env:ANDROID_SDK_ROOT, (Join-Path $env:LOCALAPPDATA 'Android\Sdk'))) {
        if ($C -and (Test-Path $C)) {
            return $C
        }
    }
    return $null
}

function Find-AndroidNdk {
    param([string]$SdkPath)
    foreach ($C in @($env:NDK_HOME, $env:ANDROID_NDK_HOME)) {
        if ($C -and (Test-Path $C)) {
            return $C
        }
    }
    if ($SdkPath) {
        $NdkRoot = Join-Path $SdkPath 'ndk'
        if (Test-Path $NdkRoot) {
            $Latest = Get-ChildItem $NdkRoot -Directory | Sort-Object Name -Descending | Select-Object -First 1
            if ($Latest) {
                return $Latest.FullName
            }
        }
    }
    return $null
}

function Get-Sha256Lower {
    param([string]$Path)
    $Stream = [System.IO.File]::OpenRead($Path)
    try {
        $Hasher = [System.Security.Cryptography.SHA256]::Create()
        try {
            $Bytes = $Hasher.ComputeHash($Stream)
            return ([System.BitConverter]::ToString($Bytes) -replace '-', '').ToLowerInvariant()
        }
        finally {
            $Hasher.Dispose()
        }
    }
    finally {
        $Stream.Dispose()
    }
}

function ConvertTo-JavaPropertyValue {
    param([string]$Value)
    return $Value.Replace('\', '\\').Replace("`r", '\r').Replace("`n", '\n').Replace("`t", '\t')
}

$JavaHome = Find-JavaHome
$AndroidHome = Find-AndroidSdk
$NdkHome = Find-AndroidNdk -SdkPath $AndroidHome

Write-Host '=== Mellowlight Android Build Check ===' -ForegroundColor Cyan
Write-Host ("JAVA_HOME    : {0}" -f ($(if ($JavaHome) { $JavaHome } else { 'MISSING' })))
Write-Host ("ANDROID_HOME : {0}" -f ($(if ($AndroidHome) { $AndroidHome } else { 'MISSING' })))
Write-Host ("NDK_HOME     : {0}" -f ($(if ($NdkHome) { $NdkHome } else { 'MISSING' })))

$InstalledTargets = @()
$RustupOut = rustup target list --installed 2>$null
if ($LASTEXITCODE -eq 0 -and $RustupOut) {
    $InstalledTargets = $RustupOut -split "`r?`n" | ForEach-Object { $_.Trim() } | Where-Object { $_ }
}

$MissingTargets = @()
foreach ($Target in $RequiredTargets) {
    if ($InstalledTargets -contains $Target) {
        Write-Host "[OK]   Rust target $Target" -ForegroundColor Green
    } else {
        Write-Host "[MISS] Rust target $Target" -ForegroundColor Yellow
        $MissingTargets += $Target
    }
}

if ($AutoInstallTargets -and $MissingTargets.Count -gt 0) {
    Write-Host "`n==> Installing missing Rust Android targets..." -ForegroundColor Cyan
    rustup target add @MissingTargets
    if ($LASTEXITCODE -ne 0) {
        throw 'Failed to install Rust Android targets.'
    }
    $MissingTargets = @()
}

$HasSigningEnv = [bool](
    $env:ANDROID_KEYSTORE_PATH -and
    (Test-Path $env:ANDROID_KEYSTORE_PATH) -and
    $env:ANDROID_KEYSTORE_PASSWORD -and
    $env:ANDROID_KEY_ALIAS -and
    $env:ANDROID_KEY_PASSWORD
)
$HasSigningFile = Test-Path $KeystoreProperties
$HasSigning = $HasSigningEnv -or $HasSigningFile
$SigningStatus = if ($HasSigningEnv) {
    "Configured ($($env:ANDROID_KEYSTORE_PATH))"
} elseif ($HasSigningFile) {
    "Configured ($KeystoreProperties)"
} else {
    'Unsigned / Debug keystore mode'
}
Write-Host ("Signing      : {0}" -f $SigningStatus)

if ($CheckOnly) {
    exit 0
}

if (-not $JavaHome) { throw 'JAVA_HOME not found (JDK 17/21 required).' }
if (-not $AndroidHome) { throw 'ANDROID_HOME not found.' }
if (-not $NdkHome) { throw 'NDK_HOME not found under Android SDK ndk/.' }
if ($MissingTargets.Count -gt 0) {
    throw ("Missing Rust targets: {0}. Re-run with -AutoInstallTargets or run: rustup target add {1}" -f ($MissingTargets -join ', '), ($MissingTargets -join ' '))
}

$env:JAVA_HOME = $JavaHome
$env:ANDROID_HOME = $AndroidHome
$env:NDK_HOME = $NdkHome
$env:Path = "$JavaHome\bin;$AndroidHome\platform-tools;$env:Path"

Push-Location $RepoRoot
try {
    if (-not (Test-Path $GenAndroid)) {
        Write-Host "`n==> Initializing Tauri Android project..." -ForegroundColor Cyan
        pnpm tauri android init
        if ($LASTEXITCODE -ne 0) {
            throw 'pnpm tauri android init failed.'
        }
    }

    if ($HasSigningEnv) {
        $Lines = @(
            "storeFile=$(ConvertTo-JavaPropertyValue $env:ANDROID_KEYSTORE_PATH.Replace('\', '/'))",
            "storePassword=$(ConvertTo-JavaPropertyValue $env:ANDROID_KEYSTORE_PASSWORD)",
            "keyAlias=$(ConvertTo-JavaPropertyValue $env:ANDROID_KEY_ALIAS)",
            "keyPassword=$(ConvertTo-JavaPropertyValue $env:ANDROID_KEY_PASSWORD)"
        )
        [System.IO.File]::WriteAllText($KeystoreProperties, ($Lines -join "`n") + "`n", (New-Object System.Text.UTF8Encoding $false))
        Write-Host ("Signing config written: {0}" -f $KeystoreProperties) -ForegroundColor Green
    }

    $BuildArgs = @('tauri', 'android', 'build')
    if ($Debug) {
        $BuildArgs += '--debug'
    }
    if (-not $Universal) {
        $BuildArgs += '--split-per-abi'
    }
    if ($Format -eq 'apk') {
        $BuildArgs += '--apk'
    } elseif ($Format -eq 'aab') {
        $BuildArgs += '--aab'
    }

    Write-Host "`n==> Running: pnpm $($BuildArgs -join ' ')" -ForegroundColor Cyan
    pnpm @BuildArgs
    if ($LASTEXITCODE -ne 0) {
        throw 'pnpm tauri android build failed.'
    }

    New-Item -ItemType Directory -Force -Path $OutRoot | Out-Null
    Remove-Item -Path (Join-Path $OutRoot '*.apk'), (Join-Path $OutRoot '*.aab') -ErrorAction SilentlyContinue
    $AndroidOutBase = Join-Path $GenAndroid 'app\build\outputs'
    $Artifacts = @()

    if ($Format -eq 'apk' -or $Format -eq 'both') {
        Get-ChildItem -Path $AndroidOutBase -Recurse -Filter '*.apk' -ErrorAction SilentlyContinue | Where-Object {
            $Universal -or $_.FullName -notmatch '\\apk\\universal\\'
        } | ForEach-Object {
            $Dst = Join-Path $OutRoot $_.Name
            Copy-Item -Force $_.FullName $Dst
            $Artifacts += $Dst
        }
    }
    if ($Format -eq 'aab' -or $Format -eq 'both') {
        Get-ChildItem -Path $AndroidOutBase -Recurse -Filter '*.aab' -ErrorAction SilentlyContinue | ForEach-Object {
            $Dst = Join-Path $OutRoot $_.Name
            Copy-Item -Force $_.FullName $Dst
            $Artifacts += $Dst
        }
    }

    if ($Artifacts.Count -eq 0) {
        throw "No APK/AAB outputs found under $AndroidOutBase"
    }

    $SumLines = foreach ($Item in ($Artifacts | Sort-Object -Unique)) {
        $Hash = Get-Sha256Lower -Path $Item
        "$Hash  $(Split-Path -Leaf $Item)"
    }
    $SumFile = Join-Path $OutRoot 'SHA256SUMS.txt'
    [System.IO.File]::WriteAllText($SumFile, ($SumLines -join "`n") + "`n", (New-Object System.Text.UTF8Encoding $false))

    Write-Host "`nAndroid packaging complete:" -ForegroundColor Green
    foreach ($Item in ($Artifacts | Sort-Object -Unique)) {
        Write-Host "  - $Item"
    }
    Write-Host "  - $SumFile"
}
finally {
    Pop-Location
}
