param(
    [switch]$SkipMpcBeRebuild
)

$ErrorActionPreference = "Stop"
$completeRoot = (Resolve-Path "$PSScriptRoot\..").Path

Write-Output "============================================="
Write-Output " MPC-PE (Pink Edition) - Windows x64 Builder"
Write-Output " Root: $completeRoot"
Write-Output "============================================="

Write-Output "`n[Stage 1/3] Rust MPC-PE Workspace (fmt + clippy + test + audit + deny)..."
$vsDev = @(
    "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\Common7\Tools\VsDevCmd.bat",
    "C:\Program Files\Microsoft Visual Studio\2022\Community\Common7\Tools\VsDevCmd.bat",
    "C:\Program Files\Microsoft Visual Studio\2022\Professional\Common7\Tools\VsDevCmd.bat",
    "C:\Program Files\Microsoft Visual Studio\2022\Enterprise\Common7\Tools\VsDevCmd.bat"
) | Where-Object { Test-Path $_ } | Select-Object -First 1

if (-not $vsDev) { throw "VsDevCmd.bat not found" }
cmd /c "`"$vsDev`" -arch=amd64 -no_logo && cd /d `"$completeRoot`" && cargo +stable-x86_64-pc-windows-msvc fmt --check && cargo +stable-x86_64-pc-windows-msvc clippy --workspace --all-targets -- -D warnings -A clippy::collapsible_if && cargo +stable-x86_64-pc-windows-msvc test --workspace && cargo +stable-x86_64-pc-windows-msvc audit && cargo +stable-x86_64-pc-windows-msvc deny check"
if ($LASTEXITCODE -ne 0) { throw "Rust test/security gate failed ($LASTEXITCODE)" }

Write-Output "`n[Stage 2/3] Building Windows x64 Player + Packaging..."
$winScript = Join-Path $completeRoot "apps\windows\build-windows.ps1"
if ($SkipMpcBeRebuild) {
    & $winScript -SkipMpcBeRebuild
} else {
    & $winScript
}

Write-Output "`n[Stage 3/3] Building Portable Setup EXE..."
$instScript = Join-Path $completeRoot "apps\installer\build-installer.ps1"
& $instScript

Write-Output "`nWINDOWS_BUILD_COMPLETE"
