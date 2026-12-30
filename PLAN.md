# Plan

Réécriture complète en Rust de la version Python (`../ia_vocal`), décidée le 22 décembre 2026.

**Choix** : application gratuite et publique, sous GPL ; Windows, Linux et Android ; français vers anglais, espagnol, allemand, italien, portugais ou russe, et retour ; interface Tauri + React ; petit installateur, modèles téléchargés au premier lancement. Les modèles sur carte graphique (voix clonée, voix expressive, TranslateGemma) sont abandonnés.

| Étape | Terminée quand | État |
|---|---|---|
| 1. Cœur | un WAV entre, un WAV traduit sort, aussi bien et aussi vite qu'en Python | fait |
| 2. Ma voix | micro, micro virtuel, push-to-talk | fait sur Linux ; Windows écrit, jamais lancé |
| 3. Écoute | une application ou tout le PC, musique atténuée, une couleur par voix | fait sur Linux ; Windows écrit, jamais lancé |
| 4. Interface | accueil, réglages, préréglages, sous-titres flottants, zone de notification | fait sur Linux ; Windows écrit, jamais lancé |
| 5. Android | conversation face à face, puis sous-titres | face à face marche dans l'émulateur (Android 17) ; jamais lancé sur un vrai téléphone |
| 6. Livraison | installateurs Windows et Linux, APK, licences | AppImage, RPM, deb et installateur Windows construits par la CI, version 0.5.0 publiée sur ia-vocal.dunkan.xyz ; APK construit et signé à la main |

## À faire

- [x] Publier les quatre modèles de traduction (`dist-models/`) dans la version `models-v1` du dépôt (`TRANSLATION_BASE` dans `crates/core/src/registry.rs`).
- [ ] Construire et essayer sur un vrai Windows.
- [ ] Essayer le push-to-talk au clavier sous Linux (groupe `input`).
- [x] Android : capture et lecture du son, écran « face à face ». Android interdit de capter le son des appels d'autres applications.
- [ ] Android : essayer sur un vrai téléphone (vitesse, mémoire, écho du haut-parleur). L'émulateur ne peut pas lancer la version ARM : ONNX Runtime y cherche des cœurs ARM et plante ; seule la version x86_64 y a été essayée.
- [x] Parakeet et Kokoro, republiés sous le même nom les 25 et 26 décembre 2026 (la version 0.1.0 ne peut plus les télécharger), sont copiés dans la version `models-v2` du dépôt.
- [ ] Copier aussi les autres modèles de sherpa-onnx (Nemotron, Canary, Inflect, voix russes, outils), qui peuvent changer de la même façon.
- [ ] Plus tard : modèles maison du mémoire, Cohere Transcribe Nano.

## Langues, étape 2 : « Je parle… »

Chacun choisit sa langue ; tout passe par l'anglais, ce qui évite un modèle par paire. Mesures du 30 décembre 2026
(chrF, 250 phrases Tatoeba récentes par sens) :

| Sens | OPUS-MT direct | `tc-big-itc-itc` (utilisé) | Firefox, par l'anglais |
|---|---|---|---|
| fr→es / es→fr | 76,5 / 75,6 | **78,3 / 77,7** | 77,3 / 75,5 |
| fr→it / it→fr | – / 76,9 | **77,6 / 77,5** | 75,8 / 75,7 |
| fr→pt / pt→fr | – | **66,2** / 69,8 | 65,2 / **72,5** |
| fr→de / de→fr | **70,0 / 69,2** | – | 68,6 / 68,3 |
| fr→ru / ru→fr | 52,5 / 62,5 | **64,3 / 67,6** (`tc-big-fr-zle`, `tc-big-zle-fr`) | 58,6 / 62,3 |

- Modèles de Firefox : 32 Mo par sens, plus de 100 paires, MPL-2.0, moteur Rust `fxtranslate` (8 ms par phrase).
  À héberger nous-mêmes (demande de Mozilla).
- Leurs défauts à l'oral : mots seuls répétés (« Sí, sí. », corrigé par `text::tidy`) et contresens dus à l'anglais
  (« L'addition » devient « El proyecto de ley », « J'ai plus de munitions » devient « I have more »).
- `fxtranslate` compile un noyau ARM `i8mm` sans vérifier le processeur : il planterait sur les téléphones d'avant 2022
  environ. Avec `portable`, il marche partout mais sept fois plus lentement (59 ms).
- `tc-big-fr-zle` et `tc-big-zle-fr` connaissent aussi l'ukrainien et le biélorusse : l'ukrainien ne demanderait qu'une voix.
- Parakeet, 45 phrases FLEURS par langue : 3,2 % d'erreurs en italien, 3,6 % en espagnol, 6,2 % en portugais,
  8,9 % en allemand. Il ne connaît ni le japonais, ni le chinois, ni l'arabe.

## Diction paresseuse : essais du 30 décembre 2026

Idée de départ : corriger les phrases qui n'ont pas de sens. FLEURS français, 105 phrases, son net puis abîmé (accéléré de
20 %, étouffé, bruité) ; correcteurs réglés sur une moitié, jugés sur l'autre.

| Essai | Mots faux, net | Mots faux, abîmé | Verdict |
|---|---|---|---|
| Parakeet seul | 8,2 % | 18,5 % | départ |
| Canary seul | 7,1 % | 16,6 % | |
| **Cohere Nano seul** | **5,4 %** | **9,2 %** | retenu, par défaut |
| Mots qui sonnent pareil, choisis par CamemBERT | 7,3 → 7,1 % | 17,4 → 16,6 % | faible, change des noms propres |
| Qwen3.5 0,8 B à qui on demande de réparer | 7,3 → 7,7 % | 17,4 → 17,3 % | inutile, 2 s par phrase |
| Qwen3.5 2 B | – | 17,4 → 17,3 % | inutile, 4 s par phrase |

- Phrases courtes (40, deux voix de synthèse) : mots seuls justes 16/16 pour Cohere, 9/16 pour Parakeet, qui passe à
  l'anglais (« Quoi ? » -> « What? »). Sur du bruit sans parole, Cohere n'écrit rien ; Parakeet et Canary inventent.
- Autres langues (45 phrases FLEURS) : es 2,9 %, de 3,3 %, it 1,9 %, pt 4,0 % ; Parakeet 3,6 / 8,9 / 3,2 / 6,2 %.
- Pas de russe, pas de langue devinée, pas de note de confiance. Il connaît l'arabe, le japonais, le coréen, le chinois,
  le vietnamien, le grec, le néerlandais et le polonais.
- Si l'envie de confirmer un mot douteux revient : Parakeet donne une confiance par mot (`ys_log_probs`, pas exposée par la
  bibliothèque Rust) ; sous 50 %, elle attrape environ la moitié des erreurs.
