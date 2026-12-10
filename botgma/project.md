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

1. Ouvrir un dossier de projet : Botgma y crée `botgma/` ; l'agent écrit dans `project.md` ce
   que je veux construire (carte « Describe the project » tant que c'est le modèle). Écrans :
   Welcome, Mockups (et delete), Drop a file, Screens · new project.
2. Suivre l'agent : Screens, la Library (couleurs, styles de texte, composants), et la pastille
   d'activité en bas à gauche (maquette, nom de l'agent, ce qu'il fait jusqu'au calque),
   seulement quand il travaille. Écrans : Screens, Agent activity (et done), Library, Library ·
   empty.
3. Lire les notes (N), annoter (A) ; l'agent corrige et résout la note, ou je l'envoie à une app d'agent (Send to).
   Écrans : Annotations, Annotations · done, Annotate, Annotate · new note, Annotate · note.
4. Comparer des looks : l'agent crée une alternative de la maquette ; j'en crée depuis
   n'importe quelle version, je la décris, je bascule et j'en garde une. Inspiration garde les
   images de référence. Écrans : Versions, Versions · new alternative.
5. Exporter : tokens (Tailwind, CSS, JSON), sélection en PNG, PDF ou SVG. Écran : Export.
6. Changer, créer, supprimer une maquette ; chercher (⌘K) ; les raccourcis (?) ; mettre à
   jour l'app d'un clic sur le logo. Écrans : Mockups, Search, Shortcuts, Update.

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
compacts (28 px, `size.bar`, dans des barres de 36 px) et bordures fines (1 px, plus claires que le texte) :
le seul aspect de l'app. Le sélecteur d'appareil est en haut, au centre, entre les deux
barres. À éviter : les ombres, les dégradés, les cartes dans des cartes.
Auto-layout partout, comme du flex (plus aucun conteneur placé en x/y) ; espacements sur
l'échelle (1 px ou multiples de 2) ; une seule règle : un conteneur (barre, toast, menu,
panneau, dialogue) a une marge de 4 et 4 entre ses éléments, alignés sur ses côtés ; 8 entre
un titre et son contenu (4 sous le titre + l'écart) ; un élément (bouton, champ, ligne, carte,
bulle, tuile) tient son texte à 8 de ses côtés ; un texte posé directement dans un conteneur
(titre, paragraphe, libellé) est 4 plus loin, à 8 du bord. Ces valeurs sont des variables de rôle : `space.container`,
`space.gap`, `space.title`, `space.inset`, `space.text`, `radius.container` (12), `radius.element` (8),
`radius.small` (4) ; changer la règle, c'est changer ces variables. Tous les titres de
fenêtre prennent le style `Heading` (11 px, gras, en capitales), un compteur va à côté du
titre en pastille. Les boutons sont à droite ou sur toute la
largeur ; un conteneur épouse son contenu. L'aperçu d'une maquette (carte de Mockups) montre
son premier écran en entier. Le mode sombre (T) ne change
que les écrans de la maquette et son canevas.

Couleurs : `color.ui`, `color.ink`, `color.muted`, `color.line`, `color.subtle`, `color.void`,
et celles du logo : `color.orange`, `color.lavender`, `color.lime`, `color.blue`, `color.pink`,
`color.handle` (et `color.fixed-ink` ; le contour du logo est `color.ink`). Collection
Theme : clair et sombre, comme le système.

## Code

Le dépôt de Botgma : `docs/development.md` (crates, commandes) et `AGENTS.md` (règles de
travail, docs à tenir, versions). Les écrans et composants de cette maquette sont dessinés par
`crates/botgma-core/src/viewer.html` (CSS et script) ; ses couleurs sont celles de son `:root`.
Une évolution de l'interface passe par cette maquette d'abord (validée), puis le code. Audit
du code (2026-12-08) : `docs/code-audit.md`.

## Constraints

**Rétrocompatibilité : une nouvelle version de Botgma lit tout ce qu'une ancienne a écrit, sans
rien perdre ni migration à la main.**

- Maquettes : un champ ajouté a une valeur par défaut, un champ retiré reste lu (alias) ; sans
  alternative, pas de dossier `versions/` (les anciennes apps la lisent comme avant).
- Anciens `brief/brief.md` et `plan.md` : fusionnés mot pour mot dans `project.md` à la
  première ouverture ; les autres documents de `brief/` vont dans `docs/`. Une note d'avant
  les versions vaut pour toutes.
- Mise à jour : un changement de `updater.rs`, de l'archive ou de `latest.json` laisse les
  anciennes apps installer la suivante ; la signature stable garde les permissions macOS.
- MCP : les outils gardent leur nom ; un agent qui écrit encore `plan.md` ou `brief.md` reçoit
  une erreur qui l'envoie vers `project.md`.
- Aucune entrée de l'utilisateur ou d'un agent ne fait planter (pas de `unwrap`) ; rien n'est
  supprimé sans confirmation, les maquettes supprimées vont dans la corbeille.

## Decisions

- 2026-12-10 (propositions validées, plan) · Notes (N) ouvre le panneau Annotations pour lire : un clic sur le canevas sélectionne. Add on the canvas (A, rose quand actif) est le mode annoter ; Esc l'arrête, puis ferme le panneau. Pastille lavande : les notes dont le dernier mot est celui de l'agent. Une note résolue passe dans `annotations-done.json` (les anciennes versions l'ignorent) : section Done repliée, Show et Reopen (rouverte, l'agent la voit comme une nouvelle demande). Sans app d'agent, une ligne le dit (Look again). Versions : la description à côté du numéro, V / ⇧V, Set default · Describe · Delete en mots. Cartes : Delete en rouge avec la corbeille. Page illisible : la raison, Retry, Copy the error ; mise à jour ratée : la raison et Retry dans le toast. Raccourcis : liste complète sur deux colonnes ; ceux d'une touche marchent aussi après un clic sur un bouton. Anneau de focus des pastels à l'encre du logo ; en sombre, les touches à la couleur du texte. Mode sombre de Theme repris du code ; un test vérifie que les couleurs et rayons de `viewer.html` égalent ceux de la maquette. Codé dans `viewer.html`.
- 2026-12-09 (texte +4, Mockups plus petit) · Texte posé directement dans un conteneur à 8 du bord (`space.text` = 4, en plus de la marge) ; la vue Mockups devient un panneau centré de 960 de large, aussi haut que ses cartes ; liste des raccourcis en `List row` State=Static (texte à 4, rien à choisir).
- 2026-12-09 (notes a1–a4, plan des skills) · Titres de fenêtre identiques et en capitales (style `Heading`, `h2` dans le code), le compte (maquettes, appels de l'agent) en pastille à côté du titre ; le bouton d'envoi dit « Send to <app> ». Espacements et rayons liés aux variables de rôle (`radius.tile` → `radius.container`, `radius.control` → `radius.element`). Skills : `botgma-polish` fusionné dans `botgma-design-system`, `botgma-reorganize` dans `botgma` ; l'audit ne demande un composant que pour une structure répétée sur plusieurs écrans et signale les composants utilisés une fois.
- 2026-12-09 (demande : 4/8 au lieu de 8/12) · Conteneurs : marge 4, écart 4, rayon 12 ; titre → contenu 8 ; éléments rayon 8, texte à 8 de leurs bords ; barres de 36 px (marge 4, boutons 28) ; boutons à droite ou sur toute la largeur (Open a folder… de l'accueil, formats d'Export). Remplace la règle 8/12 ci-dessous.

Décisions plus anciennes (et celles remplacées) : `docs/decisions.md`.

## Open questions

- L'icône + du bouton « Note on the whole mockup » (note a11) : séparation non reproduite,
  à préciser (zoom, thème).
