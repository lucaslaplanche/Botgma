// Checks the app's pages, viewer.html and present.html (mise run test, also on CI):
// - each script parses,
// - every element the script looks up with $("id") exists in the HTML,
// - every Tauri command it invokes is registered by the desktop app.
import { readFileSync } from "node:fs";

const read = (path) => readFileSync(new URL(path, import.meta.url), "utf8");
const app = read("../crates/botgma-app/src/main.rs");
const handler = app.match(/generate_handler!\[([^\]]*)\]/);
if (!handler) throw new Error("botgma-app main.rs: no generate_handler!");
const commands = new Set(handler[1].split(",").map((c) => c.trim()).filter(Boolean));

const errors = [];
for (const name of ["viewer.html", "present.html"]) {
  const html = read(`../crates/botgma-core/src/${name}`);
  const start = html.indexOf("<script>"), end = html.lastIndexOf("</script>");
  if (start < 0 || end < start) throw new Error(`${name}: no <script> block`);
  const script = html.slice(start + "<script>".length, end);
  new Function(script);

  const ids = new Set([...html.slice(0, start).matchAll(/\sid="([^"]+)"/g)].map((m) => m[1]));
  for (const [, id] of script.matchAll(/\$\("([^"]+)"\)/g)) {
    if (!ids.has(id)) errors.push(`${name}: $("${id}") has no element with id="${id}"`);
  }
  for (const [, command] of script.matchAll(/invoke\("([a-z_]+)"/g)) {
    if (!commands.has(command)) errors.push(`${name}: invoke("${command}") is not a command of the app`);
  }
  console.log(`${name}: script parses, ${ids.size} elements checked`);
}

if (errors.length) {
  console.error(errors.join("\n"));
  process.exit(1);
}
console.log(`${commands.size} app commands checked`);
