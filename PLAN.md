# Plan

Réécriture complète en Rust de la version Python (`../ia_vocal`), décidée le 22 décembre 2026.

**Choix** : application gratuite et publique, sous GPL ; Windows, Linux et Android ; français vers anglais ou russe, et retour ; interface Tauri + React ; petit installateur, modèles téléchargés au premier lancement. Les modèles sur carte graphique (voix clonée, voix expressive, TranslateGemma) sont abandonnés.

| Étape | Terminée quand | État |
|---|---|---|
| 1. Cœur | un WAV entre, un WAV traduit sort, aussi bien et aussi vite qu'en Python | fait |
| 2. Ma voix | micro, micro virtuel, push-to-talk | fait sur Linux ; Windows écrit, jamais lancé |
| 3. Écoute | une application ou tout le PC, musique atténuée, une couleur par voix | fait sur Linux ; Windows écrit, jamais lancé |
| 4. Interface | accueil, réglages, préréglages, sous-titres flottants, zone de notification | fait sur Linux ; Windows écrit, jamais lancé |
| 5. Android | conversation face à face, puis sous-titres | face à face marche dans l'émulateur (Android 17) ; jamais lancé sur un vrai téléphone |
| 6. Livraison | installateurs Windows et Linux, APK, licences | AppImage, RPM, deb et installateur Windows construits par la CI, version 0.3.0 publiée (0.3.1 pour Android) sur ia-vocal.dunkan.xyz ; APK construit et signé à la main |

## À faire

- [x] Publier les quatre modèles de traduction (`dist-models/`) dans la version `models-v1` du dépôt (`TRANSLATION_BASE` dans `crates/core/src/registry.rs`).
- [ ] Construire et essayer sur un vrai Windows.
- [ ] Essayer le push-to-talk au clavier sous Linux (groupe `input`).
- [x] Android : capture et lecture du son, écran « face à face ». Android interdit de capter le son des appels d'autres applications.
- [ ] Android : essayer sur un vrai téléphone (vitesse, mémoire, écho du haut-parleur). L'émulateur ne peut pas lancer la version ARM : ONNX Runtime y cherche des cœurs ARM et plante ; seule la version x86_64 y a été essayée.
- [x] Parakeet et Kokoro, republiés sous le même nom les 25 et 26 décembre 2026 (la version 0.1.0 ne peut plus les télécharger), sont copiés dans la version `models-v2` du dépôt.
- [ ] Copier aussi les autres modèles de sherpa-onnx (Nemotron, Canary, Inflect, voix russes, outils), qui peuvent changer de la même façon.
- [ ] Plus tard : modèles maison du mémoire, Cohere Transcribe Nano.
