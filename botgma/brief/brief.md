# Brief

Botgma, l'app de bureau où l'on regarde les maquettes qu'un agent IA dessine. Cette maquette
reprend l'interface de l'app (`crates/botgma-core/src/viewer.html`) : demande un changement à
l'agent ou annote un écran, et il change la maquette, puis le code.

## Problème et objectif

Concevoir une app avec un agent sans passer par Figma : l'agent dessine par le serveur MCP,
l'utilisateur voit le résultat en direct, le commente par des annotations et pilote le projet
par le brief et le plan que l'agent tient dans `botgma/brief/`.

Ça marche quand :

- on passe d'une idée à des écrans validés sans quitter l'app ;
- chaque remarque devient une annotation que l'agent résout ;
- le plan dit où en sont la conception et la réalisation.

## Utilisateurs

Un développeur ou un designer qui travaille avec un agent (Claude Code, Codex, Cursor), la
fenêtre de Botgma à côté du terminal ou de l'éditeur.

## Parcours clés

1. Ouvrir un dossier de projet : Botgma y crée `botgma/` ; je dis à l'agent ce que je veux
   construire, il l'écrit dans `brief.md`.
2. Relire le plan de l'agent (`plan.md`, dans mon éditeur) et répondre à ses questions.
3. Choisir une piste graphique : l'agent en propose au moins trois (d'autres à la demande) dans le Moodboard (palette, polices,
   mots-clés, un écran d'exemple), avec leurs exemples d'écrans dans Screens ; la piste choisie
   devient le design system. Botgma aide à concevoir le projet, pas seulement à le montrer.
4. Suivre le travail de l'agent : Moodboard, Design system, Icons, Components, Screens, et la
   pastille d'activité en bas à gauche : le logo et le nom de l'agent (Claude Code, Codex,
   Cursor, Gemini, GitHub Copilot, Windsurf, Zed ; les autres, un robot générique), seulement
   quand un agent travaille.
5. Annoter un écran (N) ; l'agent corrige et résout l'annotation.
6. Exporter : tokens (Tailwind, CSS, JSON), sélection en PNG, PDF ou SVG.
7. Changer de maquette, en créer, en supprimer, changer de dossier.
8. Mettre à jour l'app depuis le menu du logo.

## Périmètre

- Première version : tout ce qui précède, en clair et en sombre, avec les réglages Compact
  buttons, Thin borders et Hide the buttons.
- Plus tard : à décider avec les annotations sur cette maquette.
- Pas prévu : éditer les calques à la souris (l'agent édite, l'app montre et annote).

## Contenu et données

- Maquette : le dossier `botgma/` du projet (`maquette.json`, `pages/`, `brief/`, `assets/`),
  versionné avec le code (chemin, branche, et le logo GitHub quand le dépôt y est).
- Pages : Moodboard, Design system, Icons, Components (groupes Shared, Mobile, Tablet,
  Desktop), Mobile, Tablet, Desktop (sections de scénarios).
- Documents du brief : `brief.md`, `plan.md` et les autres `.md`, lus et écrits par l'agent
  (pas de vue dans l'app : on les ouvre dans son éditeur).
- Annotations : un texte, un calque ou un point, numérotées.
- Activité : le logo et le nom de l'agent (« Claude Code is working »).
- Pistes graphiques : nom, mots-clés, palette, polices, un écran d'exemple par piste.
- Exemple réel : la maquette Kwitzy (26 écrans, 3 appareils).
- Vides : aucune maquette (bienvenue), page vide, aucune annotation, aucun agent.
- Erreurs : suppression impossible, import .fig raté.

## Règles

- La vue ne bouge jamais toute seule : `show` propose un raccourci.
- L'app n'a pas d'annuler : l'agent annule avec `history`.
- Supprimer une maquette la met dans la corbeille de Botgma, après confirmation.

## Plateformes

App de bureau : macOS (Apple Silicon, Sonoma et plus) et Linux. Une seule taille de maquette :
Desktop, 1440 × 900. Interface en anglais.

## Contraintes

- PrismSDK : une page web (`viewer.html`) dans une fenêtre native ; les commandes passent par
  `window.botgma.invoke`.
- WCAG 2.2 AA : texte ≥ 4.5:1, bordures ≥ 3:1, focus toujours visible, cibles ≥ 24 px,
  `prefers-reduced-motion` respecté.
- Clair et sombre.

## Ambiance

« Blocs + poignées » : l'interface est dessinée comme le logo. Chaque barre est un bloc de
segments sous un seul contour encre, arrondi dehors et carré dedans ; le segment actif prend
une couleur du logo (rose, orange, lavande, citron vert, bleu) ; les épingles reprennent la
poignée vectorielle jaune ; la sélection est un simple contour encre, sans poignées (un calque
ne se redimensionne pas dans l'app). Police JetBrains Mono partout. À éviter : les ombres,
les dégradés, les cartes dans des cartes.
