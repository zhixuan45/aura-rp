param(
    [ValidateSet('auto', 'windows', 'android', 'all')]
    [string]$Target = 'auto',
    [ValidateSet('portable', 'nsis', 'msi', 'all')]
    [string]$WindowsBundle = 'portable',
    [ValidateSet('apk', 'aab', 'both')]
    [string]$AndroidFormat = 'apk',
    [switch]$SkipTests,
    [switch]$AutoInstallTargets
)

$ErrorActionPreference = 'Stop'

$ScriptsDir = $PSScriptRoot

if ($Target -eq 'auto' -or $Target -eq 'windows' -or $Target -eq 'all') {
    & (Join-Path $ScriptsDir 'build-windows.ps1') -Bundle $WindowsBundle -SkipTests:$SkipTests
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}

if ($Target -eq 'android' -or $Target -eq 'all') {
    & (Join-Path $ScriptsDir 'build-android.ps1') -Format $AndroidFormat -AutoInstallTargets:$AutoInstallTargets
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}
