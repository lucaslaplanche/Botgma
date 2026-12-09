# Project

Botgma, l'app de bureau où l'on regarde les maquettes qu'un agent IA dessine. Cette maquette
reprend l'interface de l'app (`crates/botgma-core/src/viewer.html`) : demande un changement à
l'agent ou annote un écran, et il change la maquette, puis le code.

## Goal

Concevoir une app avec un agent sans passer par Figma : l'agent dessine par le serveur MCP,
l'utilisateur voit le résultat en direct, le commente par des annotations et pilote le projet
par ce `project.md`, que l'agent lit avant d'agir et tient à jour.

Ça marche quand :

- on passe d'une idée à des écrans validés sans quitter l'app ;
- chaque remarque devient une annotation que l'agent résout ;
- les choix faits en route (réponses aux notes, piste choisie, alternative gardée) restent
  écrits ici, pour qu'un autre agent puisse améliorer ou corriger le projet plus tard ;
- une mise à jour de Botgma ne casse jamais une maquette, un projet ni une app déjà installée
  (voir Constraints).

## Users and key flows

Un développeur ou un designer qui travaille avec un agent (Claude Code, Codex, Cursor, un
thread T3 Code), la fenêtre de Botgma à côté du terminal ou de l'éditeur.

1. Ouvrir un dossier de projet : Botgma y crée `botgma/` ; je dis à l'agent ce que je veux
   construire et comment, il l'écrit dans `project.md` (carte « Describe the project » sur la
   première page d'appareil tant que c'est le modèle). Écrans : Welcome, Mockups (et delete),
   Drop a file, Screens · new project.
2. Comparer des looks : l'agent propose un autre look en créant une version (alternative) de
   la maquette ; je passe de l'une à l'autre et j'en garde une. La page Inspiration garde les
   images de référence (dépôt sur la fenêtre), ouverte depuis la recherche. Écrans :
   Versions · new alternative.
3. Suivre le travail de l'agent : Screens, la Library (couleurs, styles de texte et composants,
   depuis la recherche), et la pastille d'activité en bas à gauche : la maquette sur
   laquelle il travaille, le robot de Botgma et le nom de l'agent (Claude Code, Codex, Cursor,
   Gemini, GitHub Copilot, Windsurf, Zed, ou le nom que donne son client MCP) et ce qu'il fait,
   jusqu'au calque, seulement quand un agent travaille. Écrans : Screens, Agent activity
   (et done, suggests a screen), Library, Library · empty.
4. Annoter un écran (N) ; l'agent corrige et résout l'annotation, ou je l'envoie à une app
   d'agent (Send to). Chaque note porte sa version. Écrans : Annotate, Annotate · new note,
   Annotate · note.
5. Comparer des alternatives d'un mockup (version par défaut + alternatives) : en créer une
   depuis n'importe quelle version, la décrire, basculer. Écrans : Versions, Versions · new
   alternative.
6. Exporter : tokens (Tailwind, CSS, JSON), sélection en PNG, PDF ou SVG. Écran : Export.
7. Changer de maquette, en créer, en supprimer, changer de dossier ; chercher (⌘K) ; voir les
   raccourcis (?). Écrans : Mockups, Search, Shortcuts.
8. Mettre à jour l'app d'un clic sur le logo, l'état affiché à côté. Écran : Update.

## Scope

- Now : tout ce qui précède, en clair et en sombre (l'app suit le système).
- Later : à décider avec les annotations sur cette maquette (voir Open questions).
- Not planned : éditer les calques à la souris (l'agent édite, l'app montre et annote) ; un
  annuler dans l'app (l'agent annule avec `history`).

## Content and rules

- Maquette : le dossier `botgma/` du projet (`maquette.json`, `pages/`, `project.md`,
  `docs/`, `annotations.json`, `versions/` dès qu'il y a des alternatives, `assets/`),
  versionné avec le code (chemin, branche, et le logo GitHub quand le dépôt y est).
- Pages : Inspiration, Design system, Icons, Components (groupes Shared, Mobile, Tablet,
  Desktop), Mobile, Tablet, Desktop (sections de scénarios).
- Annotations : un texte, sur un calque, un point ou tout le mockup, numérotées, avec leurs
  réponses, l'app d'agent qui les a reçues et leur version.
- Exemple réel : la maquette Kwitzy (26 écrans, 3 appareils).
- Vides : aucune maquette (bienvenue), page vide, aucune annotation, aucun agent.
- Erreurs : suppression impossible, import .fig raté, document illisible.
- La vue ne bouge jamais toute seule : `show` propose un raccourci.
- Supprimer une maquette la met dans la corbeille de Botgma, après confirmation.

## Platforms

App de bureau macOS (Apple silicon, macOS 14 et plus) et Linux (voir `docs/install.md`) ; CLI
et serveur MCP `botgma`. La maquette de Botgma est en Desktop seulement, 1440 × 900.
Interface en anglais. WCAG 2.2 AA : texte ≥ 4.5:1, bordures ≥ 3:1, focus toujours visible,
cibles ≥ 24 px, `prefers-reduced-motion` respecté.

## Look and feel

« Blocs + poignées » : l'interface est dessinée comme le logo. Chaque barre est un bloc de
segments sous un seul contour encre, arrondi dehors et carré dedans ; le segment actif prend
une couleur du logo (rose, orange, lavande, citron vert, bleu) ; les épingles reprennent la
poignée vectorielle jaune ; la sélection est un simple contour encre, sans poignées. Police
JetBrains Mono partout (Body, Strong, Small, Title, Overline, Editor), 11 px. Boutons
compacts (barres de 32 px, `size.bar`) et bordures fines (1 px, plus claires que le texte) :
le seul aspect de l'app. Le sélecteur d'appareil est en haut, au centre, entre les deux
barres. À éviter : les ombres, les dégradés, les cartes dans des cartes.

Couleurs : `color.ui`, `color.ink`, `color.muted`, `color.line`, `color.subtle`, `color.void`,
et celles du logo : `color.orange`, `color.lavender`, `color.lime`, `color.blue`, `color.pink`,
`color.handle` (et `color.fixed-ink` ; le contour du logo est `color.ink`). Collection
Theme : clair et sombre, comme le système.

## Code

Le dépôt de Botgma ; tout est décrit dans `docs/development.md` et les règles de travail dans
`AGENTS.md`.

- Rust : `crates/botgma-core` (moteur : store, rendu, versions, annotations, `project_docs`,
  la page `viewer.html` et ses routes `viewer::handle`), `crates/botgma-cli` (CLI et serveur
  MCP : `mcp/schema.rs`, `mcp/tools.rs`, `instructions.md`, `reference.md`), `crates/botgma-app`
  (app PrismSDK : les commandes `window.botgma.invoke` → `Shell::invoke` dans `main.rs`).
- Les écrans et composants de cette maquette sont dessinés par `viewer.html` (CSS et script) ;
  les couleurs sont celles de son `:root` (clair et sombre).
- Skills des agents : `skills/` ; doc : `docs/` (une seule place par sujet, tableau dans
  `AGENTS.md`).
- Lancer, vérifier : `mise run test` (tests Rust, contrôle de la page, règles de versions),
  `mise run lint`, `cargo run -p botgma-app`, `mise run app` pour `Botgma.app`.
- Sortie : chaque merge dans `main` avec des lignes `## [Unreleased]` du CHANGELOG publie une
  version (workflow Release) ; les apps installées se mettent à jour seules.
- Une évolution de l'interface passe par cette maquette d'abord (validée), puis le code :
  tokens dans le `:root`, CSS du bloc, la vue avec son test, une commande dans
  `Shell::invoke` avec son test, le CHANGELOG.
- Audit du code (2026-12-08, 47 points en lots de PR) : `docs/code-audit.md`.

## Constraints

**Rétrocompatibilité : une nouvelle version de Botgma lit tout ce qu'une ancienne a écrit, sans
rien perdre, et sans demander de migration à la main.**

- Maquettes : un champ ajouté a une valeur par défaut (`#[serde(default)]`), un champ retiré
  reste lu (alias) ; une maquette sans alternative n'a pas de dossier `versions/`, pour que les
  anciennes apps la lisent comme avant ; un ancien index de versions garde toutes ses versions.
- Documents : les anciens `brief/brief.md` et `plan.md` sont fusionnés mot pour mot dans
  `project.md` à la première ouverture, les autres documents de `brief/` vont dans `docs/`.
- Annotations : une note d'avant les versions vaut pour toutes les versions.
- Les pages Design system, Icons et Components des anciennes maquettes s'affichent dans la
  Library et la recherche sans migration.
- Mise à jour : un changement de `updater.rs`, de l'archive ou de `latest.json` laisse les
  anciennes apps installer la version suivante ; la signature stable garde les permissions
  macOS d'une mise à jour à l'autre.
- MCP : les outils gardent leur nom (`brief` lit et écrit `project.md`) ; un agent qui écrit
  encore `plan.md` ou `brief.md` reçoit une erreur qui lui dit d'écrire dans `project.md`.
- Aucune entrée contrôlée par l'utilisateur ou un agent ne fait planter (pas de `unwrap` sur
  le JSON d'une maquette, un .fig, une requête de la page, le manifeste de mise à jour).
- Rien n'est supprimé sans confirmation ; les maquettes supprimées vont dans la corbeille.

## Decisions

- 2026-12-09 (réponses aux notes, zoom, performance) · Une nouvelle note s'écrit dans une bulle collée au calque ou au point cliqué (numéro, « Note on … »), plus de dialogue au centre ; un clic sur un repère rouvre la note au même endroit. Répondre, modifier une note et modifier une réponse se font en place, dans la note (champ, Cancel Esc, Save ou Send ⌘↩). Vos réponses ont Edit et Delete (avec Undo) dans leur bulle ; une réponse se retrouve par son heure d'écriture, unique dans sa note. Bulles à la couleur du repère de leur auteur : agent `color.lavender`, vous `color.handle`, texte `color.fixed-ink`. Viewer : une section est cachée hors champ seulement quand tous ses écrans le sont (la section 2 de cette maquette fait 7 520 px pour des écrans jusqu'à 12 080, d'où des écrans disparus au zoom) ; un déplacement sans zoom garde sa translation CSS au lieu de tout redessiner. Codé dans `viewer.html`.
- 2026-12-09 (notes a1–a5) · Panneau Annotations à 350 px, la largeur d'une note à quatre boutons (Show, Thread, Edit, Delete) ; une note n'a plus de marge interne, 16 px entre les notes, 8 px sous la ligne comme au-dessus. La réponse de l'utilisateur porte son bouton Edit dans sa bulle, sur fond blanc (`color.ui`). Menu option : le nom à gauche, la coche à droite, cachée hors du choix. Le bouton clair / sombre ne s'affiche pas si le mode sombre a les mêmes valeurs que le clair (cas de cette maquette). ⌘K : chaque commande montre sa touche en touche.
- 2026-12-09 (notes a1–a3) · Pas de petit texte qui explique une chose claire ou déjà dite (bouton, raccourci, titre) : retirés l'aide d'Export sans sélection, « for your code » des tokens, l'aide de New alternative, la consigne sous « No annotation yet. », « a click opens one » de Mockups, le pied de Search (↑ ↓, ↩) et l'aide de Search sans résultat. Restent les textes qui apprennent quelque chose : accueil, page vide, erreurs. Show a l'icône œil (eye). Mockups : une vue qui remplit la fenêtre sous les barres, trois cartes par ligne ; les dialogues n'assombrissent plus la fenêtre (ombre `shadow.raised`).
- 2026-12-09 (note a1, réponse dans l'app) · Maquette Botgma : mêmes couleurs en clair et en sombre (chaque valeur dark = la light). Library de l'app : le Design system en bento sans noms ni valeurs (couleurs Light / Dark, styles de texte du plus grand au plus petit, espacements, rayons, ombres, icônes), à côté des Components ; Inspiration et Icons hors du Library, ouvertes seules depuis ⌘K ; la page Design system détaillée reste pour les agents (`docs::library_design_system` à côté de `docs::design_system`). Icône de l'app : le nouveau logo (cinq blocs, sans contour). README : nouvelles captures d'une maquette inventée (Pothos, soin des plantes), plus Kwitzy.
- 2026-12-09 (notes a1–a8, thread T3 Code) · Barres : boutons de 32 px, 4 px tout autour (même espace en haut et sur les côtés). Barre des vues : bouton Library (icône) en tête, toujours là. Nom de la maquette suivi de sa flèche, la version dans son propre bouton. Versions : les boutons de chaque version toujours visibles (Describe ; Set default et Delete sur une alternative). Panneau Annotations à la hauteur de ses notes, jamais plus bas que la fenêtre ; « Open thread » devient « Thread » ; plus d'indice « Click a layer… » en mode Annoter. Welcome en bento : en-tête (× centré sur le titre), trois tuiles, étapes 1 | 2 puis 3 | raccourcis. Export à la largeur de son contenu. Codé dans `viewer.html`.
- 2026-12-09 (notes a1–a10) · Barre des vues : Library (icône, toujours là), puis seulement les appareils qui ont des écrans, et clair / sombre seulement si la maquette a un mode sombre (props `showTablet`, `showDesktop`, `showDark` de Views bar) ; plus petite fenêtre : la barre des appareils passe sous les autres. Design system du Library en bento sans noms ni valeurs : couleurs en deux colonnes Light / Dark (sans sombre, la couleur claire se répète), chaque style de texte écrit dans son style, espacements, rayons, ombres et icônes montrés seuls. Panneau Annotations à 380 px : en-tête, nouvelle note et barre d'envoi fixes, seule la liste défile jusqu'en bas de la fenêtre ; dans une bulle, l'auteur en gras puis 6 px avant le texte. Chaque action d'une note a son icône et sa couleur : Show bleu, Open thread orange, Send lavande, Reply rose, Edit gris, Delete rouge (Button Type Blue, Orange, Pink). Barre d'envoi : l'app puis le fil, pour T3 Code seulement (New thread, ou un des dix derniers fils non réglés du projet, qui reçoit les notes en nouveau message ; codé). Claude Code et Codex ouvrent toujours une nouvelle session : on ne peut pas écrire dans leur terminal déjà ouvert. Un conteneur prend la largeur de son contenu (Export : 300 à 380 px, boutons à la taille de leur texte) ; si le contenu est trop large, on le change, ou on le coupe s'il défile (carrousel). Pas encore codé.
- 2026-12-09 · Auto-layout partout, comme du flex : chaque écran est une colonne (Bars en fill, Top à gauche / centre / droite, Bottom pour l'agent) ; canevas, dialogues, toasts et panneaux sont des calques `absolute` ancrés ; plus aucun conteneur placé en x/y. Espacements sur l'échelle (1 px ou multiples de 2), dans la maquette et dans l'app.
- 2026-12-09 · Passe sur chaque écran : canevas autour de la page Kwitzy à sa couleur (`color.sample-canvas`), ombres et rayon de fenêtre en variables, textes sans style rattachés (style Key), noms de version cohérents (1 · Soft cards), nouvelle note à 440 px comme l'app ; sept composants remplacent les copies (Feature row, Step head, Menu option, Dialog header, Dialog actions, Library page, Empty state).
- 2026-12-09 · Pages rangées par parcours : sections de la page Desktop numérotées sans trou (1 · First launch, 2 · Library, 3 · Screens and agent, 4 · Annotate, 5 · Versions and export, 6 · Search, shortcuts, update) ; chaque état s'appelle « Écran · état » et suit son écran, plus de section States fourre-tout.
- 2026-12-09 · Library : chaque page à sa taille, sous un titre de page en gras qui ne déborde jamais sur la suivante ; dans un nouveau projet, la carte Describe passe sous les barres, les pages cadrées dessous, et la barre des appareils vide disparaît.
- 2026-12-09 · Une seule disposition, la vue compacte : le mode Bento est retiré ; règle unique, contrôles rayon 8, barres et toasts marge 4 rayon 12, menus, panneaux et dialogues marge 8 rayon 16, texte à 20.
- 2026-12-09 · Le mode sombre (T) ne change que les écrans de la maquette et son canevas, jamais l'app autour.
- 2026-12-09 · Welcome sur la vue compacte : la barre de la maquette seule et un panneau qui dit ce qu'est Botgma, comment il marche et les trois étapes pour commencer.

Décisions plus anciennes (jusqu'au 2026-12-08, et celles remplacées) : `docs/decisions.md`.

## Open questions

- L'icône + du bouton « Note on the whole mockup » (note a11) : séparation non reproduite,
  à préciser (zoom, thème).
