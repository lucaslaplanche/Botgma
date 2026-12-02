# Plan

Le plan de l'agent pour cette maquette : d'abord la conception, puis la réalisation dans le
code de Botgma (`crates/botgma-core/src/viewer.html`). Cette maquette part de l'app telle
qu'elle est : la réalisation de chaque ligne est déjà faite, une annotation la repasse en todo.

Statut : todo · doing · review (à valider par toi) · done.

## 1. Conception

### Direction

Blocs + poignées (voir le brief, Ambiance). Couleurs : `color.ui`, `color.ink`,
`color.muted`, `color.line`, `color.subtle`, `color.void`, et celles du logo : `color.orange`,
`color.lavender`, `color.lime`, `color.blue`, `color.pink`, `color.handle` (et `color.fixed-ink`,
`color.logo-line`). Collection Theme : les thèmes de l'app (menu du logo, Theme), chacun en clair
et en sombre : light / dark (Botgma), minimal, catppuccin (Latte / Mocha), rose-pine (Dawn /
Main), tokyo-night (Light / Night), github (Light / Dark) (section Color themes de Desktop). Textes en JetBrains Mono : Body, Strong, Small, Title, Overline, Editor.

### Composants

| Composant | Variantes et états | Conception | Réalisation |
| --- | --- | --- | --- |
| Logo (ses couleurs sont celles du thème : variables dans le SVG) | — | review | done |
| Segment | Default, Hover, Active, Focus, Disabled | review | done |
| Dropdown | Default, Hover, Open, Focus, Disabled | review | done |
| Button (icône et raccourci optionnels) | Primary, Outline, Danger × Default, Hover, Focus, Disabled | review | done |
| Top bar (bouton de recherche : icône et ⌘K ; sélecteur de version après le nom du mockup) | Moodboard, Library, Screens, Empty | review | done |
| Actions bar (Annotate, Export) | Canvas, Annotating | review | done |
| Media bar | Screens | review | done |
| Corner (thème et zoom, sans grilles #) | — | review | done |
| Activity (logo et nom de l'agent, visible seulement quand un agent travaille) | Working | review | done |
| Agent logo (logos officiels ; robot générique pour les autres) | Claude, Codex, Cursor, Gemini, GitHub Copilot, Windsurf, Zed, Other | review | review |
| Direction card (l'écran type, le nom et une case à cocher pour choisir) | Default, Chosen | review | done |
| Direction sample (écran type : titres, texte, montants, badges, carte, champ, boutons, navigation) | A, B, C | review | done |
| Direction request (une piste de plus, style décrit ou non) | — | review | done |
| Menu item | Item, Checked, Unchecked, Chosen, Choice, Title, Update | review | done |
| Mockup card (logo GitHub quand le dossier est un dépôt GitHub) | Default, Hover, Current, New | review | review |
| Mockups dialog | — | review | done |
| Toast | Message, Action, Error | review | done |
| Pin | — | review | done |
| Note row (qui l'a écrite : son numéro à la couleur de sa pin et You ou le nom de l'agent IA ; où, texte, réponses, « … is on it », « Sent to … » et l'app d'agent qui l'a reçue ; sa version dans un tag qu'on change, dès que le mockup a des alternatives ; Show, Open thread, Send, Reply, Edit, Delete selon la note) | — | review | done |
| Kbd (une touche ; ⌘ en icône) | Letter, Enter | review | done |
| Search row | Default, Selected | review | done |
| Log row | — | review | done |

### Écrans

Desktop seulement (1440 × 900).

| Parcours | Écran | Appareils | Conception | Réalisation |
| --- | --- | --- | --- | --- |
| Mockups | Welcome (sans thème ni zoom) | Desktop | review | done |
| Mockups | Mockups | Desktop | review | done |
| Mockups | Mockups · delete | Desktop | review | done |
| Mockups | Drop a file (un .fig importé, des images ajoutées au Moodboard) | Desktop | review | done |
| Views | Moodboard | Desktop | review | done |
| Views | Screens | Desktop | review | done |
| Annotate | Annotate (bouton Note on the whole mockup, barre « Send to ‹app› · Send N notes », une seule liste, notes de l'utilisateur et de l'agent IA, une réponse de l'agent) | Desktop | review | done |
| Annotate | Annotate · new note (Add, et « Add and send to ‹app› » quand une app d'agent est installée) | Desktop | review | done |
| Annotate | Annotate · note (la bulle d'une épingle : auteur et calque, texte, réponses, Reply / Edit / Delete) | Desktop | review | done |
| Menus | Settings (Theme : Botgma, Minimal, Catppuccin, Rosé Pine, Tokyo Night, GitHub ; Light / dark : System, Light, Dark) | Desktop | review | done |
| Menus | Versions (New alternative…, Describe, Default puis les alternatives : tag, description, date, ✓ la version courante) ; Versions · new alternative (From, Description, Create) | Desktop | review | done |
| Menus | Export | Desktop | review | done |
| Menus | Agent activity | Desktop | review | done |
| Menus | Agent activity · agents | Desktop | review | done |
| Menus | Search | Desktop | review | done |
| Color themes | Annotate dans chaque thème, clair et sombre : Botgma, Minimal, Catppuccin, Rosé Pine, Tokyo Night, GitHub | Desktop | done | done |
| Directions | Moodboard · directions | Desktop | review | done |
| Directions | Moodboard · direction chosen | Desktop | review | done |
| Démarrage et aide | Moodboard · new project (accueil d'un projet vide : le prompt à donner à l'agent) | Desktop | done | done |
| Démarrage et aide | Agent at work (« Gemini · editing Mobile », note en cours avec un anneau lavande et « Gemini is on it ») | Desktop | review | done |
| Démarrage et aide | Shortcuts (?, les raccourcis de l'app, dans son ordre) | Desktop | review | done |
| Library | Library (Design system, Icons et Components sur une seule page, sans barre d'appareils ; 3 vues : Moodboard, Library, Screens) | Desktop | done | done |

### Revue

Ouvre chaque écran, épingle une annotation (N) sur ce qui doit changer, ou demande à l'agent
de changer le brief.
L'agent passe les lignes concernées en doing, change la maquette, puis les remet en review.

## 2. Réalisation

Tout ce que montre la maquette est codé (PR #22, #23, puis la branche
lucas/annotations-maquette-in-repo : logos des agents, logo GitHub des cartes, vue Brief
retirée). Une annotation repasse une ligne en todo.

### Pile

Rust, PrismSDK 0.7.1 : la page `crates/botgma-core/src/viewer.html` (CSS et script), les
commandes de `Shell::invoke` dans `crates/botgma-app/src/main.rs`. Les couleurs de la maquette
sont celles du `:root` de la page.

### Étapes

Chaque étape marche seule ; les colonnes Réalisation ci-dessus suivent le détail.

1. Tokens : reporter un changement de variable dans le `:root` de `viewer.html` (clair et
   sombre).
2. Composants : le CSS du bloc concerné.
3. Écrans : la vue ou le dialogue, avec son test (`mise run test` vérifie la page).
4. Données : une nouvelle commande va dans `Shell::invoke`, avec son test.
5. Tests et sortie : `mise run test`, `mise run lint`, une ligne dans le CHANGELOG, la PR.

## Questions

## Décisions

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
  (System, Light, Dark) dans le menu du logo, le logo aux couleurs du thème. Versions d'un
  mockup : le sélecteur après son nom garde le mockup comme nouvelle version ou revient à une
  version (les changements qu'aucune version ne garde sont gardés d'abord, « Before Version N »).
  Le panneau Plan (P) et le bouton Copy sont retirés (⌘C copie toujours en PNG).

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
  dans l'app) ; le menu du clic droit (Copy ID, Copy name, Add annotation…) est retiré ; le
  panneau Plan liste « What's left » (validé et codé).
- 2026-12-02 : la maquette rattrape l'app (v0.10.1) : les 12 raccourcis, le panneau Annotations
  avec ses onglets Yours et ‹agent› et « Note on the whole maquette… », la bulle d'une épingle
  (Annotate · note), le texte d'activité « ‹agent› · editing Mobile » (plus « is working »), et
  trois écrans qui manquaient : Copy, Layer menu, Drop a file. « Mockups · new mockup » n'est pas
  un écran : c'est la carte New du dialogue Mockups.
- 2026-12-01 (6e série) : Design system, Icons et Components ne font plus qu'une vue, Library
  (Design system et Icons à gauche, Components à droite, sans barre d'appareils) ; les anciennes
  maquettes y passent sans migration : l'app compose leurs trois pages à l'affichage.
- 2026-12-01 (5e série) : les quatre propositions sont validées et codées : carte « Start with
  the brief » sur le Moodboard d'un nouveau projet, panneau Plan (P), activité détaillée et note
  en cours (`annotations` action=start), raccourcis (?). Les × de l'app sont des icônes ; l'état
  git des dossiers est gardé 30 s.
- 2026-12-01 (4e série) : la vue Brief est retirée (ses documents étaient écrits par l'agent, pas
  dans l'app) ; brief.md et plan.md restent dans `botgma/brief/`, lus et écrits par MCP, et le
  Moodboard montre le brief. La pastille d'activité reconnaît aussi Gemini, GitHub Copilot,
  Windsurf et Zed (logos de Simple Icons) ; tout autre agent garde le robot générique (le
  monogramme a été essayé puis retiré). Une carte de maquette montre le logo GitHub quand son dossier est un dépôt
  GitHub. Le voile d'un dialogue passe sous le dialogue (Annotate · new note). La maquette est
  versionnée dans le dépôt de Botgma (`botgma/`).
- 2026-12-01 : étapes 1 à 4 codées (PR #22) ; la réalisation de chaque ligne passe en done.
- 2026-12-01 : l'agent résout (supprime) chaque annotation dès qu'il l'a faite, pas toutes à la
  fin : le panneau Annotations montre où il en est.
- 2026-12-01 : une piste se montre par son écran type seul, avec au-dessus son nom et une case à
  cocher pour la choisir ; le bouton de recherche suit le logo, au début de la barre du haut.
- 2026-12-01 (3e série) : pas de titre au-dessus des pistes ; les pistes et leurs écrans types
  restent dans le Moodboard, pas dans Screens ; les boutons montrent leur raccourci (Add ⌘↩,
  Ctrl+↩ hors macOS) ; New file… et New folder… ont leur icône ; l'arborescence a des marges
  réduites, la flèche dans la gouttière (icônes alignées) et pas de blanc au-dessus de la
  sélection ; la barre du haut a un bouton de recherche (icône et ⌘K, Ctrl+K hors macOS).
- 2026-12-01 (2e série d'annotations) : un écran type par piste, qui montre chaque style
  (titres, texte, montants, badges, carte, champ, boutons, navigation) ; « Another direction »
  prend un style ou une référence décrits par l'utilisateur ; les cartes de piste n'ont plus de
  mots-clés ; les symboles (✓, ×, +) sont des icônes, pas du texte (un glyphe de texte n'est pas
  centré dans sa boîte) et l'audit le signalera ; les images gardent une bonne qualité, l'app
  chargeant la taille adaptée au zoom ; Welcome n'a ni thème ni zoom ; le Brief range les
  documents dans des dossiers, comme l'explorateur de VS Code.
- 2026-12-01 : au moins trois pistes, d'autres à la demande (carte « Another direction », qui
  épingle une note pour l'agent) ; après le choix, les autres pistes et leurs exemples restent
  et on peut changer de piste ; la pastille d'activité n'apparaît que quand un agent travaille
  (son logo et son nom, plus d'état « idle ») ; une annotation faite est résolue, donc supprimée.
- 2026-12-01 : annotations a1–a5. L'éditeur n'a plus de barre (Save seul, en haut à droite) ;
  plus de bouton de grilles (#, touche G) ; la pastille d'activité montre le logo et le nom de
  l'agent (Claude Code, Codex, Cursor ; sinon son nom et une icône) et reste cachée sans
  agent ; au début d'un projet, l'agent propose des pistes graphiques dans le Moodboard, avec
  leurs exemples dans Screens.
- 2026-11-30 : la maquette reprend l'app telle qu'elle est ; les changements partent des
  annotations et du brief.
