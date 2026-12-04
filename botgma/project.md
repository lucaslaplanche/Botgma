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
   construire et comment, il l'écrit dans `project.md` (carte « Describe the project » de la
   Library tant que c'est le modèle). Écrans : Welcome, Mockups (et delete), Drop a file,
   Library · new project.
2. Choisir une piste graphique : l'agent en propose au moins trois (d'autres à la demande)
   dans la Library (bloc Inspiration : palette, polices, un écran type par piste, puis les
   images d'inspiration) ; la piste choisie devient le design system. Botgma aide à concevoir
   le projet, pas seulement à le montrer. Écrans : Library · directions, Library · direction
   chosen.
3. Suivre le travail de l'agent : Library (Inspiration, Design system, Icons et Components
   sur un seul canevas), Screens, et la pastille d'activité en bas à gauche : la maquette sur
   laquelle il travaille, le robot de Botgma et le nom de l'agent (Claude Code, Codex, Cursor,
   Gemini, GitHub Copilot, Windsurf, Zed, ou le nom que donne son client MCP) et ce qu'il fait,
   jusqu'au calque, seulement quand un agent travaille. Écrans : Library, Screens, Agent at
   work, Agent activity.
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

## Constraints

**Rétrocompatibilité : une nouvelle version de Botgma lit tout ce qu'une ancienne a écrit, sans
rien perdre, et sans demander de migration à la main.**

- Maquettes : un champ ajouté a une valeur par défaut (`#[serde(default)]`), un champ retiré
  reste lu (alias) ; une maquette sans alternative n'a pas de dossier `versions/`, pour que les
  anciennes apps la lisent comme avant ; un ancien index de versions garde toutes ses versions.
- Documents : les anciens `brief/brief.md` et `plan.md` sont fusionnés mot pour mot dans
  `project.md` à la première ouverture, les autres documents de `brief/` vont dans `docs/`.
- Annotations : une note d'avant les versions vaut pour toutes les versions.
- Les pages Design system, Icons et Components des anciennes maquettes s'affichent dans
  Library sans migration.
- Mise à jour : un changement de `updater.rs`, de l'archive ou de `latest.json` laisse les
  anciennes apps installer la version suivante ; la signature stable garde les permissions
  macOS d'une mise à jour à l'autre.
- MCP : les outils gardent leur nom (`brief` lit et écrit `project.md`) ; un agent qui écrit
  encore `plan.md` ou `brief.md` reçoit une erreur qui lui dit d'écrire dans `project.md`.
- Aucune entrée contrôlée par l'utilisateur ou un agent ne fait planter (pas de `unwrap` sur
  le JSON d'une maquette, un .fig, une requête de la page, le manifeste de mise à jour).
- Rien n'est supprimé sans confirmation ; les maquettes supprimées vont dans la corbeille.

## Decisions

- 2026-12-04 (note a1, réponse « A ») : la barre du haut des écrans à sélecteur d'appareil
  est une ligne en `space-between` : groupe de gauche, Mobile · Tablet · Desktop, groupe de
  droite ; le sélecteur se place au milieu de l'espace libre entre les deux groupes, plus au
  centre de la fenêtre. Calque Header des 16 écrans de la page Desktop qui l'ont ; code :
  `placeTopBars` dans `viewer.html`.
- 2026-12-04 : le logo n'ouvre plus de menu : un clic cherche une mise à jour, ou installe
  celle qui attend, et l'état s'affiche à côté du logo (Checking…, Up to date quelques
  secondes, Update failed avec la raison au survol, Install X.Y.Z en jaune avec ses notes au
  survol). La vérification horaire ne montre qu'une version trouvée. Pourquoi : demandé, le menu
  n'avait plus qu'une ligne. Composant Logo button, écran Update ; code :
  `#logo-btn` et `#update-state` de `viewer.html`.
- 2026-12-04 : plus de réglages dans le menu du logo : plus
  de thèmes (l'app suit le système en clair ou sombre), plus de fond translucide ou transparent,
  plus de boutons ni de vues masquables ; boutons compacts et bordures fines deviennent le
  seul aspect. Pourquoi : moins de code et de réglages à maintenir pour un gain faible.
  Remplace les décisions sur les six thèmes (2026-12-02) et le choix Background (note a3,
  2026-12-03). Collection Theme réduite à light / dark ; code : `viewer.html`, `backdrop.rs`
  supprimé.
- 2026-12-04 : le Moodboard est retiré : le brief vit dans `project.md`, les pistes
  graphiques et les images d'inspiration dans la Library (bloc Inspiration). Le sélecteur
  d'appareil passe en haut, au centre, entre les deux barres (sous elles quand la fenêtre est
  trop étroite). Écrans Library · directions, Library · new project ; code : `viewer.html`.

- 2026-12-03 (note a2) : plus de logos de marque pour les agents : le robot de Botgma puis
  le nom de l'agent, partout (pastille d'activité, notes, réponses). Pourquoi : les licences
  des icônes (LobeHub MIT, Simple Icons CC0) couvrent le dessin, pas la marque, et un logo
  imité aurait été plus risqué que l'officiel. Composant Agent logo réduit au robot, écran
  Agent activity · agents retiré ; code : symbole `icon-bot` dans `viewer.html`, plus de
  champ `logo` dans l'état `agent` du serveur MCP.
- 2026-12-03 (note a1, réponse « Oui ») : la section Color themes de la page Desktop (12
  copies de l'écran Annotate, une par thème clair / sombre) est retirée : les thèmes sont
  décidés et codés, et la Library montre toutes leurs couleurs.
- 2026-12-03 (notes a3, puis a2) : les champs texte de l'app (note, réponse, description d'une
  version, autre piste) prennent du Markdown : **gras**, *italique*, `code`, listes, liens.
  Pendant la frappe, on ne voit que le rendu : un marqueur devient son style dès qu'il se
  ferme et disparaît (« - » en début de ligne devient une puce) ; une note ou une réponse
  affichée montre le même rendu. Les marqueurs estompés laissés visibles ont été essayés puis
  écartés (note a2). Composant Text field (Empty, Writing), utilisé dans Annotate · new note
  et Another direction ; le rendu dans Annotate · note. Code : élément `md-field` et
  `mdBlocks` / `mdInline` dans `viewer.html` (PR #36, branche `lucas/markdown-text-fields`).
- 2026-12-03 (note a3) : plus de halo bleu de focus : un champ, un bouton, un segment ou un
  menu au focus prend une bordure `color.line-strong` (noire en clair, l'encre du thème en
  sombre) à la place de la sienne. Composants Button, Dropdown, Segment, Text field et les
  champs Search et Describe. Code : règle `:focus-visible` de `viewer.html` ; avec les
  bordures épaisses, déjà de cette couleur, la bordure au focus gagne 1 px (PR #35).
- 2026-12-03 (note a1) : la pastille d'activité montre, à côté du nom de la maquette, le tag
  de la version que l'agent modifie (Default ou le numéro de l'alternative), toujours (prop
  `version` du composant Activity). Code : champ `version` de l'état `agent` (`focus` du
  serveur MCP), PR #35.
- 2026-12-03 (note a1) : ménage de la maquette : variables color.agent.claude,
  color.agent.mark et color.idle et style Editor retirés (aucun calque ne les utilisait) ;
  color.label et size.bar restent (jetons de l'app), Toast aussi (le toast de l'app).

- 2026-12-03 (notes a1, a2, envoyées à T3 Code) : la bulle d'une note (Annotate · note)
  montre ses réponses comme le panneau Annotations : des bulles de message, l'auteur en
  premier (You, ou l'agent avec son logo), puis le texte ; plus de « You: » derrière un trait
  à gauche. La pastille d'activité gagne un segment avec la maquette sur laquelle l'agent
  travaille (icône dossier et nom), toujours affiché, même pour la maquette ouverte, puisqu'un
  agent peut en modifier une autre ; son texte dit ce qu'il fait jusqu'au calque : « editing
  Dépenses in Mobile », « fixing note 2 on Dépenses », « writing project.md » (composant
  Activity, prop `project`). Code : les bulles étaient déjà celles de l'app (`fillThread`,
  une seule fonction pour la bulle et le panneau) ; la pastille lit ce que vise le dernier appel
  de l'agent, écrit par le serveur MCP dans l'état `agent` (`focus` dans
  `crates/botgma-cli/src/mcp/mod.rs` : maquette, page, écran, note, document), et
  `agentDoing` dans `viewer.html` en fait le texte (branche
  `lucas/activity-project-and-reply-bubbles`).
- 2026-12-03 (note a2) : menu Versions plus large ; chaque version est son étiquette (verte
  sur la version affichée, sans case) et son âge ; sa description s'affiche à côté du menu
  seulement pendant le survol de la version ou de ses boutons. Sous chaque version, toujours visibles, des boutons sur une
  ligne : Describe, et sur une alternative Set default (échange avec la version par défaut,
  notes comprises) et Delete (après confirmation, vers ~/.botgma/trash avec ses notes). Les
  actions de l'app sont des boutons (écran Versions · manage ; versions.rs `set_default`,
  `delete`).
- 2026-12-03 (note a3) : choix Background dans les réglages (macOS) : Opaque, Translucent
  (50 %) ou Transparent (0 %), trois choix plutôt qu'un curseur de 5 en 5. En Translucent ou Transparent, le bureau se voit flouté derrière le canevas ; barres, panneaux et écrans restent
  opaques. Le flou est celui du serveur de fenêtres (CGSSetWindowBackgroundBlurRadius, comme
  iTerm2 et kitty) : un NSVisualEffectView, essayé d'abord, recouvrait le canevas d'un gris
  presque opaque quand l'app est au premier plan. Le flou ne se coupe jamais, même à 0 % : seule
  la couleur du canevas s'efface (macOS ne floute pas derrière un pixel totalement transparent,
  d'où un plancher de 2 %) (écran Settings ; botgma-app `backdrop.rs`).
- 2026-12-03 (annotations a1, a4–a13) : les jeux de composants n'ont plus de contour violet en
  pointillés ni de points sous les écrans, cadres et jeux : un fin bord pointillé les marque.
  Le Moodboard met ses cartes sur une ligne ; la Library met Design system, Icons et Components
  côte à côte, le Design system en une colonne. Dans le panneau Annotations, les réponses et le
  bouton « Note on the whole mockup » prennent toute la largeur. `color.line` devient opaque
  (la teinte d'avant, précalculée sur `color.ui`) : deux traits qui se croisent ne font plus de
  point plus foncé, et le premier segment d'une barre n'a plus de trait gauche en double. Le
  panneau Annotations vide (et sa barre Send to) venait d'une fonction `renderNotes` déclarée
  deux fois dans `viewer.html` ; le contrôle de la page refuse maintenant ce cas.
- 2026-12-02 (project.md) : `brief.md` et `plan.md` sont remplacés par un seul
  `botgma/project.md` : but, parcours et écrans, périmètre, règles, plateformes, style, code,
  contraintes (ce qui doit continuer de marcher), décisions et questions ouvertes. Les tableaux
  de statut du plan sont abandonnés : la maquette montre ce qui est fait. Les agents le lisent
  avant de concevoir, coder ou corriger, et y écrivent chaque décision au moment où elle est
  prise (réponse à une note, piste cochée, alternative gardée ou écartée). L'outil MCP `brief`
  garde son nom ; `files` dit aussi quoi faire du document, les alternatives et les fichiers de
  code qui dessinent la maquette. Les anciennes maquettes sont converties à la première
  ouverture, sans perte.
- 2026-12-02 (version des annotations) : chaque note porte la version sur laquelle elle a été
  écrite (All pour les anciennes notes, qui valent pour toutes). Dès que le mockup a des
  alternatives, la note montre sa version dans un tag qu'on change ; seules les pins de la
  version affichée sont sur le canvas, et Show bascule vers la version de la note. L'agent lit
  la version de chaque note (`annotations` list) et la corrige dans cette version.
- 2026-12-02 (version par défaut, alternatives) : chaque mockup a sa version par défaut (le
  mockup tel qu'il a toujours été ; sans alternative, pas de dossier `versions/`, les anciennes
  apps et les agents le lisent comme avant). Les versions servent aux alternatives et aux
  propositions à comparer, pas aux versions livrées : tag « Default » ou numéro de
  l'alternative, « New alternative… ». L'agent en crée aussi (outil MCP `versions`) quand on
  lui demande une autre piste, et laisse une note.
- 2026-12-02 (versions comme des branches) : le mockup est toujours une de ses versions ; le
  bouton après son nom montre son numéro dans un tag, sans le mot « Version ». Le menu crée une
  nouvelle version (dialogue : From, la version de départ, et Description), décrit la version
  courante, et bascule vers une autre version d'un clic, sans confirmation : la version quittée
  garde son état. Plus de « Before Version N » ni de « · edited ».
- 2026-12-02 (thèmes, versions) : les six thèmes sont gardés et codés : Theme et Light / dark
  (System, Light, Dark) dans le menu du logo, le logo aux couleurs du thème. Le panneau Plan (P)
  et le bouton Copy sont retirés (⌘C copie toujours en PNG).
- 2026-12-02 (apps d'agent) : les notes s'envoient à une app d'agent installée (T3 Code, Claude
  Code, Codex, trouvées par leur commande) : un nouveau thread les corrige. Barre « Send to » du
  panneau, bouton Send par note, « Add and send » dans le dialogue ; « Sent to ‹app› » et « Open
  thread » (T3 Code) sur la note, effacés quand on la modifie.
- 2026-12-02 (thèmes) : on garde la base de Botgma (Blocs + poignées) ; seules les couleurs
  changent, par modes de la collection Theme. Les pistes de mise en page (Darkroom, Figma, VS
  Code, Zed) sont retirées. Le logo prend les couleurs du thème (variables dans son SVG).
  Thèmes VS Code : quatre qui ont officiellement un clair et un sombre, palettes officielles
  (catppuccin.com/palette, rosepinetheme.com/palette, tokyo-night-vscode-theme, primer.style).
  Une couleur qui porte du texte est éclaircie (ou foncée) jusqu'à 4,5:1 quand l'officielle ne
  suffit pas (les blocs des thèmes clairs, Pine dans Rosé Pine, quelques gris de texte).
- 2026-12-02 (annotations) : plus d'onglets dans le panneau Annotations : une seule liste où
  chaque note dit qui l'a écrite (son numéro à la couleur de sa pin, You ou le nom de l'agent
  IA). « Note on the whole mockup » devient un bouton en haut du panneau ; l'app dit « mockup »
  partout (elle est en anglais). Le composant Notes tab est retiré.
- 2026-12-02 (annotations) : la sélection n'a plus de poignées (un calque ne se redimensionne pas
  dans l'app) ; le menu du clic droit (Copy ID, Copy name, Add annotation…) est retiré.
- 2026-12-02 : la maquette rattrape l'app (v0.10.1) : les 12 raccourcis, le panneau Annotations,
  la bulle d'une épingle (Annotate · note), le texte d'activité « ‹agent› · editing Mobile »
  (plus « is working »), et les écrans qui manquaient (Layer menu, Drop a file). « Mockups · new
  mockup » n'est pas un écran : c'est la carte New du dialogue Mockups.
- 2026-12-01 (6e série) : Design system, Icons et Components ne font plus qu'une vue, Library
  (Design system et Icons à gauche, Components à droite, sans barre d'appareils) ; les anciennes
  maquettes y passent sans migration : l'app compose leurs trois pages à l'affichage.
- 2026-12-01 (5e série) : carte de démarrage sur le Moodboard d'un nouveau projet, activité
  détaillée et note en cours (`annotations` action=start), raccourcis (?). Les × de l'app sont
  des icônes ; l'état git des dossiers est gardé 30 s.
- 2026-12-01 (4e série) : la vue Brief est retirée (ses documents étaient écrits par l'agent,
  pas dans l'app) ; les documents sont lus et écrits par MCP, et le Moodboard montre le brief.
  La pastille d'activité reconnaît aussi Gemini, GitHub Copilot, Windsurf et Zed (logos de
  Simple Icons) ; tout autre agent garde le robot générique (le monogramme a été essayé puis
  retiré). Une carte de maquette montre le logo GitHub quand son dossier est un dépôt GitHub.
  Le voile d'un dialogue passe sous le dialogue (Annotate · new note). La maquette est
  versionnée dans le dépôt de Botgma (`botgma/`).
- 2026-12-01 : l'agent résout (supprime) chaque annotation dès qu'il l'a faite, pas toutes à la
  fin : le panneau Annotations montre où il en est.
- 2026-12-01 : une piste se montre par son écran type seul, avec au-dessus son nom et une case à
  cocher pour la choisir ; le bouton de recherche suit le logo, au début de la barre du haut.
- 2026-12-01 (3e série) : pas de titre au-dessus des pistes ; les pistes et leurs écrans types
  restent dans le Moodboard, pas dans Screens ; les boutons montrent leur raccourci (Add ⌘↩,
  Ctrl+↩ hors macOS) ; la barre du haut a un bouton de recherche (icône et ⌘K, Ctrl+K hors
  macOS).
- 2026-12-01 (2e série d'annotations) : un écran type par piste, qui montre chaque style
  (titres, texte, montants, badges, carte, champ, boutons, navigation) ; « Another direction »
  prend un style ou une référence décrits par l'utilisateur ; les cartes de piste n'ont plus de
  mots-clés ; les symboles (✓, ×, +) sont des icônes, pas du texte (un glyphe de texte n'est pas
  centré dans sa boîte) et l'audit le signale ; les images gardent une bonne qualité, l'app
  chargeant la taille adaptée au zoom ; Welcome n'a ni thème ni zoom.
- 2026-12-01 : au moins trois pistes, d'autres à la demande (carte « Another direction », qui
  épingle une note pour l'agent) ; après le choix, les autres pistes et leurs exemples restent
  et on peut changer de piste ; la pastille d'activité n'apparaît que quand un agent travaille
  (son logo et son nom, plus d'état « idle ») ; une annotation faite est résolue, donc supprimée.
- 2026-12-01 : l'éditeur n'a plus de barre ; plus de bouton de grilles (#, touche G) ; au début
  d'un projet, l'agent propose des pistes graphiques dans le Moodboard.
- 2026-11-30 : la maquette reprend l'app telle qu'elle est ; les changements partent des
  annotations et de ce document.

## Open questions


- L'icône + du bouton « Note on the whole mockup » (note a11) : séparation non reproduite,
  à préciser (zoom, thème).
