// Checks the viewer page (run by CI: node scripts/check-viewer.mjs):
// - its script parses,
// - every element the script looks up with $("id") exists in the HTML,
// - every Tauri command it invokes is registered by the desktop app.
import { readFileSync } from "node:fs";

const read = (path) => readFileSync(new URL(path, import.meta.url), "utf8");
const html = read("../crates/botgma-core/src/viewer.html");
const app = read("../crates/botgma-app/src/main.rs");

const start = html.indexOf("<script>"), end = html.lastIndexOf("</script>");
if (start < 0 || end < start) throw new Error("viewer.html: no <script> block");
const script = html.slice(start + "<script>".length, end);
new Function(script);

const errors = [];
const markup = html.slice(0, start);
const ids = new Set([...markup.matchAll(/\sid="([^"]+)"/g)].map((m) => m[1]));
for (const [, id] of script.matchAll(/\$\("([^"]+)"\)/g)) {
  if (!ids.has(id)) errors.push(`$("${id}") has no element with id="${id}"`);
}

const handler = app.match(/generate_handler!\[([^\]]*)\]/);
if (!handler) throw new Error("botgma-app main.rs: no generate_handler!");
const commands = new Set(handler[1].split(",").map((c) => c.trim()).filter(Boolean));
for (const [, name] of script.matchAll(/invoke\("([a-z_]+)"/g)) {
  if (!commands.has(name)) errors.push(`invoke("${name}") is not a command of the app`);
}

if (errors.length) {
  console.error(errors.join("\n"));
  process.exit(1);
}
console.log(`viewer.html: script parses, ${ids.size} elements and ${commands.size} commands checked`);
