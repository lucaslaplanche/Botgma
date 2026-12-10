# Older decisions

Décisions de `project.md` jusqu'au 2026-12-09, les plus récentes d'abord. Les décisions en cours sont dans `project.md`.

- 2026-12-09 (note a1, règle 8/12) · Espacement unique : 8 partout, 12 titre → contenu, rayon 16 pour les conteneurs, 8 pour les éléments, 4 pour les pastilles ; barres de 44 px (marge 8, boutons 28) ; plus de retrait de 12 pour le texte, tout s'aligne sur le bord de 8. Les bulles de réponse ont **Edit** et **Delete** en bas, après le texte. L'aperçu d'une maquette est son premier écran entier (contenu dans 480 × 360), dans le code (`viewer::thumb`) et dans la maquette (cadre Thumbnail des cartes).
- 2026-12-09 (notes a1–a2, tout au contenu) · Une règle pour tous les composants : contrôles rayon 8 (boutons marge 6 × 12, écart 6) ; un conteneur dont les contrôles touchent le bord à 4 (barres, toasts, lignes d'activité) rayon 12, à 8 (menus, panneaux, dialogues) rayon 16 ; tuiles et cartes dans un panneau rayon 8, texte à 12 de leur bord ; écarts 4 (barres), 8 (conteneurs), 12 (colonnes d'une ligne), 16 (entre les notes). Chaque composant prend la largeur de son contenu (w hug, avec minW / maxW) : seuls les écrans, la vue Mockups (cellules de grille) et le panneau Annotations (350, ses notes passent à la ligne) ont une largeur fixe ; un texte qui peut être long tient sur une ligne (ellipse) ou passe à la ligne sous maxW. Le champ de la note sur tout le mockup tient Cancel et Add à 8 de ses bords (marge 8, écart 8, rayon 12). Barre d'envoi : les listes à la largeur de leur valeur, Send prend le reste, la barre passe à la ligne plutôt que de couper. Moteur : un cadre au contenu réduit par maxW refait sa mise en page à cette largeur (avant, son texte débordait). `tailwind-v3` n'est plus exporté (MCP, CLI : erreur qui renvoie vers `tailwind`).
- 2026-12-09 (notes a1–a7, harmonie) · Code aligné sur la règle d'espacement et de rayons : l'anneau de focus se dessine à l'intérieur du contrôle (contour 2 px, `outline-offset: -2px`, comme les traits « inside » de la maquette) ; les dialogues prennent la largeur de leur contenu (max-content, 480 px au plus ; Search garde sa largeur fixe, un champ de dialogue fait 360) ; cartes de Mockups rayon 8 (16 − 8), compteurs marge 1 × 6 comme les tags. Welcome : un bento de 960 px au plus, haut comme ses tuiles, centré. Note sur tout le mockup : Cancel et Add dans le champ (marge 4, rayon 12) ; panneau vide : seulement son bouton (plus d'icône ni de texte). Versions : les lignes s'alignent sur le bord à 8 px comme les boutons (le titre reste à 20). Barre de la maquette : chaque partie à 20 px de la suivante (boutons fantômes marge 8, écart 4, 8 de plus avant Search). Export : plus de Tailwind 3 dans l'app (les agents gardent `tailwind-v3`). Codé dans `viewer.html`.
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

## Moved from project.md on 2026-12-09

- 2026-12-09 · La Library reste une vue, sans bouton (⌘K, « Library ») : les couleurs et styles de texte, puis les composants, sur un seul canevas, son nom enfoncé dans la barre des appareils. Icons et Inspiration sont des pages ouvertes depuis la recherche. Un nouveau projet s'ouvre sur sa première page d'appareil, avec la carte Describe tant que project.md est le modèle. Remplace la décision Library du même jour.
- 2026-12-09 · Le bouton Library quitte la barre des vues : son design system et ses références servent surtout à l'agent ; il s'ouvre par la recherche (⌘K, « Library ») et quand un nouveau projet s'y ouvre.
- 2026-12-08 · Plus de pistes graphiques dans le Library (note a10) : un agent propose un autre look en créant des versions, et le Library garde l'Inspiration (images de référence, Add images). Parcours « 2 · Direction » et composant Direction card retirés de la maquette. À reporter dans l'app (Inspiration, `brief` directions) et dans les skills quand on le code.
- 2026-12-08 · Espacements et arrondis identiques partout (notes a6, a8, a9) : toute tuile, panneau ou dialogue a une marge de 8 et un rayon de 16 ; ce qui a un fond ou un bouton pleine largeur va à 8 du bord (rayon 8), le texte est à 20 (8 + 12, cadre `Inset` ou `Intro` quand il faut) ; une tuile de texte seul a une marge de 20. Lignes de liste et notes : marge 12 ; boutons côte à côte : écart 8 ; actions d'une note alignées à gauche, Delete en icône corbeille comme pour les versions.
- 2026-12-08 · Mode compact, mise à jour (note a4) : la barre ne montre que le logo ; l'état passe par un toast en bas à droite (téléchargement, à jour, échec).
- 2026-12-08 · Colonne gauche (alternative 1 Bento) : toutes les tuiles ont une marge de 8 ; les blocs et boutons pleine largeur vont de bord à bord à 8, les textes, pastilles et lignes sont à 20 (8 + 12, comme le texte dans Library et Screens). Project, Versions et Agent (Idle) suivent la même règle. Réglé dans le chat.
- 2026-12-08 · Arrondis (alternative 1 Bento) : une seule échelle par rôle, `radius.tile` 16 (tuiles), `radius.card` 12 (barres compactes, panneaux flottants : Activity, Hint, New note), `radius.inner` 8 (blocs dans une tuile de marge 8, ex-`radius.lg`), `radius.control` 8 (boutons, champs, sélecteurs ; était 10), `radius.small` 4 (badges, Kbd, images, contours de sélection ; était 6). Pastilles rondes en `radius.full`, `radius.block` (11) supprimé, plus aucune valeur brute. Pourquoi : coins imbriqués = rayon extérieur moins la marge (16 − 8 = 8, 12 − 4 = 8). Réglé dans le chat.
- 2026-12-08 (chat, alternative 1 « Bento ») : Library réduite à 30 composants réutilisables. Les parties d'écran communes sont des composants (Sidebar, Panel, Mockup page, Compact bars, Mockups view, Confirm dialog, Search field) : un écran ne garde que ses différences, en overrides imbriqués (ex. `"Agent": {variant: {State: "Done"}}`), et un changement du main se propage à tous les écrans. List row remplace Search row et Shortcut row (Trail=Text|Keys, State) ; les pistes graphiques sont des images (`assets/direction-*.png`) dans Direction card. Nouveaux états : Agent tile Done, Export tile Selection=None, Mockup card Missing (Locate…), Annotations tile Writing (note sur toute la maquette). 73 écrans, chacun en Bento et en compact (sauf Welcome). Proposition à valider ; pas encore codé.
- 2026-12-08 (chat, alternative 1 « Bento ») : Project tile : Mockups (M) et Compact (⌘\) en boutons pleine largeur, l'un sous l'autre (écart 8 pour que la tuile Agent tienne). Revue d'ensemble : les anciens composants à barres inutilisés sont retirés de l'alternative (Top bar, Actions bar, Activity, Corner, Media bar, Menu item, Mockups dialog, Dropdown, Segment, Text field, Version button, Version row, Direction request, ancienne Direction card) ; nouveaux composants Direction card (Default / Chosen, style Bento), Shortcut row (Key) et Call row (Latest) ; `$radius.lg` = 8 (cases dans une tuile, boutons des barres compactes).
- 2026-12-08 (chat, alternative 1 « Bento ») : toasts à 8 px du bas (en bas au centre du canevas en Bento, en bas à droite sur la ligne de la barre de l'agent en compact, 40 px de haut). Passer de Bento à compact et retour : ⌘\, le bouton « ⌘\ » du Project tile (à côté de Mockups, raccourci affiché), le bouton « Bento ⌘\ » de la barre d'actions compacte, ou la commande de ⌘K (Search trouve aussi les commandes avec leur raccourci : Compact mode / Bento tiles). Nouveaux états, en Bento et en compact : l'agent propose un écran (`show` → toast Show), maquette illisible (fichier et ligne, rien de perdu), mise à jour ratée. Toast Action : prop `actionShortcut`. Proposition à valider ; pas encore codé.
- 2026-12-08 (chat, alternative 1 « Bento ») : chaque écran Bento d'une maquette ouverte a sa version compacte, dans une section « · Compact » sous la section de son parcours (24 écrans ; Welcome n'en a pas : aucune maquette ouverte). En compact, la Library et Mockups prennent la fenêtre sous les barres (barre des vues : variante View=Library), Annotations s'ouvre à droite, Export et Versions (clic sur l'étiquette de version) s'ouvrent sous leur barre, l'activité de l'agent au-dessus de sa barre. Proposition à valider ; pas encore codé.
- 2026-12-08 (chat, alternative 1 « Bento ») : l'alternative ne garde que des écrans Bento, rangés par parcours dans la page Desktop : 1 · Start (Welcome, dépôt de fichier, Library d'un nouveau projet, Mockups, suppression, page vide), 2 · Direction (trois pistes, piste choisie), 3 · Follow the agent (Library, Screens clair et sombre, activité de l'agent), 4 · Annotate (mode Annoter, nouvelle note, note choisie, modifier sa réponse), 5 · Versions and export (nouvelle alternative, suppression, format de ⌘C), 6 · Search, shortcuts, update, 7 · States, 8 · Compact. Les écrans à barres restent dans la version par défaut. Note row gagne la prop `selected` (note choisie depuis son épingle). Proposition à valider ; pas encore codé.
- 2026-12-08 (chat, alternative 1 « Bento ») : tous les retours de l'app ont leur écran (section Bento · States : toast message, Undo, en cours, erreur, page vide, dépôt de fichier, confirmation de suppression) et un seul composant Toast en tuile encre, pastille de couleur par type (Message citron vert, Action orange, Progress bleu, Error rouge ; l'erreur reste jusqu'à × ou Esc, son texte se copie), 480 px au plus, en bas au centre du canevas. Annotations tile gagne l'état Empty. Mode compact (section Bento · Compact) : ⌘\ depuis la tuile Project, le canevas prend toute la fenêtre et les tuiles deviennent quatre petites barres arrondies (maquette et recherche, vues, Annotate / Export / retour Bento, agent au travail en bas à gauche) ; Annotations s'ouvre par-dessus à droite (N). Proposition à valider ; pas encore codé.
- 2026-12-08 (notes a1–a5, alternative 1 « Bento ») : raccourci affiché sur chaque bouton qui en a un (T sur clair / sombre, Esc sur Cancel, ⇧⌘O sur Open a folder…). Tuile Agent faite seulement de cases ; la première, encre sur citron vert, dit qu'il travaille (loader, point, « Working · 4 min »). Logo sans poignée, couleurs plus vives (`color.logo.*`), à côté du titre sur Welcome, sans « Up to date ». Tous les boutons font 28 px ; couleur par type d'action : Primary (citron vert) l'action principale, Outline (gris) les autres, Agent (lavande) ce qui part à l'agent (Reply, Send), Soft danger (rouge pâle) Delete ; composant Button, variantes Type × State ; les actions d'une note sont des instances de Button et passent à la ligne quand elles manquent de place.
- 2026-12-08 (chat) : une maquette s'ouvre par défaut sur la vue Screens, sur le premier appareil qui a des écrans (Mobile, puis Tablet, puis Desktop), qu'on l'ouvre depuis Mockups, un dossier ou au lancement ; sans aucun écran, elle s'ouvre sur la Library (carte Describe the project). Remplace « un nouveau projet s'ouvre sur sa Library ». Pas encore codé (`showOpened` dans `viewer.html`, docs/app.md).
- 2026-12-08 (notes a1–a2 et chat, alternative 1 « Bento ») : la fenêtre n'a plus de barre de titre ; ses boutons (fermer, réduire, plein écran) sont en haut de la première tuile de la première colonne (Project, ou Botgma sur Welcome), une ligne qui déplace la fenêtre (variables `color.window-*`). Case Screens : les appareils prennent toute la largeur, l'appareil affiché le double avec son nom, un appareil sans écran n'apparaît pas. Tuile Agent : ce qu'il fait, puis des cases (Screen et calque, Version, Notes avec barre, Changed, Calls) et le dernier appel.
- 2026-12-08 (notes a1–a3 sur l'alternative 1 « Bento », réserve acceptée dans le chat) : la tuile Agent montrera calque, écrans changés, appels et durée ; il faudra ces champs dans l'état `agent` du serveur MCP. Vue Mockups (M) : la tuile du canevas liste les maquettes en grille de cartes sans bordure (la maquette ouverte en jaune, × au survol, carte « New or existing folder… »), Esc ou M revient au canevas ; écran Bento · Mockups. Versions : Set default et Delete (icône) seulement sous l'alternative affichée, les autres se choisissent d'un clic.
- 2026-12-08 (notes a1–a8 sur l'alternative 1 « Bento ») : logo calé à gauche de la tuile Project, Search plus large. Tuile Versions alignée sur les bords, Set default et Delete sous une alternative. Tuile Agent : version, écran et calque visés, notes faites sur le total (barre), écrans changés, appels et durée, deux derniers appels (il faudra ces champs dans l'état `agent` du serveur MCP). Export : un choix de ce que copie ⌘C (PNG, WebP, SVG). Notes : leurs actions sont des boutons pleins ; barre d'envoi sans « Send to », la liste des apps à la hauteur du bouton.
- 2026-12-08 (notes a1–a3 sur l'alternative 1 « Bento ») : colonne de gauche 224 → 200 px ; les appareils de la case Screens deviennent des icônes (le nom seulement sur l'appareil affiché) ; Search prend toute la largeur restante à côté du logo. Logo Bento : le B en cinq tuiles arrondies séparées, sans contour, la poignée vectorielle gardée (composant Logo).
- 2026-12-08 (notes a1–a4 sur l'alternative 1 « Bento ») : boutons sur `color.button` (plus foncé que `color.subtle`, survol `color.button-hover`) ; colonne de gauche 264 → 224 px. Plus de zoom à l'écran (trackpad, + / - / 0 / 1) ni de barre sur le canevas : Mobile · Tablet · Desktop et clair / sombre sont dans la case Screens (composant Views tile). Export dit ce qu'il exporte : la sélection (nom, page, taille, mode, PNG et WebP à 3×) et les tokens (nombre de variables et de styles). Épingles en bulle (coin bas gauche pointu), sans bordure, détachées par un anneau couleur du canevas ; jaunes (You) ou lavande (Agent) ; plusieurs notes au même endroit s'alignent côte à côte, au-delà de trois une épingle +N (composant Pin, variantes By).
- 2026-12-08 (note a1, réponse « oui et oui », puis le chat) : dans l'alternative 1 « Bento », la tuile Agent reste visible au repos (état Idle) et la tuile Annotations est toujours ouverte. Plus de bordure sur les éléments : les tuiles se détachent du fond par leur surface, les boutons Outline prennent `color.subtle` (survol `color.void`), les touches, tags et bulles de réponse un fond plein ; seul le focus garde une bordure (`color.line-strong`), et les épingles leur contour. On peut changer sa réponse à une note : Edit reply sous la bulle, qui devient un champ (Save ⌘↩, Cancel) ; écran Bento · Annotate · edit reply, composant Note row (props `canEditReply`, `editingReply`, `replyShown`). Pas encore codé.
