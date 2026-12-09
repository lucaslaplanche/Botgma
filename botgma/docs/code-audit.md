# Audit du code — 2026-12-08

Lecture seule de `main` (326910e, v0.17.1), en quatre relectures : la page `viewer.html`, le
moteur `botgma-core`, la CLI et le serveur MCP `botgma-cli`, l'app `botgma-app` avec la mise
à jour, la CI et les scripts. Chaque point a été confirmé en lisant le code autour ; les
scénarios sont déduits du code, pas reproduits (sauf le n° 20, vu au rendu). Rien n'est corrigé :
chaque lot plus bas peut devenir une PR.

Légende : 🔴 bug · 🟠 robustesse, sécurité, accessibilité · 🟡 performance · ⚪ simplification.

## À faire d'abord

1. **Écritures concurrentes** (n° 1–3) : l'app et le serveur MCP réécrivent les mêmes fichiers
   sans verrou ; une note, une sélection ou une modification d'agent se perd sans erreur.
2. **Erreur de lecture prise pour un fichier vide** (n° 4–6) : un fichier illisible un instant
   est réécrit vide, avec les notes, une page ou le registre des maquettes.
3. **Bulle de note sur la mauvaise maquette** (n° 7) : Delete dans une bulle restée ouverte
   supprime la note de même numéro de l'autre maquette.
4. **`history` annule sur une action inconnue** (n° 11) : `history({action: "list"})` annule.
5. **Aucune CI sur les PR** (n° 22) : ni tests ni clippy avant `main`.
6. **Publication non rejouable** (n° 21) : une release du tap ratée après le tag n'est jamais
   publiée, même en relançant le workflow.

## 🔴 Bugs

### Données et fichiers

1. `annotations.rs` (`add`, `change`, `mark_sent`), `store.rs:760` (`config.json`),
   `store.rs:1364` (`state.json`), `botgma-app/src/main.rs:310-360` — lire, modifier, réécrire
   sans verrou, alors que l'app (fil principal et arrière-plan) et chaque serveur MCP (autres
   processus) écrivent les mêmes fichiers. L'agent résout une note pendant que tu réponds :
   une des deux modifications disparaît. **Correctif** : un helper `with_file_lock(path, f)`
   (`std::fs::File::lock`, std ≥ 1.89) autour de chaque lire-modifier-écrire.
2. `store.rs:1119` (`save`) — aucune vérification que la maquette a changé sur disque depuis
   sa lecture (`versions::become_version` le fait). Deux sessions d'agent sur une maquette, ou
   un changement de version dans l'app pendant un `add` qui télécharge des images (jusqu'à
   60 s, `tools.rs` : `import_assets` entre `load_project` et `save`) : l'écriture la plus
   ancienne écrase l'autre. **Correctif** : `save` reçoit le mtime de lecture et refuse s'il a
   changé ; importer les images avant `load_project`.
3. `state.json` (`store.rs:1364`) — l'app y écrit la sélection à chaque rafraîchissement
   (`viewer.html:1254`, `:1293`, même sans changement), le serveur MCP l'agent 1 à 4 fois par
   appel (`mcp/mod.rs:220-226`). L'un écrase l'autre : `selection` répond « nothing
   selected ». **Correctif** : un fichier par écrivain (`agent.json`, `selection.json`), et
   n'écrire que ce qui change.
4. `annotations.rs:102` — `load` rend une liste vide pour toute erreur, pas seulement
   `NotFound` ; un `annotations.json` illisible un instant (iCloud, EIO) est réécrit avec la
   seule nouvelle note. **Correctif** : vide pour `NotFound`, erreur sinon (comme
   `versions::read_index`).
5. `store.rs:1037` — même défaut pour une page : illisible, elle se charge vide et le prochain
   `add` la réécrit avec un seul calque.
6. `store.rs:696`, `:760` — un `config.json` mal formé (virgule en trop) est lu vide, puis
   `set_config` le réécrit avec une seule clé : le registre `projects` et `workspace`
   disparaissent. **Correctif** : refuser d'écrire un fichier qui existe mais ne se lit pas.

### Page de l'app (`viewer.html`)

7. `:2020-2050`, `:1682` — la bulle d'une note (`#pin-pop`) ne se ferme ni au changement de
   maquette ou de page, ni au clic ailleurs ; les ids de notes (`a3`) sont numérotés par
   maquette, donc Delete ou Edit agit sur la note a3 de l'autre maquette. **Correctif** :
   `closePin()` dans `loadPage` quand le projet ou la page change, au `pointerdown` dehors, et
   garder le projet dans `openPin`.
8. `:1336` — le `return` sur un `SELECT` passe avant le piège à Tab : dans « New
   alternative » (focus sur `#version-from`), Tab sort du dialogue et M, N, T agissent
   derrière le voile. **Correctif** : tester `SELECT` après le piège.
9. `:1082`, `:1139`, `:3005-3021` — une erreur de `/api/page` est ignorée alors que `current`
   a déjà changé : l'ancien dessin reste, mais une note ou un export part dans la nouvelle
   maquette ; un fetch raté au démarrage empêche `connect()`, plus aucun événement en direct.
   **Correctif** : remettre l'ancien `current` et `fail("Could not open …")` ; `connect()` dans
   un `finally`.
10. `:2247`, `:2441` — `switchVersion` ne renvoie pas la promesse de `changeVersion` : Show
    cadre avant le changement de version. **Correctif** : `return changeVersion(...)`.

### Serveur MCP (`botgma-cli`)

11. `mcp/mod.rs:520` — `undo = action != "redo"` : `history({action: "list"})` ou `"Redo"`
    annule le dernier appel. **Correctif** : n'accepter que `undo` et `redo`.
12. `mcp/tools.rs:925-947` — `add` accepte `parent: "Mobile"` (nom de page) mais `prepare_nodes`
    et `place_new` cherchent par id : écran sans la largeur de l'appareil, posé sur les autres,
    et `parent: "Inspiration"` écrit dans une page générée. **Correctif** : traduire `parent`
    en id de page (`page_index`) au début de `add`, `move`, `duplicate`.
13. `botgma-cli/src/main.rs:49-55` — le thread d'import partage le `Store` (et `chosen`) du
    serveur ; importer un `.fig` appelle `set_active`, et les appels suivants de l'agent sans
    `project` partent dans la maquette importée. **Correctif** : un `Store` propre au thread.
14. `mcp/mod.rs:487-494` — `delete` échoue en entier quand un id est l'enfant d'un autre id du
    même appel (« node 'n5' not found »). **Correctif** : ignorer les ids déjà retirés avec
    leur parent.
15. `mcp/tools.rs:678-691` — `set_device` ne reconnaît que les écrans écrits avec
    `"type": "frame"` ; les écrans sans `type` gardent leur largeur. **Correctif** : réutiliser
    `rules::is_screen_candidate` et `enforce_screen`.
16. `mcp/tools.rs:481-496` — `projects create` sur le dossier d'une maquette existante la
    renomme, répond « created » et active `"p1"` écrit en dur. **Correctif** : erreur, ou
    se comporter comme `open`, et `pages[0].id`.

### App et publication

17. `botgma-app/src/main.rs:240` — `poll()` qui panique en tenant le `Mutex` l'empoisonne ;
    ensuite `unwrap_or_default()` rend une liste vide à chaque tick : plus aucune mise à jour en
    direct jusqu'au redémarrage. **Correctif** : `unwrap_or_else(PoisonError::into_inner)`.
18. `store.rs` (753, 765, 775, 1022, 1064, 1185, 1218, 1268, 1374, 1385), `text.rs:131`, `:178` —
    même défaut : `.lock().unwrap()` panique après une panique attrapée par `guarded`.
    **Correctif** : un helper `lock()` commun (ailleurs : `unwrap_or_else(PoisonError::into_inner)`).
19. `store.rs:342`, `:573` — `next_id` vaut 0 par défaut et n'est jamais comparé aux ids
    existants : une `maquette.json` sans ce champ ou un merge git de deux branches donne deux
    `n57` ; `history.rs:43-51` perd alors un calque à l'annulation. **Correctif** : dans
    `migrate`, porter `next_id` au plus grand suffixe existant.
20. Moteur de mise en page — une instance positionnée en absolu (`x: "center"`, `bottom`) dont
    le composant a `maxW` et un texte `w: "fill"` garde son texte sur une ligne coupée au lieu
    de le faire passer à la ligne (vu sur le toast d'erreur de Bento · Toast · error ; le
    composant seul passe bien à la ligne). **Correctif** : dans `place_abs`, refaire la mise en
    page des enfants avec la largeur bornée par `maxW`.
21. `scripts/publish.sh:33-41`, `release.yml:36-44` — le tag est poussé avant la release du
    tap ; si celle-ci échoue (`TAP_TOKEN` expiré), relancer ne publie rien (tag existant,
    Unreleased vide) et les apps installées ne voient jamais la version. **Correctif** : décider
    sur l'existence de la release `botgma-vX.Y.Z` du tap, et rendre `publish.sh` idempotent.

## 🟠 Robustesse, sécurité, accessibilité

22. `.github/workflows/` — seul `release.yml` existe : rien sur les PR, tests seulement à la
    release (macOS), Linux compile sans tester, clippy jamais ; `mise run lint` sans
    `-D warnings`. **Correctif** : `ci.yml` sur `pull_request` (`mise run test`, clippy
    `-D warnings`).
23. `release.yml:92-95` — sans le secret `BOTGMA_CODESIGN_P12`, le workflow publie un build
    signé ad hoc : chaque utilisateur redonne ses permissions macOS. **Correctif** : échouer
    sur `main`.
24. `fig.rs:278-284` — `Vec::with_capacity(n)` borné seulement par les octets restants (jusqu'à
    1 Gio décompressé) : un `.fig` piégé fait tomber l'app au dépôt. **Correctif** :
    `with_capacity(n.min(4096))` et un plafond de valeurs décodées.
25. `bridge.js:41-52`, `botgma-app/src/main.rs:50` — tout fichier déposé est lu en mémoire et
    écrit dans `/tmp` avant tri (un `.mp4` de 4 Go) ; les inutilisés restent jusqu'au
    lancement suivant. **Correctif** : filtrer les extensions avant l'envoi, `forget_dropped`
    sur les autres.
26. `store.rs:1021-1026` — le cache ne regarde que le mtime de `maquette.json` : après un
    `git pull` qui ne change que `pages/*.json`, le serveur sert et réécrit des pages
    périmées. **Correctif** : comparer aussi le mtime des pages.
27. `mcp/code_mode.rs:146-148` — le temps des outils n'est pas compté et rien ne borne la
    durée totale d'un `execute` : 200 `add` avec images distantes bloquent le serveur.
    **Correctif** : plafond total (120 s) vérifié entre les appels.
28. `viewer.html:1375` — Esc ferme tout d'un coup et efface toujours la sélection, contrairement
    au commentaire. **Correctif** : un niveau par Esc ; la sélection seulement si rien n'est
    ouvert.
29. `viewer.html:2195`, `:823`, `:849`, `:2357` — chaque modification d'agent reconstruit les
    listes (notes deux fois, vues, versions) : le focus retombe sur `body` (WCAG 2.4.3).
    **Correctif** : ne reconstruire que ce qui change, ou rendre le focus au même élément.
30. `viewer.html:160` — focus en `--ink` : en sombre, crème sur les fonds pastel (≈ 1,05:1),
    invisible (WCAG 1.4.11, 2.4.7). **Correctif** : `outline-color: var(--on-pastel)` sur ces
    fonds.
31. `viewer.html:437` — `code` dans les réponses : #2563eb sur #f0ede5 = 4,42:1 (< 4,5:1).
    **Correctif** : #1d4ed8.
32. `viewer.html:2641` — `cli_command` sans `catch` : en échec, jamais retenté, et « Copy the
    command » copie une chaîne vide. **Correctif** : remettre `commandShown` à faux et `fail()`.
33. `skills.rs:152-156` — `add_hook` lit un `settings.json` illisible comme `{}` et le réécrit
    avec le seul hook ; `write_atomic` remplace un lien symbolique par un fichier.
    **Correctif** : erreur pour toute lecture ratée autre que « absent ».
34. `botgma-app/src/main.rs:48` — `serve` ne vérifie pas `req.origin()` (la doc de Prism le
    demande avant `POST /__drop`). Sans risque aujourd'hui (pas d'iframe). **Correctif** :
    refuser hors `app://main`.
35. `botgma-app/src/main.rs:686-696`, `agent_apps.rs:290` — sous Linux, `xdg-open` et le
    terminal lancé ne sont jamais attendus : processus zombies. **Correctif** : un thread qui
    fait `child.wait()`.

## 🟡 Performance

36. `botgma-app/src/main.rs:279-342` — `set_selection` et les 5 commandes de notes lisent et
    écrivent sur le fil principal : un projet dans iCloud gèle la fenêtre. **Correctif** :
    `Shell::later`.
37. `botgma-app/src/main.rs:225-253` — le disque est interrogé 4 fois par seconde, fenêtre
    cachée comprise (registre, `state.json`, un `stat` par projet, workspace). **Correctif** :
    moins souvent sans focus, ou FSEvents.
38. `mcp/tools.rs:845-847`, `:1114` — chaque `add`, `update`, `duplicate` refait le rendu
    complet des pages touchées pour filtrer des warnings. **Correctif** : rendre les seuls nœuds
    touchés.
39. `mcp/mod.rs:395` — `load_project` copie toute la maquette même pour les outils en lecture
    (`get_tree`, `render`, `audit`, `code`…). **Correctif** : `load_shared`.
40. `layout.rs:28`, `store.rs:446-465` — `Ctx::new` clone variables, styles et chaque composant
    deux fois à chaque rendu ou vignette. **Correctif** : `Arc<Value>`, ou la `Library` en
    cache avec le projet.
41. `viewer.rs:261` (`themed`) — en clair ou sombre forcé, chaque `/api/page` clone tout le
    projet pour changer `page.modes`. **Correctif** : passer les modes au rendu.
42. `viewer.html:971-984`, `:1405` — `cull` parcourt tous les `[data-id]` (13 000 sur une
    grosse page) avec `closest()` à chaque `commit`. **Correctif** : parcourir
    `svgEl.children`.
43. `viewer.html:914`, `:765`, `:2733` — `apply()` à chaque événement wheel / pointer, et trois
    écouteurs `resize` qui relancent tout plus `window_chrome`. **Correctif** :
    `requestAnimationFrame` et un seul écouteur temporisé.

## ⚪ Simplification et cohérence

44. Messages d'erreur : `fail(`${err}`)` sans contexte (`viewer.html:2117`, `:2253`, `:2278`),
    « X failed » et « Could not X » mélangés, point final variable. **Correctif** : un helper
    `failed(what)` → `Could not ${what}: …` partout (les écrans Bento · Toast suivent cette
    forme).
45. Arguments ignorés sans message : `render.background` sans `id`, `export` qui écrit du PNG
    dans un `.pdf` quand `format` contredit l'extension, `annotations update` / `reply` qui ne
    lisent que `ids[0]` (`mcp/tools.rs:1165`, `:1199`, `:163`, `:170`). **Correctif** : erreur
    ou avertissement.
46. Doublons : Show des notes qui refait `goTo().run` (`viewer.html:2245` / `:2838`),
    `visibleBounds` / `contentBounds` (`:866`, `:887`), cache de `thumb` et `serve_resized`
    (`viewer.rs:476`, `:689`). **Correctif** : réutiliser `goTo`, un helper
    `replace_cached(dir, prefix, file, bytes)`.
47. Tests : aucun ne passe par `Shell::invoke` (`botgma-app/src/main.rs:273-517`), et
    `viewer_check.rs:93` ne voit pas `app.invoke(command, …)` (`viewer.html:2433`).
    **Correctif** : sortir les commandes rapides dans une fonction pure testable ; `invoke`
    avec des littéraux.

## Ce qui va bien

- Mise à jour : signature minisign vérifiée sur toute l'archive avant de la dépaqueter,
  téléchargement incomplet refusé, pas de retour en arrière possible, remplacement par
  `rename` avec remise en place de l'ancien bundle en cas d'échec, `latest.json` poussé en
  dernier.
- Aucun `cx.background` nu dans l'app : tout passe par `guarded`.
- `unwrap`, découpages de texte, récursion et parseur `.fig` déjà bien protégés dans le moteur ;
  pas de code mort trouvé (CSS, JS et fonctions publiques).

## Lots proposés (une PR chacun)

| Lot | Points | Taille |
| --- | --- | --- |
| Fichiers sûrs : verrou, `NotFound` seul, `save` qui refuse une maquette changée, `next_id`, `lock()` | 1–6, 17–19, 26 | moyenne |
| MCP : `history`, `parent` par nom, `delete`, `set_device`, `projects create`, import, arguments ignorés, durée d'`execute` | 11–16, 27, 45 | moyenne |
| Page : bulle, Tab, erreurs de chargement, Show, Esc, focus, contrastes, messages | 7–10, 28–32, 44 | moyenne |
| CI et publication : `ci.yml`, publication rejouable, signature obligatoire | 21–23 | petite |
| Performance : fil principal, sondage, rendus, clones | 36–43 | moyenne |
| Divers : `.fig` piégé, dépôt de fichiers, hook, origine, zombies, maxW en absolu, tests | 20, 24–25, 33–35, 46–47 | moyenne |
