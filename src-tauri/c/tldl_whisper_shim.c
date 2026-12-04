/*
 * Minimal C shim over whisper.cpp.
 *
 * Reason for being: `whisper_full_params` and `whisper_context_params` are
 * big C structs (nested function pointers, sub-structs, order and
 * alignment dependent on the MSVC implementation). Describing them *by
 * hand* in Rust is a source of silent errors. We fill them in here, C
 * side, and only expose to Rust a flat API of simple functions
 * (integers, pointers, arrays).
 *
 * This file is compiled as C (the whisper.h API is C-compatible) and
 * linked with the static libs `whisper` + `ggml` produced by CMake
 * (see build.rs).
 *
 * Audio contract: PCM 16-bit signed, 16 kHz, mono (WAV produced by
 * media::to_wav_16k). The s16 → f32 conversion is done here, once,
 * at the call moment.
 */

#include <stdint.h>
#include <stdlib.h>
#include <string.h>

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

/*
 * Initializes a whisper context.
 * Returns NULL if the model could not be loaded.
 * use_gpu: 0 = CPU, 1 = GPU (CUDA — no effect on a CPU-only build).
 */
TldlWhisper *tldl_whisper_init(const char *model_path, int use_gpu, int n_threads) {
    struct whisper_context_params cp = whisper_context_default_params();
    cp.use_gpu = (use_gpu != 0);

    TldlWhisper *w = (TldlWhisper *)calloc(1, sizeof(TldlWhisper));
    if (!w) return NULL;
    w->ctx = whisper_init_from_file_with_params(model_path, cp);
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
 * Returns the code of `whisper_full` (0 = ok, -1 = usage error).
 */
int tldl_whisper_transcribe_s16(TldlWhisper *w,
                                 const int16_t *samples,
                                 int n_samples,
                                 const char *language) {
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
    const int rc = whisper_full(w->ctx, wp, f, n_samples);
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
int tldl_whisper_get_segment_text(TldlWhisper *w, int i, char *buf, int buf_len) {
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
 * Returns the length copied, or -1 if unknown.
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
