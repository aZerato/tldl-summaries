//! Media: probing (ffprobe) + WAV PCM 16 kHz mono conversion (ffmpeg).
//!
//! C5: the video is converted to audio **inside** the app.
//! Bundled FFmpeg binaries: `assets/ffmpeg/<target>/`, resolved without an
//! env variable (Tauri bundle in release, repo in dev) — see `resolve`.

use serde::Serialize;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaInfo {
    pub path: String,
    pub duration_secs: f64,
    pub has_video: bool,
    pub has_audio: bool,
    pub format: String,
}

/// FFmpeg binary resolution, without relying on an environment variable:
/// 1) `TLDL_FFMPEG_DIR` (override — E2E / tests),
/// 2) release bundle: `<exe>/_up_/assets/ffmpeg/` (Tauri `resources`),
/// 3) dev: the repo's `assets/ffmpeg/` (searched by walking up from the executable),
/// 4) otherwise the system PATH.
pub fn resolve(name: &str) -> String {
    let bin = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    if let Ok(dir) = std::env::var("TLDL_FFMPEG_DIR") {
        let p = Path::new(&dir).join(&bin);
        if p.exists() {
            return p.to_string_lossy().into_owned();
        }
    }
    for base in local_dirs() {
        if let Some(p) = find_in(&base, &bin) {
            return p.to_string_lossy().into_owned();
        }
    }
    bin
}

/// Looks for `bin` directly in `base`, otherwise in one of its subfolders
/// (the FFmpeg binaries are laid under `assets/ffmpeg/<target>/`).
fn find_in(base: &Path, bin: &str) -> Option<PathBuf> {
    let direct = base.join(bin);
    if direct.exists() {
        return Some(direct);
    }
    if let Ok(entries) = std::fs::read_dir(base) {
        for e in entries.flatten() {
            if e.file_type().ok()?.is_dir() {
                let p = e.path().join(bin);
                if p.exists() {
                    return Some(p);
                }
            }
        }
    }
    None
}

/// Candidate folders, most specific to most general.
fn local_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            // 2) Release bundle: `../assets/ffmpeg/` shipped by Tauri, laid
            //    under `<exe>/_up_/assets/ffmpeg/` (`_up_` rule of resources).
            dirs.push(exe_dir.join("_up_").join("assets").join("ffmpeg"));
            // 3) Dev: walk up from the executable to the repo root,
            //    looking for `assets/ffmpeg` at each level.
            let mut cur: Option<&Path> = Some(exe_dir);
            while let Some(d) = cur {
                dirs.push(d.join("assets").join("ffmpeg"));
                cur = d.parent();
            }
        }
    }
    dirs
}

fn run(cmd: &mut Command) -> Result<String, String> {
    match cmd.output() {
        Ok(out) if out.status.success() => {
            Ok(String::from_utf8_lossy(&out.stdout).into_owned())
        }
        Ok(out) => {
            // `-v quiet`: a failure with no detail (e.g. probing a non-media)
            // leaves `stderr` empty — we don't end on "failed: ".
            let stderr_str = String::from_utf8_lossy(&out.stderr);
            let stderr = stderr_str.trim();
            Err(if stderr.is_empty() {
                format!(
                    "{} a échoué (aucun message).",
                    cmd.get_program().to_string_lossy()
                )
            } else {
                format!(
                    "{} a échoué : {}",
                    cmd.get_program().to_string_lossy(),
                    stderr
                )
            })
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(
            "FFmpeg introuvable : posez les binaires embarqués sous \
             assets/ffmpeg/ (ou installez-le sur le PATH)."
                .into(),
        ),
        Err(e) => Err(e.to_string()),
    }
}

/// Media probe: format, duration, presence of video/audio tracks.
pub fn probe(path: &str) -> Result<MediaInfo, String> {
    let mut cmd = Command::new(resolve("ffprobe"));
    cmd.args(["-v", "quiet", "-print_format", "json", "-show_format", "-show_streams"]);
    cmd.arg(path);
    let out = run(&mut cmd)?;

    let v: serde_json::Value = serde_json::from_str(&out)
        .map_err(|e| format!("ffprobe : réponse illisible ({e})"))?;
    let format = v["format"]["format_name"]
        .as_str()
        .unwrap_or("inconnu")
        .to_string();
    let duration_secs = v["format"]["duration"]
        .as_str()
        .and_then(|d| d.parse::<f64>().ok())
        .unwrap_or(0.0);

    let mut has_video = false;
    let mut has_audio = false;
    if let Some(streams) = v["streams"].as_array() {
        for s in streams {
            match s.get("codec_type").and_then(|t| t.as_str()) {
                Some("video") => has_video = true,
                Some("audio") => has_audio = true,
                _ => {}
            }
        }
    }

    Ok(MediaInfo {
        path: path.to_string(),
        duration_secs,
        has_video,
        has_audio,
        format,
    })
}

/// Converts the media — or a **section** `[start, end]` of the source file
/// (F14, section work) — to WAV PCM 16 kHz mono, the native format of
/// whisper.cpp.
///
/// `start`/`end`: **absolute** bounds in the source file (seconds).
/// `start = 0` and `end` = total duration = whole file. The conversion only
/// produces the section (not the rest of the file): that is what the ASR
/// transcribes, so the timestamps it emits are therefore relative to the
/// section (0-based) — the pipeline shifts them by `start` (see `pipeline`).
pub fn to_wav_16k(input: &Path, output: &Path, start: f64, end: f64) -> Result<(), String> {
    let mut cmd = Command::new(resolve("ffmpeg"));
    cmd.args(["-hide_banner", "-nostdin"]);
    // Input seek: positions the read at `start` (fast, precise for audio)
    // without decoding the part before the section.
    if start > 0.0 {
        cmd.args(["-ss", &format!("{start:.3}")]);
    }
    cmd.args(["-i"]);
    cmd.arg(input);
    // Section duration: bounds the WAV production to `[start, end]`.
    let dur = (end - start).max(0.0);
    if dur > 0.0 {
        cmd.args(["-t", &format!("{dur:.3}")]);
    }
    cmd.args(["-ac", "1", "-ar", "16000", "-c:a", "pcm_s16le", "-y"]);
    cmd.arg(output);
    run(&mut cmd)?;
    Ok(())
}
