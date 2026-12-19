param(
    [switch]$SkipMpcBeRebuild
)

$ErrorActionPreference = "Stop"
$completeRoot = (Resolve-Path "$PSScriptRoot\..\..").Path
$mpcBeRoot = Join-Path $PSScriptRoot "mpc-be-1.9.3"
$distWin = Join-Path $completeRoot "dist\windows-x64"

if (-not (Test-Path $distWin)) { New-Item -ItemType Directory -Path $distWin -Force | Out-Null }

$vsDev = @(
    "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\Common7\Tools\VsDevCmd.bat",
    "C:\Program Files\Microsoft Visual Studio\2022\Community\Common7\Tools\VsDevCmd.bat",
    "C:\Program Files\Microsoft Visual Studio\2022\Professional\Common7\Tools\VsDevCmd.bat",
    "C:\Program Files\Microsoft Visual Studio\2022\Enterprise\Common7\Tools\VsDevCmd.bat"
) | Where-Object { Test-Path $_ } | Select-Object -First 1

if (-not $vsDev) {
    throw "Visual Studio 2022 VsDevCmd.bat not found."
}

Write-Output "[Windows 1/3] Building Rust MPC-PE workspace (--release)..."
cmd /c "`"$vsDev`" -arch=amd64 -no_logo && cd /d `"$completeRoot`" && cargo +stable-x86_64-pc-windows-msvc test --workspace && cargo +stable-x86_64-pc-windows-msvc build --workspace --release"
if ($LASTEXITCODE -ne 0) { throw "Rust Windows build failed." }

if (-not $SkipMpcBeRebuild) {
    if (-not (Test-Path "$mpcBeRoot\mpc-be.sln")) {
        throw "MPC-BE solution not found at $mpcBeRoot\mpc-be.sln"
    }
    Write-Output "[Windows 2/3] Building MPC-PE C++ host (Release x64)..."
    cmd /c "`"$vsDev`" -arch=amd64 -no_logo && cd /d `"$mpcBeRoot`" && msbuild mpc-be.sln /t:Build /p:Configuration=Release;Platform=x64 /m /nologo /v:minimal"
    if ($LASTEXITCODE -ne 0) { throw "MPC-PE MSBuild failed." }
    if (Test-Path "$mpcBeRoot\MPCBEShellExt.sln") {
        cmd /c "`"$vsDev`" -arch=amd64 -no_logo && cd /d `"$mpcBeRoot`" && msbuild MPCBEShellExt.sln /t:Build /p:Configuration=Release;Platform=x64 /m /nologo /v:minimal"
        if ($LASTEXITCODE -ne 0) { throw "MPCBEShellExt MSBuild failed." }
    }
    Remove-Item "$distWin\mpc-be64.exe" -Force -ErrorAction SilentlyContinue
    Copy-Item "$mpcBeRoot\_bin\mpc-be_x64\mpc-pe64.exe" "$distWin\mpc-pe64.exe" -Force
    if (Test-Path "$mpcBeRoot\_bin\mpc-be_x64\mpciconlib.dll") {
        Copy-Item "$mpcBeRoot\_bin\mpc-be_x64\mpciconlib.dll" "$distWin\mpciconlib.dll" -Force
    }
    if (Test-Path "$mpcBeRoot\_bin\mpc-be_x64\MPCBEShellExt64.dll") {
        Copy-Item "$mpcBeRoot\_bin\mpc-be_x64\MPCBEShellExt64.dll" "$distWin\MPCBEShellExt64.dll" -Force
    }
    if (Test-Path "$mpcBeRoot\_bin\mpc-be_x64\Shaders") {
        Copy-Item "$mpcBeRoot\_bin\mpc-be_x64\Shaders" "$distWin\" -Recurse -Force
    }
    if (Test-Path "$mpcBeRoot\_bin\mpc-be_x64\Shaders11") {
        Copy-Item "$mpcBeRoot\_bin\mpc-be_x64\Shaders11" "$distWin\" -Recurse -Force
    }
}

Write-Output "[Windows 3/3] Packaging dist\windows-x64\..."
Copy-Item "$completeRoot\target\release\stream-core.exe" "$distWin\stream-core.exe" -Force
$peFfiDll = Join-Path $completeRoot "target\release\pe_ffi.dll"
if (Test-Path $peFfiDll) {
    Copy-Item $peFfiDll "$distWin\pe_ffi.dll" -Force
}
$mpcVrAx = Join-Path $completeRoot "apps\windows\filters\MpcVideoRenderer64.ax"
if (Test-Path $mpcVrAx) {
    Copy-Item $mpcVrAx "$distWin\MpcVideoRenderer64.ax" -Force
}
$ytDlpExe = Join-Path $completeRoot "apps\windows\tools\yt-dlp.exe"
if (Test-Path $ytDlpExe) {
    Copy-Item $ytDlpExe "$distWin\yt-dlp.exe" -Force
}
@("LICENSE.txt") | ForEach-Object {
    $src = Join-Path $mpcBeRoot $_
    if ((Test-Path $src) -and -not (Test-Path (Join-Path $distWin $_))) {
        Copy-Item $src (Join-Path $distWin $_) -Force
    }
}
$rootReadme = Join-Path $completeRoot "README.md"
if (Test-Path $rootReadme) {
    Copy-Item $rootReadme (Join-Path $distWin "README.md") -Force
}
Write-Output "WINDOWS_PRD_READY=$distWin"
