---
name: botgma-figma
description: Bring a Figma design into Botgma — preferably from a .fig file (Figma "Save local copy"), else through the Figma REST API — then check and tidy the result. Use when the user asks to import, sync or convert a Figma design into Botgma, from a .fig file or a figma.com link.
---

# Importing from Figma

## Prefer a .fig file

A `.fig` file needs no API call (Figma limits REST calls to a few per month on Starter plans),
keeps **variables with their real names**, component properties, variants and linked instances.

Ways to get one:
- The user drops it on the Botgma app (or File › Import .fig File…), or into
  `~/.botgma/inbox/` while the app runs: it is imported automatically (moved to `inbox/imported/`, errors in `inbox/failed/`).
- The user downloads it: Figma → main menu → File → **Save local copy…**.
- If a browser tool is available and the user is signed in to Figma there, open the file URL,
  open the main menu (Figma logo), File → "Save local copy…", then find the newest `.fig` in
  the downloads folder.

Then: `import_figma {file: "/path/to/file.fig", name: "Kwitzy"}` (CLI: `botgma import <file.fig>`).

## Figma URL (fallback)

`import_figma {url: "https://www.figma.com/design/<key>/...?node-id=1-2"}` imports the file or
the page / frame in `node-id`. It needs a token saved once by the user with
`botgma figma-token` — never ask for the token in chat. Every response is cached in
`~/.botgma/figma-cache`; only pass `refresh: true` when the user changed the Figma file.
On a 429 error, tell the user how long Figma asks to wait and suggest the .fig route.

In code mode, the import and its first check in one `execute`:

```js
async () => {
  const report = await botgma.import_figma({file: "~/Downloads/Shop.fig"});
  return report + "\n" + await botgma.projects({action: "list"});
}
```

## After the import

1. Read the report: layers, components, linked / detached instances, variables, text styles,
   fonts installed, warnings.
2. `projects {action: "open"}` then `render` two or three key screens and compare them with
   what the user expects (or with Figma screenshots). Typical differences: emojis, fonts not on
   Google Fonts (warning), gradients other than linear/radial (approximated).
3. Tidy the tokens: with REST imports, bound variables are named `color.var-12-3` — rename them
   (`variables {action: "rename"}`) to meaningful names; .fig imports already have real names.
4. `components {action: "list"}` to see the imported mains, variants and props, so new screens
   can reuse them.
5. Pages named after a device (Mobile, Tablet, Desktop) become device pages; the components
   found on them move to the Components page: the section of the device they are specific to,
   else Shared (outside the sections) when several devices use them. The other Figma pages
   are kept as they are, and the missing standard pages are added: Inspiration, Design system and
   Icons (generated), Mobile / Tablet / Desktop. An import has screens, not their purpose:
   write `project.md` with the user (`brief {action: "write"}`), its key flows naming the
   imported screens, and the import in Decisions (the file, the date). Do not move Figma
   screens unless the user asks;
   new screens go to the device pages, in titled sections.
6. Tell the user where the maquette lives (`projects` action=list shows its folder) and what to check.
