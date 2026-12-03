# TL;DL — Documentation du projet

**TL;DL** (Too Long; Didn't Listen) — application **crossplateforme**
(Windows / macOS / Linux) : on lui passe un fichier **audio ou vidéo**
(rencontre, entretien, réunion, podcast…), elle produit la **version
synthétisée** — **transcription** + **résumé structuré** — grâce à des
**modèles IA 100 % locaux** : pas d'Internet, pas de cloud, confidentialité
garantie.

> Ces fichiers sont la **référence vivante** du projet : à chaque décision ou
> fonctionnalité arrêtée, les documents sont mis à jour. Les choix majeurs
> sont tracés en ADR avec un statut.

_Dernière mise à jour : 03/12/2026_

## Index

| Document | Contenu |
|---|---|
| [architecture.md](architecture.md) | Contraintes, stack technique, structure du dépôt, pipeline, décisions (ADR) |
| [features.md](features.md) | Fonctionnalités : MVP + roadmap, critères d'acceptation, statuts |
| [models.md](models.md) | Modèles IA : tailles, quantifications, profils matériels, valeurs par défaut |

## Statuts

| Badge | Sens |
|---|---|
| ✅ | Fait / décidé |
| 🔧 | En cours |
| 📋 | À faire |
| ⏳ | À valider (recommandation posée, pas encore arrêtée) |
| 💡 | Idée (backlog) |

## État du projet

- **Phase** : post-MVP — MVP (F1→F6 + F11) fait ; **F1/F2/F5/F6/F7/F10/
  F13/F14/F15/F16/F19 validés dans l'app**
- **En cours (🔧)** : F3 (FR correct sur 3 profils de débit/bruit — à
  valider, l'audio de bench est EN)
- **Fait (✅) cette itération** : **F12** (bench CPU + GPU — matrice
  5 / 10 / 30 min, models.md §6), **F4** (< 60 s / 10 min **atteint sur
  GPU** : 12,7 s sur RTX 4070 Ti SUPER ; 246,5 s sur CPU — viable mais
  lent), **F9** (diarisation — **gardée, off par défaut** : bench F12,
  les 3 modèles échouent sur les 2 voix du dialogue boulangerie —
  limite modèle/données, models.md §7), **F8** (export)
- **En code (à valider dans l'app)** : **F17** (LLM distant — provider
  OpenAI-compatible, opt-in « à ses risques ») + **F18** (modèle hors
  catalogue via URL) — « Mode avancé » de la page Configuration,
  **F20** (multilingue FR/EN — `config.language` pilote l'interface, le
  bias ASR et le prompt de résumé ; auto → interface FR par défaut)
- **À faire** : F12 — autres modèles ASR (F11 opt-in)
- **Choix arrêtés** : Tauri 2 + Rust · whisper.cpp · **llama.cpp intégré**
  (processus unique, 100 % portable) · FFmpeg embarqué · cible machine
  « Équilibrée » 16 Go
- **MVP** : import média → conversion vidéo→audio → transcription → résumé,
  double-vue (transcription + résumé), page « Configuration »,
  récupération des
  modèles (opt-in)
- **UI** : refonte visuelle du 19/11/2026 — fond sombre quasi inchangé,
  accent orange unique (`src/index.css`)
- **Prochaine étape** : validation dans l'app de F17/F18 (mode avancé)
  et F20 (multilingue) ; build macOS Apple Silicon (C2) **en pause** — le
  code est prêt, la build doit se faire sur un Mac (pas de Mac dispo
  pour l'instant) ; optionnel : autres modèles ASR (F11) pour compléter
  models.md
