# dev-gpu.ps1 — start the app (dev) on the GPU (CUDA) build without re-entering the env.
#
# Why this wrapper: `npm run tauri dev` relaunches an internal `cargo build`
# (the `tldl` binary) which compiles whisper.cpp/llama.cpp via CMake — it
# needs the MSVC env (cl.exe/nmake, INCLUDE/LIB) + TLDL_GPU/CUDA_PATH.
# A bare shell does not have them → CMake "nmake not found" (build script exit 101).
#
# This script:
#   1. reloads the captured VS env (`vscmd_env.txt`, next to the script):
#      cl/nmake/INCLUDE/LIB,
#   2. sets the F10 gate (TLDL_GPU=cuda, CUDA_PATH),
#   3. puts the CUDA `bin\x64` (cublas64_13/cudart64_13) on the *runtime* PATH
#      — else STATUS_DLL_NOT_FOUND at app boot,
#   4. starts `npm run tauri dev`.
#
# Usage:  npm run dev:gpu      (or: powershell -File dev-gpu.ps1)
$ErrorActionPreference = 'Stop'

$tauriDir = Split-Path -Parent $PSScriptRoot    # ...\src-tauri
$repoRoot = Split-Path -Parent $tauriDir       # ...\tldl-summaries
$envFile  = Join-Path $PSScriptRoot 'vscmd_env.txt'

if (-not (Test-Path $envFile)) {
    throw "vscmd_env.txt introuvable dans $PSScriptRoot. Capture l'env VS (voir docs/architecture.md §10) et dépose-le ici."
}

# 1. VS env (cl/nmake/INCLUDE/LIB...).
$envs = @{}
foreach ($line in [IO.File]::ReadAllLines($envFile)) {
    if ($line -match '^([A-Za-z_][A-Za-z0-9_]*)=(.*)$') { $envs[$Matches[1]] = $Matches[2] }
}
foreach ($k in $envs.Keys) { [Environment]::SetEnvironmentVariable($k, $envs[$k], 'Process') }
# CMake MSVC discovery (defensive).
$env:VS70COMNTOOLS = 'C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\Common7\Tools\'

# 2. Gate F10 (GPU) + toolkit CUDA.
$env:TLDL_GPU  = 'cuda'
$env:CUDA_PATH = 'C:\Program Files\NVIDIA GPU Computing Toolkit\CUDA\v13.5'

# 3. CUDA runtime DLLs: `bin\x64` (not `bin`, which only has nvcc/ptxas).
#    IMPORTANT: the VS env (above) OVERWRITES the shell PATH → we must
#    re-bring bin\x64 here, else STATUS_DLL_NOT_FOUND at app boot.
#    The `tldl-llm` subprocess inherits this PATH (Command without env_clear).
$env:PATH = 'C:\Program Files\NVIDIA GPU Computing Toolkit\CUDA\v13.5\bin\x64;' + $env:PATH

# 4. Start the app.
Set-Location $repoRoot
npm run tauri dev
