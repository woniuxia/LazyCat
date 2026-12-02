$ErrorActionPreference = "Stop"

Write-Warning "This command builds a Windows NSIS installer. For the default lite portable zip, run: pnpm package:win"

function Resolve-VsDevCmd {
  $candidates = @(
    "C:\Program Files\Microsoft Visual Studio\2022\Community\Common7\Tools\VsDevCmd.bat",
    "C:\Program Files\Microsoft Visual Studio\2022\BuildTools\Common7\Tools\VsDevCmd.bat",
    "C:\Program Files\Microsoft Visual Studio\2022\Professional\Common7\Tools\VsDevCmd.bat",
    "C:\Program Files\Microsoft Visual Studio\2022\Enterprise\Common7\Tools\VsDevCmd.bat"
  )

  foreach ($path in $candidates) {
    if (Test-Path $path) {
      return $path
    }
  }
  return $null
}

function Resolve-Kernel32Lib {
  $windowsKitsLib = "C:\Program Files (x86)\Windows Kits\10\Lib"
  if (!(Test-Path $windowsKitsLib)) {
    return $null
  }

  $versions = Get-ChildItem $windowsKitsLib -Directory | Sort-Object Name -Descending
  foreach ($version in $versions) {
    $candidate = Join-Path $version.FullName "um\x64\kernel32.lib"
    if (Test-Path $candidate) {
      return $candidate
    }
  }
  return $null
}

if (!(Get-Command cargo -ErrorAction SilentlyContinue)) {
  throw "Rust is not installed or not in PATH. Install rustup first."
}

if (!(Get-Command perl -ErrorAction SilentlyContinue)) {
  throw "Perl is required by openssl-sys (vendored OpenSSL). Install Strawberry Perl and reopen terminal."
}

$vsDevCmd = Resolve-VsDevCmd
if (-not $vsDevCmd) {
  throw "VsDevCmd.bat not found. Install Visual Studio 2022 (Community or BuildTools) with C++ desktop workload."
}

$kernel32 = Resolve-Kernel32Lib
if (-not $kernel32) {
  throw "Windows SDK not found (kernel32.lib missing). In Visual Studio Installer, add 'Windows 10/11 SDK' under C++ desktop workload."
}

Write-Host "Using VsDevCmd: $vsDevCmd"
Write-Host "Found kernel32.lib: $kernel32"
Write-Host "Building renderer in PowerShell context..."
pnpm --filter @lazycat/desktop build:web
if ($LASTEXITCODE -ne 0) {
  throw "Renderer build failed with exit code $LASTEXITCODE"
}

Write-Host "Running Tauri build in VS developer environment..."
# Ensure Strawberry Perl is first in PATH (MSYS2 perl lacks modules needed by openssl-src)
$strawberryPerl = "C:\Strawberry\perl\bin"
if (Test-Path $strawberryPerl) {
  $env:Path = "$strawberryPerl;$($env:Path)"
  Write-Host "Prepended Strawberry Perl to PATH: $strawberryPerl"
}
# set LINK=/ignore:4099：vendored OpenSSL 以 /Zi /Fdossl_static.pdb 编译，obj 里的 PDB 路径
# 在打包进 libopenssl_sys-*.rlib 后失效，去重后会对每个 obj 报一次 LNK4099（无害，仅缺
# OpenSSL C 侧调试信息）。注意 rustc 直接调用 link.exe，只有 LINK 环境变量会被读取，
# MSVC 的 CL 变量（仅 cl.exe 读取）在此无效。
# set CL=/FS：vendored OpenSSL 的所有 .c 共用 ossl_static.pdb，走 mspdbsrv 守护进程时
# 会在随机位置报 fatal error C1090 "PDB API call failed, error code '5'"。cl.exe 读取 CL
# 变量，/FS 让它同步写 PDB、不依赖 mspdbsrv，可稳定通过。
$cmd = "`"$vsDevCmd`" -arch=x64 && set PATH=$strawberryPerl;%PATH% && set LINK=/ignore:4099 && set CL=/FS && pnpm --filter @lazycat/desktop build:tauri"
cmd /c $cmd
if ($LASTEXITCODE -ne 0) {
  throw "Tauri build failed with exit code $LASTEXITCODE"
}

Write-Host "Tauri build completed."
