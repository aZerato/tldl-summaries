/*
 * Minimal C++ shim over whisper.cpp (flat API for Rust) — C++ (not C).
 *
 * Reason for being (API): `whisper_full_params` and `whisper_context_params`
 * are big C structs (nested function pointers, sub-structs, order and
 * alignment dependent on the MSVC implementation). Describing them *by
 * hand* in Rust is a source of silent errors. We fill them in here, C++
 * side, and only expose to Rust a flat API of simple functions
 * (integers, pointers, arrays).
 *
 * Why C++ (and the `try/catch`): whisper.cpp / ggml are C++. An *uncaught*
 * C++ exception (e.g. `std::bad_alloc` on a bad/corrupt model, a GPU device
 * init, or an OOM inside `whisper_full`) that unwinds across this FFI
 * boundary is UB: the Windows SEH finds no valid disposition →
 * `STATUS_INVALID_DISPOSITION` (`0xC000001D`) → the app hard-crashes with
 * *no* message (the event viewer's "cannot access the file / CHKDSK" is
 * WER noise, not a disk problem). This shim is C++ so it can `try/catch`
 * those at the boundary and return a *handled* error (NULL / -1) plus the
 * message (`tldl_whisper_last_error`) instead of crashing.
 *
 * Linkage: the exported functions keep **C** linkage (`extern "C"`) — Rust
 * declares them `extern "C"` too; as plain C++ they would be name-mangled
 * and the link would fail. `whisper.h` / `ggml.h` / `ggml-cpu.h` are
 * C++-safe (their declarations are `extern "C"` guarded), so compiling this
 * as C++ links cleanly against the C++ engines. The C++ runtime is already
 * linked (the `whisper`/`ggml` archives are C++; MSVC auto-links it, the
 * build script emits `stdc++`/`c++` on GNU/Apple).
 *
 * This file is compiled as C++ (the `.cpp`) and linked with the static libs
 * `whisper` + `ggml` produced by CMake (see build.rs).
 *
 * Audio contract: PCM 16-bit signed, 16 kHz, mono (WAV produced by
 * media::to_wav_16k). The s16 → f32 conversion is done here, once,
 * at the call moment.
 */

#include <cstdint>
#include <cstdlib>
#include <cstring>
#include <exception>

#include "whisper.h"

/* Opaque handle: a whisper context + options. */
typedef struct {
    struct whisper_context *ctx;
    int n_threads;
} TldlWhisper;

/*
 * Progress (0..100), global to the process: only one transcription at a
 * time by construction (ASR/LLM never concurrent).
 */
static int g_progress = 0;

/*
 * Last C++ exception caught at the FFI boundary (so the *message* survives
 * to the UI instead of a silent crash). Nul-terminated, fixed cap.
 */
static char g_last_error[1024] = {0};

static void tldl_set_last_error(const char *msg) {
    if (msg == NULL) {
        return;
    }
    strncpy(g_last_error, msg, sizeof(g_last_error) - 1);
    g_last_error[sizeof(g_last_error) - 1] = '\0';
}

/* Clears the last error. A call must not report a *prior* call's message:
 * the Rust side reads it only after a failure, and a *usage-error* path
 * (a NULL init, a -1 transcribe) must yield an EMPTY string — the Rust side
 * then falls back to its own generic message. Called at the start of each
 * guarded function (so an exception sets it, anything else stays empty). */
static void tldl_clear_last_error(void) {
    g_last_error[0] = '\0';
}

static void tldl_progress_cb(struct whisper_context *ctx,
                              struct whisper_state *state,
                              int progress,
                              void *user_data) {
    (void)ctx;
    (void)state;
    (void)user_data;
    if (progress < 0) progress = 0;
    if (progress > 100) progress = 100;
    g_progress = progress;
}

extern "C" {

/*
 * Initializes a whisper context.
 * Returns NULL if the model could not be loaded, or if a C++ exception was
 * caught at the FFI boundary (see `tldl_whisper_last_error`).
 * use_gpu: 0 = CPU, 1 = GPU (CUDA/Vulkan — no effect on a CPU-only build).
 */
TldlWhisper *tldl_whisper_init(const char *model_path, int use_gpu, int n_threads) {
    tldl_clear_last_error();
    TldlWhisper *w = (TldlWhisper *)calloc(1, sizeof(TldlWhisper));
    if (!w) {
        tldl_set_last_error("allocation du handle whisper échouée (OOM)");
        return NULL;
    }
    struct whisper_context_params cp = whisper_context_default_params();
    cp.use_gpu = (use_gpu != 0);
    try {
        w->ctx = whisper_init_from_file_with_params(model_path, cp);
    } catch (const std::exception &e) {
        free(w);
        tldl_set_last_error(e.what());
        return NULL;
    } catch (...) {
        free(w);
        tldl_set_last_error("exception C++ inconnue (whisper init)");
        return NULL;
    }
    if (!w->ctx) {
        free(w);
        return NULL;
    }
    /* 0 (or less) = "no preference": we keep the default value
     * of whisper_full_default_params (min(4, number of cores)). */
    w->n_threads = n_threads;
    return w;
}

void tldl_whisper_free(TldlWhisper *w) {
    if (!w) return;
    if (w->ctx) whisper_free(w->ctx);
    free(w);
}

/* Progress of the transcription in progress (0..100), -1 if none. */
int tldl_whisper_get_progress(void) {
    return g_progress;
}

/*
 * Transcribes `samples` (PCM s16, 16 kHz, mono) of `n_samples` samples.
 * `language`: "auto" (detection) or an ISO code ("fr", "en", ...).
 * Returns the code of `whisper_full` (0 = ok, -1 = usage error, or a C++
 * exception caught at the boundary — see `tldl_whisper_last_error`).
 */
int tldl_whisper_transcribe_s16(TldlWhisper *w,
                                  const int16_t *samples,
                                  int n_samples,
                                  const char *language) {
    tldl_clear_last_error();
    if (!w || !w->ctx || !samples || n_samples <= 0) return -1;

    struct whisper_full_params wp = whisper_full_default_params(WHISPER_SAMPLING_GREEDY);
    if (w->n_threads > 0) {
        wp.n_threads = w->n_threads;
    }
    /*
     * `detect_language=true` does "detect then return" (no transcription)
     * in v1.9.5: we therefore leave it false and pass "auto" as the
     * language — whisper_full detects the language AND transcribes.
     */
    wp.language = (language != NULL && strcmp(language, "auto") != 0) ? language : (const char *)"auto";
    wp.suppress_blank = true;
    wp.print_progress = false;
    wp.print_realtime = false;
    wp.progress_callback = tldl_progress_cb;
    wp.progress_callback_user_data = (void *)0;

    /* whisper_full() only takes f32: local conversion, freed after. */
    float *f = (float *)malloc((size_t)n_samples * sizeof(float));
    if (!f) return -1;
    for (int i = 0; i < n_samples; ++i) {
        f[i] = (float)samples[i] / 32768.0f;
    }

    g_progress = 0;
    int rc;
    try {
        rc = whisper_full(w->ctx, wp, f, n_samples);
    } catch (const std::exception &e) {
        free(f);
        tldl_set_last_error(e.what());
        return -1;
    } catch (...) {
        free(f);
        tldl_set_last_error("exception C++ inconnue (whisper_full)");
        return -1;
    }
    free(f);
    return rc;
}

int tldl_whisper_n_segments(TldlWhisper *w) {
    if (!w || !w->ctx) return -1;
    return whisper_full_n_segments(w->ctx);
}

/* Timestamps of a segment, in hundredths of a second. */
void tldl_whisper_get_segment_time(TldlWhisper *w, int i,
                                    int64_t *t0_cs, int64_t *t1_cs) {
    if (!w || !w->ctx) {
        if (t0_cs) *t0_cs = 0;
        if (t1_cs) *t1_cs = 0;
        return;
    }
    if (t0_cs) *t0_cs = whisper_full_get_segment_t0(w->ctx, i);
    if (t1_cs) *t1_cs = whisper_full_get_segment_t1(w->ctx, i);
}

/*
 * Copies the text of segment `i` into `buf` (terminated by '\0').
 * Returns the length copied (without '\0'), or -1 on error.
 */
int tldl_whisper_get_segment_text(TldlWhisper *w, char *buf, int buf_len) {
    if (!w || !w->ctx || !buf || buf_len <= 0) return -1;
    const char *t = whisper_full_get_segment_text(w->ctx, i);
    if (!t) return -1;
    int len = (int)strlen(t);
    if (len > buf_len - 1) len = buf_len - 1;
    memcpy(buf, t, (size_t)len);
    buf[len] = '\0';
    return len;
}

/*
 * Detected language (ISO code, "fr", "en", ...) copied into `buf`.
 * Returns the length copied (without '\0'), or -1 if unknown.
 */
int tldl_whisper_lang_str(TldlWhisper *w, char *buf, int buf_len) {
    if (!w || !w->ctx || !buf || buf_len <= 0) return -1;
    const char *s = whisper_lang_str(whisper_full_lang_id(w->ctx));
    if (!s) return -1;
    int len = (int)strlen(s);
    if (len > buf_len - 1) len = buf_len - 1;
    memcpy(buf, s, (size_t)len);
    buf[len] = '\0';
    return len;
}

/*
 * Copies the last C++ exception caught at the FFI boundary (or "") into
 * `buf` (nul-terminated). Returns the length copied (without '\0'). The
 * Rust side calls this after a NULL init / a -1 transcribe to surface the
 * message instead of a silent crash.
 */
int tldl_whisper_last_error(char *buf, int buf_len) {
    if (!buf || buf_len <= 0) return 0;
    int len = (int)strlen(g_last_error);
    if (len > buf_len - 1) len = buf_len - 1;
    memcpy(buf, g_last_error, (size_t)len);
    buf[len] = '\0';
    return len;
}

} /* extern "C" */
