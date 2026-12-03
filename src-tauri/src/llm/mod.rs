//! LLM — résumé structuré (llama.cpp b10884, ADR-003).
//!
//! Le moteur tourne dans le **processus dédié** `tldl-llm`
//! (`src/tldl_llm_bin.rs`) : le ggml de whisper.cpp et celui de llama.cpp
//! ne peuvent pas cohabiter dans un même binaire (mêmes symboles C
//! `ggml_*`, ABIs différentes). `summarize` lance le binaire, relaie la
//! progression token par token (stderr) et rapporte le Markdown.

use crate::asr::Transcription;
use std::io::{BufRead, Read};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone)]
pub struct LlmConfig {
    /// Identifiant du modèle : catalogue local (llama.cpp) si `provider`
    /// est `None`, **identifiant côté provider** si F17 actif.
    pub model: String,
    /// Résumé déterministe : 0.3 par défaut (cf. docs/models.md)
    pub temperature: f32,
    pub max_tokens: u32,
    /// F17 : provider LLM distant (OpenAI-compatible) — `None` = LLM local
    /// (llama.cpp) par défaut. Opt-in « à ses risques » (réseau).
    pub provider: Option<crate::config::LlmProvider>,
}

impl Default for LlmConfig {
    fn default() -> Self {
        Self {
            model: "qwen25-7b-q4".into(),
            temperature: 0.3,
            max_tokens: 1024,
            provider: None,
        }
    }
}

/// F20 : la langue (auto / fr / en) pilote le **prompt de résumé** — les
/// instructions, les sections et la langue de sortie. Le prompt est écrit
/// dans la langue cible (pas de mélange FR/EN) pour un résumé homogène :
/// - `auto` : prompt FR, résumé « dans la langue de la transcription » ;
/// - `fr` : prompt FR, résumé en français ;
/// - `en` : prompt EN, résumé en anglais.
struct Prompts {
    /// Intro « avec les intervenants » (F9).
    speakers_intro: &'static str,
    /// Intro texte intégral (pas de diarisation).
    plain_intro: &'static str,
    /// Intervenant·te non identifiée (F9).
    speaker_unknown: &'static str,
    /// Rôle de l'assistant.
    role: &'static str,
    /// « Produis un résumé en Markdown avec exactement ces sections : ».
    produce_intro: &'static str,
    /// Les 4 sections + hints (Synthèse / Points clés / Décisions / Actions).
    sections: &'static str,
    /// Orientation contexte (F15) — remplace le format par défaut.
    context_intro: &'static str,
}

const FR_PROMPTS: Prompts = Prompts {
    speakers_intro: "Voici la transcription d'une rencontre, segment par segment, avec l'intervenante qui parle :\n\n",
    plain_intro: "Voici la transcription horodatée d'une rencontre :\n\n",
    speaker_unknown: "Intervenant·te non identifiée",
    role: "Tu es un assistant de synthèse de rencontre.\n",
    produce_intro: "Produis un résumé en Markdown avec exactement ces sections :\n",
    sections: "## Synthèse\n(un paragraphe, 3 à 5 phrases)\n## Points clés\n(puces)\n## Décisions\n(puces ; « aucune » si rien)\n## Actions à venir\n(puces : qui · quoi · échéance si mentionnée ; « aucune » si rien)",
    context_intro: "Résume la transcription en suivant strictement ces instructions :\n\n",
};

const EN_PROMPTS: Prompts = Prompts {
    speakers_intro: "Here is the transcription of a meeting, segment by segment, with the speaker:\n\n",
    plain_intro: "Here is the timestamped transcription of a meeting:\n\n",
    speaker_unknown: "Unidentified speaker",
    role: "You are a meeting synthesis assistant.\n",
    produce_intro: "Produce a summary in Markdown with exactly these sections:\n",
    sections: "## Summary\n(one paragraph, 3 to 5 sentences)\n## Key points\n(bullet points)\n## Decisions\n(bullet points; \"none\" if none)\n## Upcoming actions\n(bullet points: who · what · deadline if mentioned; \"none\" if none)",
    context_intro: "Summarize the transcription following strictly these instructions:\n\n",
};

/// Règles de fin du prompt — la **langue de sortie** du résumé (F20).
/// `auto` (et code inconnu) : le résumé reste dans la langue de la
/// transcription ; `fr` / `en` : le résumé est produit dans cette langue.
fn rules(language: &str) -> &'static str {
    match language {
        "fr" => "Règles : produis le résumé en français, n'invente rien ; si tu doutes, dis-le explicitement. Produis directement le résumé, sans préambule ni reformulation des règles.",
        "en" => "Rules: produce the summary in English, invent nothing; if in doubt, say so explicitly. Produce the summary directly, without preamble or restating the rules.",
        _ => "Règles : reste dans la langue de la transcription, n'invente rien ; si tu doutes, dis-le explicitement. Produis directement le résumé, sans préambule ni reformulation des règles.",
    }
}

/// Prompt de résumé — docs/architecture.md §5.1 — avec contexte de prompt
/// utilisateur (F15) et langue cible (F20).
///
/// - `context` vide : format « rencontre » par défaut (Synthèse / Points
///   clés / Décisions / Actions à venir).
/// - `context` non vide : le contexte **oriente le résumé** — il *remplace*
///   le format par défaut et devient l'instruction de synthèse (ex. « résume
///   en 10 phrases »). La transcription reste fidèle ; seul le résumé est
///   dirigé, jamais la transcription.
/// - `language` : auto / fr / en — pilote les instructions, les sections et
///   la langue de sortie (F20).
pub fn build_prompt(transcription: &Transcription, context: &str, language: &str) -> String {
    let p: &'static Prompts = if language == "en" { &EN_PROMPTS } else { &FR_PROMPTS };
    let mut s = String::new();
    // F9 : si la diarisation a tourné, la transcription passe **avec les
    // intervenants** (segment par segment) — qui a dit quoi (décisions et
    // actions à venir attribuées) ; sinon le texte intégral, comme avant.
    if has_speakers(transcription) {
        s.push_str(p.speakers_intro);
        for seg in &transcription.segments {
            let sp = seg
                .speaker
                .clone()
                .unwrap_or_else(|| p.speaker_unknown.to_string());
            s.push_str(&format!(
                "[{}–{}] {}: {}\n",
                fmt_ts(seg.start),
                fmt_ts(seg.end),
                sp,
                seg.text
            ));
        }
        s.push('\n');
    } else {
        s.push_str(p.plain_intro);
        s.push_str(&transcription.text);
        s.push_str("\n\n");
    }
    let ctx = context.trim();
    if ctx.is_empty() {
        s.push_str(p.role);
        s.push_str(p.produce_intro);
        s.push_str(p.sections);
        s.push('\n');
    } else {
        s.push_str(p.context_intro);
        s.push_str(ctx);
        s.push_str("\n");
    }
    s.push_str(rules(language));
    s
}

/// F9 : la transcription porte des intervenants (diarisation) — le prompt
/// doit alors les transmettre segment par segment.
fn has_speakers(t: &Transcription) -> bool {
    t.segments.iter().any(|s| s.speaker.is_some())
}

/// Horodatage compact `m:ss` (secondes tronquées) pour le prompt.
fn fmt_ts(t: f64) -> String {
    let t = t.max(0.0) as u64;
    format!("{}:{:02}", t / 60, t % 60)
}

/// Dictionnaire de mots de liaison FR/EN (heuristic de détection de boucle).
///
/// Le token est un run alphanumérique (les apostrophes/ponctuations coupent) ;
/// on retire ce qui reste de « bruit » pour ne comparer que le *contenu*
/// (les faits), pas la grammaire.
fn stop_words() -> std::collections::HashSet<&'static str> {
    [
        "le", "la", "les", "l", "d", "de", "des", "du", "un", "une", "et", "ou",
        "mais", "donc", "or", "ni", "car", "que", "qui", "quoi", "dont", "dans",
        "pour", "par", "sur", "sous", "avec", "sans", "chez", "vers", "comme",
        "quand", "comment", "pourquoi", "o", "ainsi", "alors", "a", "as", "est",
        "sont", "etre", "avoir", "fait", "faire", "peut", "peux", "peu", "plus",
        "moins", "aussi", "tres", "bien", "mal", "tout", "toute", "tous", "toutes",
        "même", "memes", "aucun", "aucune", "autre", "autres", "certain", "certains",
        "certaine", "certaines", "ce", "cette", "ces", "ca", "cela", "celui", "ceux",
        "celles", "ceci", "lui", "eux", "elles", "ils", "on", "je", "tu", "il",
        "elle", "nous", "vous", "moi", "toi", "soi", "se", "te", "me", "y", "en",
        "ne", "mon", "ta", "son", "sa", "ses", "notre", "votre", "leurs", "leur",
        "nos", "vos", "mes", "tes", "the", "an", "so", "if", "in", "at", "to",
        "of", "for", "with", "into", "onto", "from", "by", "is", "are", "was",
        "were", "be", "been", "being", "have", "has", "had", "having", "do",
        "does", "did", "will", "would", "can", "could", "should", "may", "might",
        "must", "this", "that", "these", "those", "it", "its", "he", "she",
        "they", "we", "you", "my", "your", "our", "his", "her", "their", "us",
        "them", "who", "whom", "what", "which", "when", "where", "why", "how",
        "not", "no", "also", "than", "too", "very", "just", "only", "both",
        "each", "every", "some", "any", "such", "same", "about", "after",
        "before", "between", "through", "during", "again", "further", "once",
        "here", "there", "up", "down", "out", "off", "over", "under", "new",
        "old", "first", "second", "third", "next", "last", "more", "most",
        "other", "another", "many", "much", "few", "less", "least",
    ]
    .iter()
    .copied()
    .collect()
}

/// Mots de contenu d'un fragment : runs alphanumériques (≥ 2), minuscules,
/// mots de liaison retirés. Alimente la détection de boucle (paraphrase).
fn content_words(s: &str) -> std::collections::HashSet<String> {
    let stop = stop_words();
    let mut set = std::collections::HashSet::new();
    let mut cur = String::new();
    for ch in s.chars() {
        if ch.is_alphanumeric() {
            let mut lc = ch.to_lowercase();
            if let Some(f) = lc.next() {
                cur.push(f);
            }
        } else {
            if cur.chars().count() >= 2 && !stop.contains(cur.as_str()) {
                set.insert(cur.clone());
            }
            cur.clear();
        }
    }
    if cur.chars().count() >= 2 && !stop.contains(cur.as_str()) {
        set.insert(cur);
    }
    set
}

/// Similarité de Jaccard (|∩| / |∪|) entre deux ensembles de mots.
fn jaccard(a: &std::collections::HashSet<String>, b: &std::collections::HashSet<String>) -> f64 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let inter = a.intersection(b).count() as f64;
    let union = a.union(b).count() as f64;
    inter / union
}

/// Découpe un texte en paragraphes (blocs de lignes non vides, séparés par
/// ≥ 1 ligne vide) — la structure que prend le résumé quand il dégénère.
fn paragraphs(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut cur: Vec<String> = Vec::new();
    for line in text.lines() {
        if line.trim().is_empty() {
            if !cur.is_empty() {
                out.push(cur.join("\n"));
                cur.clear();
            }
        } else {
            cur.push(line.to_string());
        }
    }
    if !cur.is_empty() {
        out.push(cur.join("\n"));
    }
    out
}

/// Coupe une **boucle de répétition** du modèle (le résumé re-récité, en le
/// *paraphrasant*, jusqu'à `max_tokens` sans EOS).
///
/// Même avec le chat template (appliqué côté shim C, cf. `engine.rs`),
/// sur certaines entrées le modèle re-synthétise le même contenu au lieu
/// d'émettre l'EOS. La pénalité de
/// répétition du sampling (cf. `engine.rs` / shim C) est *tokenique* : elle
/// casse une boucle de répétition *mot à mot*, pas une boucle **paraphrasée**
/// (les tokens diffèrent à chaque cycle). On détecte donc la boucle **après**
/// génération, sur la structure du texte : le résumé dégénéré se dépose en
/// paragraphes (lignes vides) qui **re-restatent la même scène** (les faits —
/// produits, montants, personnes).
///
/// Signal : un paragraphe « paraphrase » un antérieur si leur similarité de
/// *mots de contenu* (Jaccard, mots de liaison retirés) est ≥ 0.4 — une
/// reformulation d'une même scène se reconnaise malgré la paraphrase, alors
/// que des sections distinctes d'un résumé sain (Synthèse / Points clés / …)
/// ne se ressemblent pas. On ne tronque que si la répétition est **soutenue**
/// (≥ 2 paragraphes qui paraphrasent, et ≥ la moitié de l'ensemble) : c'est ce
/// qui distingue une boucle d'un résumé multi-sections honnête. La coupe est
/// posée au 1er paragraphe qui paraphrase — le préfixe conservé est le résumé
/// propre. Ne se déclenche qu'à ≥ 3 paragraphes. Retourne le texte intact sinon.
fn truncate_repetition(text: &str) -> String {
    let paras = paragraphs(text);
    let n = paras.len();
    if n < 3 {
        return text.to_string();
    }
    let sigs: Vec<std::collections::HashSet<String>> = paras.iter().map(|p| content_words(p)).collect();
    let mut hit = 0usize;
    let mut first_dup_at = None;
    for j in 1..n {
        if sigs[j].len() < 10 {
            continue; // paragraphe trop court pour être un résumé.
        }
        let best = (0..j).fold(0.0f64, |m, i| m.max(jaccard(&sigs[i], &sigs[j])));
        if best >= 0.4 {
            hit += 1;
            if first_dup_at.is_none() {
                first_dup_at = Some(j);
            }
        }
    }
    if let Some(at) = first_dup_at {
        if hit >= 2 && hit as f64 / n as f64 >= 0.5 {
            return paras[..at].join("\n\n");
        }
    }
    text.to_string()
}

/// Binaire `tldl-llm` : à côté de l'exécutable courant, ou `TLDL_LLM_BIN`.
pub fn llm_bin() -> PathBuf {
    if let Ok(p) = std::env::var("TLDL_LLM_BIN") {
        if !p.trim().is_empty() {
            return PathBuf::from(p.trim());
        }
    }
    let name = format!("tldl-llm{}", std::env::consts::EXE_SUFFIX);
    std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|d| d.join(&name)))
        .unwrap_or_else(|| PathBuf::from(name))
}

/// Produit le résumé Markdown d'une transcription.
///
/// - `context` : contexte de prompt utilisateur (F15), vide = défaut.
/// - `cfg.provider` : F17 — `Some` = provider distant (OpenAI-compatible),
///   `None` = LLM local (llama.cpp).
/// - `n_gpu_layers` : offload GPU (F10) ; `-1` = GPU, `0` = CPU (local seul).
/// - `language` : auto / fr / en — pilote le prompt de résumé (F20).
/// - `progress` : (tokens produits, max tokens).
pub fn summarize(
    transcription: &Transcription,
    cfg: &LlmConfig,
    context: &str,
    language: &str,
    n_gpu_layers: i32,
    progress: &mut dyn FnMut(u32, u32),
) -> Result<String, String> {
    let prompt = build_prompt(transcription, context, language);
    let text = match &cfg.provider {
        // F17 : provider distant — le prompt sort de la machine (opt-in,
        // « à ses risques »).
        Some(p) => summarize_remote(
            p,
            &prompt,
            cfg.temperature,
            cfg.max_tokens,
            progress,
        ),
        // LLM local (llama.cpp) — valeur par défaut (100 % local).
        None => summarize_local(
            &cfg.model,
            &prompt,
            cfg.temperature,
            cfg.max_tokens,
            n_gpu_layers,
            progress,
        ),
    }?;
    // Boucle de répétition du modèle (paraphrase du même résumé, sans EOS) :
    // on tronque à la 1re occurrence — le 1er paragraphe est le résumé
    // propre. S'applique aussi à la sortie du provider distant.
    Ok(truncate_repetition(&text))
}

/// Résumé **local** (llama.cpp) : le binaire dédié `tldl-llm` charge le GGUF
/// et produit le Markdown. `model` = id du catalogue (fichier `models/`).
fn summarize_local(
    model: &str,
    prompt: &str,
    temperature: f32,
    max_tokens: u32,
    n_gpu_layers: i32,
    progress: &mut dyn FnMut(u32, u32),
) -> Result<String, String> {
    let model_file = crate::models::model_path(crate::models::ModelKind::Llm, model);
    if !model_file.exists() {
        return Err(format!(
            "modèle LLM introuvable : {} — téléchargez-le ou déposez le \
             GGUF dans models/",
            model_file.display()
        ));
    }

    // Le prompt peut être long : il passe par un fichier, pas par argv.
    let id = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let prompt_file = std::env::temp_dir().join(format!("tldl-llm-prompt-{id}.txt"));
    std::fs::write(&prompt_file, prompt).map_err(|e| e.to_string())?;

    let bin = llm_bin();
    let mut child = match Command::new(&bin)
        .arg(&model_file)
        .arg(&prompt_file)
        .arg(max_tokens.to_string())
        .arg(format!("{:.3}", temperature))
        .arg(n_gpu_layers.to_string())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => {
            let _ = std::fs::remove_file(&prompt_file);
            return Err(format!(
                "démarrage du processus LLM impossible ({}): {e}",
                bin.display()
            ));
        }
    };

    let mut stdout = child.stdout.take().expect("stdout pipé");
    let stderr = child.stderr.take().expect("stderr pipé");

    // Progression : un thread draine le stderr du processus enfant
    // (1 ligne/token) et relaie vers `progress`.
    let (tx, rx) = mpsc::channel::<(u32, u32)>();
    let err_thread = std::thread::spawn(move || {
        let mut lines: Vec<String> = Vec::new();
        for line in std::io::BufReader::new(stderr).lines() {
            match line {
                Ok(l) => {
                    if let Some(rest) = l.strip_prefix("tldl-progress ") {
                        let mut it = rest.split_ascii_whitespace();
                        if let (Some(n), Some(max)) = (
                            it.next().and_then(|s| s.parse::<u32>().ok()),
                            it.next().and_then(|s| s.parse::<u32>().ok()),
                        ) {
                            let _ = tx.send((n, max));
                        }
                    } else if !l.trim().is_empty() {
                        lines.push(l);
                    }
                }
                Err(_) => {}
            }
        }
        lines
    });

    // Le status arrive quand le processus sort ; le stdout se lit ensuite
    // (pipe à EOF, lecteur unique).
    let (res_tx, res_rx) = mpsc::channel::<Result<std::process::ExitStatus, String>>();
    // Le status passe par le canal — pas besoin de `join` du thread.
    let _worker = std::thread::spawn(move || {
        let r = child.wait().map_err(|e| e.to_string());
        let _ = res_tx.send(r);
    });

    // Boucle de polling (même schéma qu'`asr::transcribe`) : relai de la
    // progression + attente du status.
    let status = loop {
        match rx.try_recv() {
            Ok((n, max)) => progress(n, max),
            Err(mpsc::TryRecvError::Empty) => match res_rx.try_recv() {
                Ok(st) => break st,
                Err(mpsc::TryRecvError::Empty) => {
                    std::thread::sleep(Duration::from_millis(50));
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    break res_rx.recv().map_err(|e| e.to_string())?;
                }
            },
            Err(mpsc::TryRecvError::Disconnected) => {
                break res_rx.recv().map_err(|e| e.to_string())?;
            }
        }
    };
    let status: std::process::ExitStatus = match status {
        Ok(s) => s,
        Err(e) => return Err(e),
    };

    // Le thread ne peut que lire des pipes : pas de panique attendu, mais
    // on garde la main (join() -> Result).
    let err_lines: Vec<String> = err_thread.join().unwrap_or_default();
    let _ = std::fs::remove_file(&prompt_file);

    if !status.success() {
        let tail = err_lines
            .iter()
            .rev()
            .find(|l| !l.trim().is_empty())
            .cloned()
            .unwrap_or_else(|| "aucun message".into());
        return Err(format!("le processus LLM a échoué : {tail}"));
    }

    let mut text = String::new();
    stdout
        .read_to_string(&mut text)
        .map_err(|e| e.to_string())?;
    let text = text.trim_end().to_string();
    if text.trim().is_empty() {
        return Err("résumé vide produit par le modèle".into());
    }
    Ok(text)
}

/// F17 : résumé via **provider distant** (OpenAI-compatible).
///
/// `POST {base_url}/chat/completions` avec le prompt en message unique
/// (`role: user`) — la forme commune à Ollama (`/v1`), llama-server, vLLM,
/// LM Studio et la plupart des API web. Pas de streaming en v1 : la
/// progression saute de 0 à `max_tokens` (le provider ne débite pas token
/// par token). Le **même** prompt que le LLM local (`build_prompt`) — le
/// format « rencontre » / le contexte F15 et les intervenants F9 sont
/// transmis tels quels.
fn summarize_remote(
    provider: &crate::config::LlmProvider,
    prompt: &str,
    temperature: f32,
    max_tokens: u32,
    progress: &mut dyn FnMut(u32, u32),
) -> Result<String, String> {
    progress(0, max_tokens);
    let base = provider.base_url.trim();
    if base.is_empty() {
        return Err("provider LLM : URL de base vide — configurez le mode avancé".into());
    }
    let url = format!("{}/chat/completions", base.trim_end_matches('/'));
    let body = serde_json::json!({
        "model": provider.model,
        "messages": [{ "role": "user", "content": prompt }],
        "temperature": temperature,
        "max_tokens": max_tokens,
        "stream": false,
    });
    let body_str = serde_json::to_string(&body).expect("corps de requête");
    let mut req = reqwest::blocking::Client::new()
        .post(&url)
        .header(reqwest::header::CONTENT_TYPE, "application/json")
        .body(body_str);
    if !provider.api_key.trim().is_empty() {
        req = req.header("Authorization", format!("Bearer {}", provider.api_key));
    }
    let resp = req.send().map_err(|e| format!("provider LLM : {e}"))?;
    let status = resp.status();
    let raw = resp
        .text()
        .map_err(|e| format!("provider LLM : lecture de la réponse : {e}"))?;
    if !status.is_success() {
        let tail: String = raw.chars().take(400).collect();
        return Err(format!(
            "provider LLM : HTTP {} — {}",
            status.as_u16(),
            tail
        ));
    }
    let v: serde_json::Value =
        serde_json::from_str(&raw).map_err(|e| format!("provider LLM : réponse illisible ({e})"))?;
    // `as_str` (pas `to_string`, qui rendrait la forme JSON *avec guillemets*) ;
    // `content: null` (ex. réponse outil d'un provider) = résumé vide.
    let content = match v["choices"][0]["message"]["content"].as_str() {
        Some(c) => c,
        None => {
            return Err("provider LLM : réponse sans contenu (content manquant ou nul)".into())
        }
    };
    if content.trim().is_empty() {
        return Err("provider LLM : résumé vide".into());
    }
    progress(max_tokens, max_tokens);
    Ok(content.to_string())
}

#[cfg(test)]
mod tests {
    use super::{build_prompt, truncate_repetition};
    use crate::asr::Transcription;

    fn tr() -> Transcription {
        Transcription {
            text: "Bonjour. On a discuté du planning et de la suite.".into(),
            segments: Vec::new(),
            language: "fr".into(),
        }
    }

    // F15 : contexte vide = format « rencontre » par défaut.
    #[test]
    fn default_context_uses_structured_format() {
        let p = build_prompt(&tr(), "", "auto");
        assert!(p.contains("## Synthèse"));
        assert!(p.contains("## Points clés"));
        assert!(p.contains("## Décisions"));
        assert!(p.contains("## Actions à venir"));
        // Pas d'orientation (aucun contexte fourni).
        assert!(!p.contains("suivant strictement ces instructions"));
    }

    // F9 : la transcription AVEC intervenants passe dans le prompt, segment
    // par segment — le LLM sait qui a dit quoi (attributions).
    #[test]
    fn speakers_reach_the_prompt() {
        let mut t = tr();
        t.segments = vec![
            crate::asr::Segment {
                start: 0.0,
                end: 12.0,
                text: "Bonjour, on s'arrange.".into(),
                speaker: Some("Intervenante 1".into()),
            },
            crate::asr::Segment {
                start: 12.0,
                end: 20.5,
                text: "Parfait.".into(),
                speaker: Some("Intervenante 2".into()),
            },
        ];
        let p = build_prompt(&t, "", "auto");
        assert!(p.contains("Intervenante 1: Bonjour, on s'arrange."));
        assert!(p.contains("Intervenante 2: Parfait."));
        assert!(p.contains("[0:00–0:12]"));
        // Le format « rencontre » reste dirigé (le contexte n'est pas modifié).
        assert!(p.contains("## Synthèse"));
        // Le texte intégral brut n'est pas utilisé quand les intervenants le sont.
        assert!(!p.contains("transcription horodatée d'une rencontre"));
    }

    // F9 : sans diarisation (pas de `speaker`), le prompt reste le texte
    // intégral — aucun « Intervenante » ne s'invente.
    #[test]
    fn no_speakers_keeps_plain_text() {
        let p = build_prompt(&tr(), "", "auto");
        assert!(!p.contains("Intervenante"));
        assert!(p.contains("transcription horodatée d'une rencontre"));
    }

    // F15 : un contexte ORIENTE le résumé — il remplace le format par défaut.
    #[test]
    fn context_orients_the_summary() {
        let p = build_prompt(&tr(), "Résume en 10 phrases maximum.", "auto");
        // L'instruction de l'utilisateur est présente…
        assert!(p.contains("Résume en 10 phrases maximum."));
        assert!(p.contains("suivant strictement ces instructions"));
        // …et le format structuré par défaut est *retiré* (le contexte prévaut).
        assert!(!p.contains("## Synthèse"));
        assert!(!p.contains("## Points clés"));
        assert!(!p.contains("## Décisions"));
        assert!(!p.contains("## Actions à venir"));
        // La transcription reste bien dans le prompt (jamais modifiée).
        assert!(p.contains("On a discuté du planning et de la suite."));
    }

    // F20 : `fr` — prompt FR, résumé en français.
    #[test]
    fn language_fr_is_french_prompt() {
        let p = build_prompt(&tr(), "", "fr");
        assert!(p.contains("## Synthèse"));
        assert!(p.contains("produis le résumé en français"));
        assert!(!p.contains("## Summary"));
    }

    // F20 : `en` — prompt **entièrement** EN (pas de mélange FR/EN), résumé en
    // anglais.
    #[test]
    fn language_en_is_english_prompt() {
        let p = build_prompt(&tr(), "", "en");
        assert!(p.contains("## Summary"));
        assert!(p.contains("## Key points"));
        assert!(p.contains("## Decisions"));
        assert!(p.contains("## Upcoming actions"));
        assert!(p.contains("produce the summary in English"));
        assert!(!p.contains("Tu es un assistant"));
        assert!(!p.contains("Règles"));
    }

    // F20 : `auto` (et code inconnu) — comportement d'origine : prompt FR,
    // résumé dans la langue de la transcription.
    #[test]
    fn language_auto_keeps_transcription_language_rule() {
        for lang in ["auto", ""] {
            let p = build_prompt(&tr(), "", lang);
            assert!(p.contains("## Synthèse"));
            assert!(p.contains("reste dans la langue de la transcription"));
        }
    }

    // F20 : contexte (F15) + `en` — l'orientation est en EN aussi.
    #[test]
    fn language_en_with_context() {
        let p = build_prompt(&tr(), "Summarize in at most 10 sentences.", "en");
        assert!(p.contains("Summarize in at most 10 sentences."));
        assert!(p.contains("following strictly these instructions"));
        assert!(!p.contains("## Summary"));
    }

    // Boucle de répétition (cas réel « résumé en 10 phrases ») : le modèle
    // re-récite le même résumé — à l'identique (tokens) ou *paraphrasé* —
    // jusqu'à `max_tokens` sans EOS. On tronque au 1er bloc, toujours le
    // résumé propre.
    const BLOCK_A: &str = "Un homme demande à commander des produits dans un \
                           établissement. Il commande trois croissants au beurre, un \
                           pain au raisin et un pain au chocolat. Il souhaite également \
                           une tarte aux fraises. Le serveur lui indique que la commande \
                           est pour six personnes et lui facture 25,50 euros. L'homme \
                           remercie le serveur et part.";
    const BLOCK_A2: &str = "Un homme entre dans un établissement et commande trois \
                            croissants au beurre, un pain au raisin et un pain au \
                            chocolat. Il souhaite également une tarte aux fraises. Le \
                            serveur lui facture 25,50 euros pour six personnes. L'homme \
                            remercie le serveur et part.";

    // Boucle pure (bloc identique re-récité) : un seul bloc doit rester.
    #[test]
    fn cuts_pure_repetition_loop() {
        let looped = format!("{} \n\n{} \n\n{}", BLOCK_A, BLOCK_A, BLOCK_A);
        let out = truncate_repetition(&looped);
        let nparas = out.split("\n\n").filter(|p| !p.trim().is_empty()).count();
        assert_eq!(nparas, 1, "doit ne rester qu'un seul bloc : {out}");
        assert!(out.contains("Un homme demande à commander"));
    }

    // Boucle paraphrasée (bloc reformulé) : la similarité des *mots de
    // contenu* doit la saisir malgré la paraphrase.
    #[test]
    fn cuts_paraphrase_repetition_loop() {
        let looped = format!("{} \n\n{} \n\n{} \n\n{} \n\n{}", BLOCK_A, BLOCK_A2, BLOCK_A, BLOCK_A2, BLOCK_A);
        let out = truncate_repetition(&looped);
        let nparas = out.split("\n\n").filter(|p| !p.trim().is_empty()).count();
        assert_eq!(nparas, 1, "doit ne rester qu'un seul bloc : {out}");
        assert!(out.contains("Un homme demande à commander"));
        assert!(!out.contains("Un homme entre dans"));
    }

    // Boucle avec auto-commentaire (cas réel GPU du 19/11 : A B A B A…) :
    // le 1er bloc est conservé, les reformulations jetées.
    #[test]
    fn cuts_loop_with_self_comment() {
        let a = "Un homme achète des produits dans une boulangerie. Il demande trois \
                croissants au beurre, un pain au raisin et un pain au chocolat. Il \
                choisit ensuite une tarte aux fraises. Le montant total est de 25,50 \
                euros pour six personnes. Il remercie la personne qui lui a servi. La \
                conversation se termine par une bonne journée pour tous.";
        let b = "Il y a eu une légère inexactitude dans le résumé initial. L'homme a \
                 demandé un pain au chocolat, non un pain aux noisettes. Le reste est \
                 correct.";
        let a2 = "Le client demande trois croissants au beurre, un pain au raisin, un \
                  pain au chocolat et une tarte aux fraises pour six personnes. Il paie \
                  25,50 euros et quitte le boulanger.";
        let a3 = "Le client achète trois croissants au beurre, un pain au raisin, un \
                  pain au chocolat et une tarte aux fraises pour six personnes. Il paie \
                  25,50 euros et quitte le boulanger.";
        let looped = format!("{} \n\n{} \n\n{} \n\n{} \n\n{}", a, b, a2, b, a3);
        let out = truncate_repetition(&looped);
        // Le 1er bloc (A) est intact ; les reformulations (a2, a3) sont jetées.
        assert!(out.contains("Un homme achète des produits"));
        assert!(!out.contains("Le client demande"));
        assert!(!out.contains("Le client achète"));
    }

    // Un résumé *sain* multi-paragraphes (sections distinctes) n'est pas
    // touché : pas de répétition soutenue.
    #[test]
    fn leaves_healthy_multisection_summary() {
        let text = "L'équipe a planifié le déploiement du nouveau service pour la fin du \
                   trimestre, en insistant fortement sur la qualité et les délais de \
                   livraison.\n\n\
                   Le déploiement suit un rythme de livraison rigoureux, avec un suivi \
                   des retours clients et des corrections apportées chaque semaine.\n\n\
                   Aucun budget supplémentaire n'est voté pour l'instant, le comité \
                   attend les chiffres de rentabilité avant de trancher.";
        let out = truncate_repetition(&text);
        assert_eq!(out, text, "le résumé sain ne doit pas être modifié");
    }

    // Un résumé court (1-2 paragraphes) n'est jamais modifié.
    #[test]
    fn leaves_short_summary() {
        let one = "Résumé court d'une rencontre simple, sans rien à signaler.";
        assert_eq!(truncate_repetition(one), one);
        let two = format!("{} \n\n Un second paragraphe distinct, sans rien à signaler non plus.", one);
        assert_eq!(truncate_repetition(&two), two);
    }
}
