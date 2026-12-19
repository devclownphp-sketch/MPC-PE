$ErrorActionPreference = "Stop"
$completeRoot = (Resolve-Path "$PSScriptRoot\..\..").Path
$distWin = Join-Path $completeRoot "dist\windows-x64"
$installDir = Join-Path $completeRoot "install"
$portableDist = Join-Path $completeRoot "dist\MPC-PE-Portable-Setup.exe"
$portableInstall = Join-Path $installDir "MPC-PE-Portable-Setup.exe"
$buildTmp = Join-Path $PSScriptRoot "_build"

if (-not (Test-Path "$distWin\mpc-be64.exe")) {
    throw "Windows dist payload missing at $distWin\mpc-be64.exe"
}
if (-not (Test-Path "$distWin\stream-core.exe")) {
    throw "stream-core.exe missing at $distWin\stream-core.exe"
}

if (-not (Test-Path $installDir)) { New-Item -ItemType Directory -Path $installDir -Force | Out-Null }
if (-not (Test-Path $buildTmp)) { New-Item -ItemType Directory -Path $buildTmp -Force | Out-Null }

Remove-Item (Join-Path $installDir "MPC-BE-Stream-Setup.exe") -Force -ErrorAction SilentlyContinue
Remove-Item (Join-Path $completeRoot "dist\MPC-BE-Stream-Setup.exe") -Force -ErrorAction SilentlyContinue
Remove-Item (Join-Path $installDir "MPC-BE-Stream-Portable-Setup.exe") -Force -ErrorAction SilentlyContinue
Remove-Item (Join-Path $completeRoot "dist\MPC-BE-Stream-Portable-Setup.exe") -Force -ErrorAction SilentlyContinue

$vsDev = @(
    "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\Common7\Tools\VsDevCmd.bat",
    "C:\Program Files\Microsoft Visual Studio\2022\Community\Common7\Tools\VsDevCmd.bat",
    "C:\Program Files\Microsoft Visual Studio\2022\Professional\Common7\Tools\VsDevCmd.bat",
    "C:\Program Files\Microsoft Visual Studio\2022\Enterprise\Common7\Tools\VsDevCmd.bat"
) | Where-Object { Test-Path $_ } | Select-Object -First 1

if (-not $vsDev) {
    throw "Visual Studio 2022 VsDevCmd.bat not found."
}

$tarFile = Join-Path $buildTmp "payload.tar"
$xzFile = Join-Path $buildTmp "payload.tar.xz"
$rcFile = Join-Path $buildTmp "setup.rc"
$resFile = Join-Path $buildTmp "setup.res"

if (Test-Path $tarFile) { Remove-Item $tarFile -Force }
if (Test-Path $xzFile) { Remove-Item $xzFile -Force }

tar.exe -cf "$tarFile" -C "$distWin" --exclude=logs .
if ($LASTEXITCODE -ne 0) { throw "Failed creating tar payload." }

$sevenZip = "C:\Program Files\7-Zip\7z.exe"
if (Test-Path $sevenZip) {
    & $sevenZip a -txz -mx=9 -mmt=on -y "$xzFile" "$tarFile" | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "7-Zip xz compression failed." }
} else {
    tar.exe -cJf "$xzFile" -C "$distWin" --exclude=logs .
    if ($LASTEXITCODE -ne 0) { throw "tar xz compression failed." }
}

$xzBytes = (Get-Item $xzFile).Length
Write-Output "PACKED_XZ_BYTES=$xzBytes"

$rcContent = "101 RCDATA `"$($xzFile.Replace('\', '\\'))`"`r`n"
$icoPath = Join-Path $completeRoot "apps\windows\mpc-be-1.9.3\src\apps\mplayerc\res\icon.ico"
if (Test-Path $icoPath) {
    $rcContent = "1 ICON `"$($icoPath.Replace('\', '\\'))`"`r`n" + $rcContent
}
Set-Content -Path $rcFile -Value $rcContent -Encoding ASCII

$rcCmd = "`"$vsDev`" -arch=amd64 -no_logo && rc.exe /nologo /fo `"$resFile`" `"$rcFile`""
cmd /c $rcCmd
if ($LASTEXITCODE -ne 0) { throw "Resource compilation failed." }

$libs = "user32.lib gdi32.lib comctl32.lib shell32.lib ole32.lib uuid.lib advapi32.lib shlwapi.lib"
$portableCmd = "`"$vsDev`" -arch=amd64 -no_logo && cl.exe /nologo /std:c++20 /EHsc /O2 /DUNICODE /D_UNICODE /DPORTABLE_MODE=1 `"$PSScriptRoot\setup_main.cpp`" `"$resFile`" /Fe:`"$portableDist`" /Fo:`"$buildTmp\\p_`" /link /SUBSYSTEM:WINDOWS $libs"
cmd /c $portableCmd
if ($LASTEXITCODE -ne 0) { throw "Failed to compile MPC-PE-Portable-Setup.exe" }

Copy-Item $portableDist $portableInstall -Force
Write-Output "PORTABLE_SETUP_READY=$portableInstall ($((Get-Item $portableInstall).Length) bytes)"
