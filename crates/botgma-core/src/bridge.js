// window.botgma: the viewer page's bridge to the desktop app (crates/botgma-app), over the web
// view's messages. invoke(cmd, args) is a promise of the app's answer; on(name, cb) gets the
// app's live events; onDrop(cb) gets the files dropped on the window, with their paths.
// Put at the top of the page's script by `viewer::app_page`.
(() => {
  const listeners = {}, pending = {}, dropHandlers = [];
  let next = 1;
  const send = (v) => window.prismHost && prismHost.postMessage(JSON.stringify(v));
  window.addEventListener("message", (e) => {
    const m = e.data;
    if (!m || typeof m !== "object") return;
    if (m.kind === "event") (listeners[m.name] || []).forEach((cb) => cb(m.data));
    else if (m.kind === "reply") {
      const p = pending[m.id];
      delete pending[m.id];
      if (p) (m.ok ? p[0] : p[1])(m.value);
    }
  });

  // Files dropped on the window: the web view gives their bytes, not their paths, so each one is
  // sent to the app (POST app://main/__drop), which keeps it in a temporary folder and answers
  // its path. Handlers get { type: "enter" | "leave" | "drop", paths }.
  const fire = (event) => dropHandlers.forEach((cb) => cb(event));
  const hasFiles = (e) => e.dataTransfer && [...e.dataTransfer.types].includes("Files");
  let depth = 0;
  window.addEventListener("dragenter", (e) => {
    if (!hasFiles(e)) return;
    e.preventDefault();
    if (depth++ === 0) fire({ type: "enter" });
  });
  window.addEventListener("dragover", (e) => {
    if (!hasFiles(e)) return;
    e.preventDefault();
    e.dataTransfer.dropEffect = "copy";
  });
  window.addEventListener("dragleave", (e) => {
    if (!hasFiles(e)) return;
    depth = Math.max(0, depth - 1);
    if (depth === 0) fire({ type: "leave" });
  });
  const upload = async (file) => {
    const r = await fetch(`/__drop?name=${encodeURIComponent(file.name)}`, { method: "POST", body: file });
    if (!r.ok) throw new Error(`${file.name}: ${await r.text()}`);
    return (await r.json()).path;
  };
  window.addEventListener("drop", async (e) => {
    if (!hasFiles(e)) return;
    e.preventDefault();
    depth = 0;
    const files = [...e.dataTransfer.files];
    try {
      fire({ type: "drop", paths: await Promise.all(files.map(upload)) });
    } catch (err) {
      fire({ type: "leave" });
      send({ kind: "drop-failed", error: `${err.message || err}` });
    }
  });

  window.botgma = {
    invoke: (cmd, args) => new Promise((ok, ko) => {
      const id = next++;
      pending[id] = [ok, ko];
      send({ kind: "invoke", id, cmd, args: args || {} });
    }),
    on: (name, cb) => { (listeners[name] = listeners[name] || []).push(cb); },
    onDrop: (cb) => { dropHandlers.push(cb); },
  };
})();
