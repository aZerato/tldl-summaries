# build_cpu_check.ps1 — CPU-only `cargo build` to validate the refactored
# build.rs end-to-end on the default (revert-lever) path.
#
# Loads the captured VS env (vscmd_env.txt) exactly like dev-gpu.ps1 does, but
# sets NO `TLDL_GPU` (=> GpuSet all-off => pure-CPU build, no Vulkan/CUDA SDKs
# needed) and does NOT touch CUDA. Run from the repo root:
#   powershell -ExecutionPolicy Bypass -File src-tauri/scripts/build_cpu_check.ps1
$ErrorActionPreference = 'Stop'
$tauriDir = Split-Path -Parent $PSScriptRoot          # ...\src-tauri
$envFile  = Join-Path $PSScriptRoot 'vscmd_env.txt'
if (-not (Test-Path $envFile)) {
    throw "vscmd_env.txt introuvable dans $PSScriptRoot."
}
$envs = @{}
foreach ($line in [IO.File]::ReadAllLines($envFile)) {
    if ($line -match '^([A-Za-z_][A-Za-z0-9_]*)=(.*)$') { $envs[$Matches[1]] = $Matches[2] }
}
foreach ($k in $envs.Keys) { [Environment]::SetEnvironmentVariable($k, $envs[$k], 'Process') }
$env:VS70COMNTOOLS = 'C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\Common7\Tools\'
# CPU only: make sure TLDL_GPU is unset (pure-CPU build, the default/revert path).
$env:TLDL_GPU = $null
Set-Location $tauriDir
# `cargo` writes progress to stderr; do NOT let `2>&1` + ErrorActionPreference
# turn that into a NativeCommandError. Run it plainly and read the exit code.
cargo build
if ($LASTEXITCODE -ne 0) { throw "cargo build échoué (exit $LASTEXITCODE)" }
Write-Host "BUILD OK (CPU-only, TLDL_GPU unset)"
