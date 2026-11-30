param(
    [ValidateSet('portable', 'nsis', 'msi', 'all')]
    [string]$Bundle = 'portable',
    [switch]$SkipTests
)

$ErrorActionPreference = 'Stop'

$RepoRoot = Split-Path -Parent $PSScriptRoot
$OutRoot = Join-Path $RepoRoot 'dist-packages\windows'
$PortableDir = Join-Path $OutRoot 'portable'
$ReleaseDir = Join-Path $RepoRoot 'src-tauri\target\release'
$BundleDir = Join-Path $ReleaseDir 'bundle'

function Invoke-Step {
    param(
        [string]$Label,
        [scriptblock]$Action
    )
    Write-Host "`n==> $Label" -ForegroundColor Cyan
    & $Action
    if ($LASTEXITCODE -ne 0) {
        throw "Step failed ($Label) with exit code $LASTEXITCODE"
    }
}

Push-Location $RepoRoot
try {
    if (-not $SkipTests) {
        Invoke-Step 'Running Rust workspace tests' {
            cargo test --workspace
        }
    } else {
        Write-Host "`n==> Skipping Rust workspace tests (-SkipTests)" -ForegroundColor Yellow
    }

    Invoke-Step 'Building frontend (tsc && vite build)' {
        pnpm build
    }

    if ($Bundle -eq 'portable') {
        Invoke-Step 'Building Tauri Windows binary (--no-bundle)' {
            pnpm tauri build --no-bundle
        }
    } elseif ($Bundle -eq 'all') {
        Invoke-Step 'Building Tauri Windows binary & NSIS/MSI installers' {
            pnpm tauri build --bundles nsis,msi
        }
    } else {
        Invoke-Step "Building Tauri Windows installer ($Bundle)" {
            pnpm tauri build --bundles $Bundle
        }
    }

    New-Item -ItemType Directory -Force -Path $OutRoot | Out-Null

    $Artifacts = @()

    if ($Bundle -eq 'portable' -or $Bundle -eq 'all') {
        New-Item -ItemType Directory -Force -Path $PortableDir | Out-Null
        $ExeSrc = Join-Path $ReleaseDir 'mellowlight.exe'
        if (-not (Test-Path $ExeSrc)) {
            throw "Expected compiled executable not found: $ExeSrc"
        }
        $ExeDst = Join-Path $PortableDir 'mellowlight.exe'
        Copy-Item -Force $ExeSrc $ExeDst
        $Artifacts += $ExeDst

        $WebViewDll = Join-Path $ReleaseDir 'WebView2Loader.dll'
        if (Test-Path $WebViewDll) {
            $DllDst = Join-Path $PortableDir 'WebView2Loader.dll'
            Copy-Item -Force $WebViewDll $DllDst
            $Artifacts += $DllDst
        }

        $ZipPath = Join-Path $OutRoot 'Aura-RP-windows-x64-portable.zip'
        if (Test-Path $ZipPath) {
            Remove-Item -Force $ZipPath
        }
        Compress-Archive -Path (Join-Path $PortableDir '*') -DestinationPath $ZipPath -Force
        $Artifacts += $ZipPath
    }

    if ($Bundle -eq 'nsis' -or $Bundle -eq 'all') {
        $NsisDir = Join-Path $BundleDir 'nsis'
        if (Test-Path $NsisDir) {
            Get-ChildItem -Path $NsisDir -Filter '*.exe' | ForEach-Object {
                $Dst = Join-Path $OutRoot $_.Name
                Copy-Item -Force $_.FullName $Dst
                $Artifacts += $Dst
            }
        }
    }

    if ($Bundle -eq 'msi' -or $Bundle -eq 'all') {
        $MsiDir = Join-Path $BundleDir 'msi'
        if (Test-Path $MsiDir) {
            Get-ChildItem -Path $MsiDir -Filter '*.msi' | ForEach-Object {
                $Dst = Join-Path $OutRoot $_.Name
                Copy-Item -Force $_.FullName $Dst
                $Artifacts += $Dst
            }
        }
    }

    if ($Artifacts.Count -eq 0) {
        throw 'No Windows build artifacts were produced.'
    }

    $SumLines = foreach ($Item in ($Artifacts | Sort-Object -Unique)) {
        $Hash = (Get-FileHash -Algorithm SHA256 -Path $Item).Hash.ToLowerInvariant()
        $RelPath = $Item.Substring($OutRoot.Length).TrimStart('\', '/').Replace('\', '/')
        "$Hash  $RelPath"
    }
    $SumFile = Join-Path $OutRoot 'SHA256SUMS.txt'
    [System.IO.File]::WriteAllText($SumFile, ($SumLines -join "`n") + "`n", (New-Object System.Text.UTF8Encoding $false))

    Write-Host "`nWindows packaging complete:" -ForegroundColor Green
    foreach ($Item in ($Artifacts | Sort-Object -Unique)) {
        $SizeMb = [Math]::Round((Get-Item $Item).Length / 1MB, 2)
        Write-Host "  - $Item ($SizeMb MB)"
    }
    Write-Host "  - $SumFile"
}
finally {
    Pop-Location
}
