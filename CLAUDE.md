# CLAUDE.md

Traduction vocale en temps réel, Rust + Tauri 2 + React. Remplace la version Python de `../ia_vocal`, dont le `CLAUDE.md` garde les mesures et les raisons des choix. Commandes : `README.md`. Avancement : `PLAN.md`.

## Où est quoi

- `crates/core` : la chaîne (VAD, reconnaissance, traduction, synthèse, moteur, réglages, préréglages, catalogue et téléchargement des modèles). Ne connaît ni le système ni l'interface.
- `crates/audio` : un `Backend` par système (`linux/` PulseAudio, `windows/` WASAPI, `android.rs` AAudio).
- `crates/cli` : essais sans interface (`offline`, `live`, `devices`, `download`).
- `src-tauri` : l'application (`state.rs` : un seul fil démarre et arrête ; `overlay.rs`, `tray.rs`, `autostart.rs`).
- `src-tauri/gen/android` : projet Android généré puis modifié (manifeste, thème, icône, bibliothèques de sherpa dans `build.gradle.kts`). `tauri android init` écraserait ces changements.
- `ui` : l'interface ; `App.tsx` sur PC, `Face.tsx` sur téléphone, `program.ts` pour les deux. `mock.ts` la fait tourner dans un navigateur (`?actif`, `?vide`, `?ptt`, `?os=windows`, `?os=android`, `?dialogue=voix`).

## À ne pas casser

- Un fil par étape : l'ordre des phrases en dépend. Aucun calcul dans le fil de capture.
- `sherpa-onnx` reste en **1.13.8** : la 2.x a retiré espeak-ng, donc les voix russes et Inflect. Il fournit aussi l'ONNX Runtime de la traduction (`ort_shared.rs`).
- Rien d'affiché ne doit être grisé ou sans effet sans le dire à côté. Une voix ou un modèle ajouté : lancer `IAV_MODELS=$PWD/models cargo test --release -p ia-vocal-core --test choices -- --include-ignored` (chaque voix installée doit parler).
- Un nouveau modèle se décrit dans `Model::notes` (`registry.rs`) : rayon et rôle affichés dans « Modèles ».
- Apparence : deux encres, `--me` (bordeaux, moi) et `--them` (glacier, les autres), dans `ui/src/style.css`. Chaque zone porte la classe `.me` ou `.them` et n'utilise que les variables de thème ; la braise (`--live`) est réservée à « ça écoute ». Tout texte garde un contraste d'au moins 4,5. `Wave.tsx` dessine la frontière : une bande étroite, immobile quand rien n'écoute (0,4 % d'un cœur au repos, 9 % en marche, WebKitGTK). Le site (`site/`) reprend les mêmes couleurs.
- Icône : `src-tauri/icons/icon.svg`, puis `npx tauri icon` ; le premier plan Android est refait à part (cercle seul sur fond bordeaux).
- Une erreur passe par `Failure` (`controls.tsx`) : une fenêtre ouverte cache le reste de la page.
- Un réglage qui demande un redémarrage doit figurer dans `Settings::restarts`.
- Bibliothèques sherpa Windows en `/MT` : d'où `crt-static` dans `.cargo/config.toml`.
- Téléphone : haut-parleur et micro côte à côte. Le micro est coupé pendant qu'une traduction est dite, et elle attend que la personne se taise (`Backend::takes_turns`) ; sinon la fin des phrases se perd.
- `ndk` 0.9 rend une lecture ou une écriture AAudio réussie comme une erreur positive (`frames` dans `android.rs`).
- Les modèles de sherpa-onnx changent parfois sous le même nom : taille et empreinte dans `registry.rs`, à comparer au serveur avant chaque version.
- `tauri` (crate) et `@tauri-apps/api` gardent la même version mineure.
- Port de développement 1431 : 1420 sert à d'autres projets.
- Wayland : pas d'écran principal, pas de premier plan pour une fenêtre ordinaire. Les sous-titres sont une surface `gtk-layer-shell`, créée neuve (convertir une fenêtre existante ne marche pas) ; sous GNOME, l'application passe par XWayland.

## Essais

Android : émulateur sans fenêtre, `-gpu swangle_indirect` (`swiftshader_indirect` plante ici) et `-grpc 8560 -grpc-use-token` ; `injectAudio` et `streamAudio` de `emulator_controller.proto` servent de micro et de haut-parleur. PulseAudio ne marche pas dans l'émulateur.

Jamais les vrais périphériques, réglages ou démarrage de session de l'utilisateur : `module-null-sink` nommés `iav_t_*`, retirés à la fin, et `HOME` jetable. `IA_VOCAL_MODELS` et `IA_VOCAL_CONFIG` déplacent les dossiers. L'interface réelle se pilote par l'accessibilité (Atspi). `crates/audio/examples/capture.rs` enregistre ce que la capture reçoit, pour vérifier qu'aucun son ne se perd.
