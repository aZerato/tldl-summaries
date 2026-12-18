# Bundled FFmpeg (to do)

Constraint C5: the video is converted to audio **in** the app.
At the "bundling" step, the static binaries per platform
(`ffmpeg` + `ffprobe`) will be placed here:

```
assets/ffmpeg/
├─ x86_64-pc-windows-msvc/ffmpeg.exe
├─ x86_64-pc-windows-msvc/ffprobe.exe
├─ aarch64-apple-darwin/ffmpeg
└─ x86_64-unknown-linux-gnu/ffmpeg
```

In the meantime, the core uses the `TLDL_FFMPEG_DIR` env var (binaries folder)
or the system `PATH` (cf. `src-tauri/src/media.rs`).
