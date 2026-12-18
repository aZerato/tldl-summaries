; GPU runtime libraries (F10) — NSIS install/uninstall hooks.
;
; cublas64_12 / cublasLt64_12 / cudart64_12 / vulkan-1 are HARD imports of the
; main exe (and tldl-llm.exe): the Windows loader resolves them at image load,
; BEFORE any Rust code runs. They must therefore be written NEXT TO the exes
; ($INSTDIR) — NOT into the resources tree, which lands in $INSTDIR\_up_ and
; which the loader never searches.
;
; THIS FILE IS OVERWRITTEN BY CI (the "Stage GPU runtime libs" step) on GPU
; jobs only: the 4 `File`/`Delete` directives with the staged dir baked in.
; On CPU-only jobs (the `TLDL_GPU=""` revert lever) the step writes nothing —
; this checked-in default (the EMPTY form below) is used as-is, producing a
; plain CPU-only installer. The macro bodies are empty here; the macro NAMES
; must still be defined (even empty) so the template's `!ifmacrodef` checks
; pass and the hooks expand to nothing.
;
; WHY the whole file is CI-written (no env, no guard): NSIS `File` is a
; COMPILE-time directive — a runtime `${If}` cannot guard it (makensis would
; try to embed a file that does not exist), and the preprocessor `!if` is
; illegal inside a `!macro` body. So the empty-vs-full decision is made by the
; bundling process itself (the CI step), which owns the staged dir.
;
; TWO gotchas the checked-in form and the CI step both honor:
;   - The macro names are CASE-SENSITIVE — the template checks
;     `!ifmacrodef NSIS_HOOK_PREINSTALL` / `NSIS_HOOK_PREUNINSTALL` (all-caps
;     `HOOK`). `NSIS_hook_...` would be silently skipped.
;   - This makensis (NSIS 3.13) closes macros with `!macroend` (NOT
;     `!endmacro`).
;
; Wired in via `bundle > windows > nsis > installerHooks`. The template does
; `!include` of this file at the top level; NSIS_HOOK_PREINSTALL is expanded
; inside `Section Install` right after `SetOutPath $INSTDIR` (so the 4 DLLs
; land next to the exes), and NSIS_hook_PREUNINSTALL at the very start of
; `Section Uninstall` (before the template's own Deletes), so the 4 DLLs are
; removed on uninstall.

!macro NSIS_HOOK_PREINSTALL
!macroend

!macro NSIS_HOOK_PREUNINSTALL
!macroend
