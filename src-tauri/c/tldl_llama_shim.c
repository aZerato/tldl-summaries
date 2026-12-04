/* tldl_llama_shim.c — flat C API over llama.cpp (b10884), for Rust.
 *
 * Mirror of the whisper shim: an opaque engine (model + context), a load
 * of the GGUF, and a text generation from a UTF-8 prompt.
 *
 * Optional GPU (C3, F10): `n_gpu_layers` is passed by the caller
 * (-1 = all layers on the GPU, 0 = CPU); no effect if the build
 * enables no GPU backend (cf. build.rs / `TLDL_GPU`).
 */

#include "llama.h"

#include <stdlib.h>
#include <string.h>

typedef struct {
    struct llama_model * model;
    struct llama_context * ctx;
    const struct llama_vocab * vocab;
    int32_t n_ctx;
} TldlLlama;

/* Progress callback: (tokens produced, max); user = opaque pointer. */
typedef int32_t (*TldlLlamaProgress)(int32_t produced, int32_t max, void * user);

static int g_backend_init = 0;

/* Loads a GGUF into `*out`. `n_gpu_layers`: -1 = all layers on
 * the GPU, 0 = CPU (F10). Returns 0, or -1 with `err` filled. */
int tldl_llama_load(const char * path, int32_t n_ctx, int32_t n_gpu_layers,
                    TldlLlama ** out, char * err, int32_t err_len) {
    if (err != NULL) {
        err[0] = '\0';
    }
    if (!g_backend_init) {
        llama_backend_init();
        g_backend_init = 1;
    }

    struct llama_model_params mp = llama_model_default_params();
    mp.n_gpu_layers = n_gpu_layers; /* F10: -1 = GPU (all), 0 = CPU */
    struct llama_model * model = llama_model_load_from_file(path, mp);
    if (model == NULL) {
        if (err != NULL) {
            snprintf(err, (size_t)err_len, "chargement du modèle échoué : %s", path);
        }
        return -1;
    }

    struct llama_context_params cp = llama_context_default_params();
    cp.n_ctx = (uint32_t)n_ctx;
    /* The whole prompt must fit in a single `llama_decode`: a
     * long transcription (e.g. 15 min ≈ 3-4k tokens) overflows the
     * default 512 → `GGML_ASSERT(n_tokens_all <= n_batch)`. The prompt
     * fits in `n_ctx`, so `n_batch = n_ctx` covers the complete case. */
    cp.n_batch = (uint32_t)n_ctx;
    struct llama_context * ctx = llama_init_from_model(model, cp);
    if (ctx == NULL) {
        llama_model_free(model);
        if (err != NULL) {
            snprintf(err, (size_t)err_len, "initialisation du contexte échouée (n_ctx=%d)",
                      n_ctx);
        }
        return -1;
    }

    TldlLlama * e = (TldlLlama *)calloc(1, sizeof(TldlLlama));
    e->model = model;
    e->ctx = ctx;
    e->vocab = llama_model_get_vocab(model);
    e->n_ctx = n_ctx;
    *out = e;
    return 0;
}

void tldl_llama_free(TldlLlama * e) {
    if (e == NULL) {
        return;
    }
    if (e->ctx != NULL) {
        llama_free(e->ctx);
    }
    if (e->model != NULL) {
        llama_model_free(e->model);
    }
    free(e);
}

/* Generates from a UTF-8 prompt (the `user` message); writes the text
 * (without nul) into `out`. Returns the number of bytes written, or -1 on
 * error.
 *
 * Chat template (fix, carry LLM): the message is formatted as a
 * 1-message dialogue (`llama_chat_apply_template`, add_ass) **before
 * tokenization** — the model receives the prompt in its training
 * format. Template: the GGUF's if it has one; otherwise, if the
 * vocabulary knows the token ` im_start` as 1 single token (type
 * ChatML, Qwen2.5 case), the predefined template "chatml" (b10884:
 * predefined list, no Jinja). Otherwise: legacy path (prompt as-is).
 * Buffer: 2× the message (header's reco); if the result overflows:
 * reallocation + re-apply. */
int32_t tldl_llama_generate(TldlLlama * e, const char * prompt, int32_t prompt_len,
                            int32_t max_tokens, float temperature, float top_p,
                            uint32_t seed, float repeat_penalty, int32_t penalty_window,
                             char * out, int32_t out_max,
                            TldlLlamaProgress cb, void * user) {
    if (e == NULL || prompt == NULL || out == NULL) {
        return -1;
    }

    /* Chat template (fix, carry LLM): cf. function doc. */
    const char * tmpl = llama_model_chat_template(e->model, NULL);
    if (tmpl == NULL) {
        /* GGUF without template (Qwen2.5 case): the vocabulary decides.
         * If it knows the token ` im_start` as 1 single token — ChatML
         * type — we apply the predefined template "chatml" (the training
         * format of these models). Otherwise: legacy. */
        llama_token tok;
        int32_t ntok = llama_tokenize(e->vocab, " im_start", 9, &tok, 16, false, true);
        tmpl = (ntok == 1) ? "chatml" : NULL;
    }
    const char * text = prompt;
    int32_t text_len = prompt_len;
    char * formatted = NULL;
    if (tmpl != NULL) {
        struct llama_chat_message msg = { "user", prompt };
        int32_t cap = 2 * prompt_len + 64;
        char * buf = (char *)malloc((size_t)cap);
        if (buf != NULL) {
            int32_t len = llama_chat_apply_template(tmpl, &msg, 1, true, buf, cap);
            if (len > 0 && len <= cap) {
                formatted = buf;
                text = formatted;
                text_len = len;
            } else if (len > cap) {
                char * big = (char *)malloc((size_t)len);
                if (big != NULL) {
                    free(buf);
                    len = llama_chat_apply_template(tmpl, &msg, 1, true, big, len);
                    if (len > 0) {
                        formatted = big;
                        text = formatted;
                        text_len = len;
                    } else {
                        free(big);
                    }
                } else {
                    free(buf);
                }
            } else {
                free(buf); /* template not detected: legacy path */
            }
        }
    }

    /* Tokenization of the formatted prompt (BOS in head if the model demands). */
    int32_t n_max = (text_len > 0 ? text_len : 1) + 16;
    llama_token * tokens = (llama_token *)malloc((size_t)n_max * sizeof(llama_token));
    if (tokens == NULL) {
        free(formatted);
        return -1;
    }
    int32_t n = llama_tokenize(e->vocab, text, text_len, tokens, n_max, false, true);
    if (n < 0) {
        free(tokens);
        return -1;
    }
    if (llama_vocab_get_add_bos(e->vocab)) {
        memmove(&tokens[1], &tokens[0], (size_t)n * sizeof(llama_token));
        tokens[0] = llama_vocab_bos(e->vocab);
        n += 1;
    }

    /* Batch: pre-allocated for the whole prompt, reused 1 token/iteration. */
    struct llama_batch batch = llama_batch_init(n, 0, 1);
    batch.embd = NULL;
    batch.n_tokens = 0;
    for (int32_t i = 0; i < n; i++) {
        batch.token[batch.n_tokens] = tokens[i];
        batch.pos[batch.n_tokens] = (llama_pos)i;
        batch.n_seq_id[batch.n_tokens] = 1;
        batch.seq_id[batch.n_tokens][0] = 0;
        batch.logits[batch.n_tokens] = (i == n - 1) ? 1 : 0;
        batch.n_tokens++;
    }
    int32_t rc = llama_decode(e->ctx, batch);
    if (rc < 0) {
        llama_batch_free(batch);
        free(tokens);
        free(formatted);
        return -1;
    }

    /* Sampling chain: temp -> top_p -> penalties -> dist (fixed seed
     * = reproducible). penalties after top_p: the repetition sweep
     * only operates on the subset of surviving candidates (cf. NOTE
     * in llama.h). freq/present at 0: no penalty over the whole
     * sequence (French function words would be over-penalized). */
    struct llama_sampler * smpl =
        llama_sampler_chain_init(llama_sampler_chain_default_params());
    llama_sampler_chain_add(smpl, llama_sampler_init_temp(temperature));
    llama_sampler_chain_add(smpl, llama_sampler_init_top_p(top_p, 1));
    llama_sampler_chain_add(smpl, llama_sampler_init_penalties(
        (int32_t)llama_vocab_n_tokens(e->vocab), penalty_window, repeat_penalty, 0.0f, 0.0f));
    llama_sampler_chain_add(smpl, llama_sampler_init_dist(seed));

    int32_t n_out = 0;
    int32_t pos = n;
    for (int32_t k = 0; k < max_tokens; k++) {
        llama_token id = llama_sampler_sample(smpl, e->ctx, -1);
        if (llama_vocab_is_eog(e->vocab, id)) {
            break;
        }

        char piece[512];
        int32_t plen = llama_token_to_piece(e->vocab, id, piece, (int32_t)(sizeof piece) - 1,
                                            0, false);
        if (plen > 0) {
            int32_t take = (n_out + plen > out_max) ? (out_max - n_out) : plen;
            if (take > 0) {
                memcpy(out + n_out, piece, (size_t)take);
                n_out += take;
            }
            if (n_out >= out_max) {
                break;
            }
        }

        if (cb != NULL) {
            cb(k + 1, max_tokens, user);
        }

        batch.n_tokens = 1;
        batch.token[0] = id;
        batch.pos[0] = (llama_pos)pos++;
        batch.n_seq_id[0] = 1;
        batch.seq_id[0][0] = 0;
        batch.logits[0] = 1;
        rc = llama_decode(e->ctx, batch);
        if (rc != 0) {
            break;
        }
    }

    llama_sampler_free(smpl);
    llama_batch_free(batch);
    free(tokens);
    free(formatted);
    return n_out;
}
