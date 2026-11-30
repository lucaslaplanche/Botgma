// window.botgma, the viewer's bridge to the app, over Prism's web messages (the API shape of
// the Tauri app it replaces: event.listen, core.invoke, webview drag and drop events).
// Commands go to the app as { kind: "invoke", id, cmd, args } and come back as
// { kind: "reply", id, ok, value }; live events come as { kind: "event", name, data }.
(() => {
  const listeners = {}, pending = {}, dropHandlers = [];
  let next = 1;
  const send = (v) => window.prismHost && prismHost.postMessage(JSON.stringify(v));
  window.addEventListener("message", (e) => {
    const m = e.data;
    if (!m || typeof m !== "object") return;
    if (m.kind === "event") (listeners["botgma:" + m.name] || []).forEach((cb) => cb({ payload: m.data }));
    else if (m.kind === "reply") {
      const p = pending[m.id];
      delete pending[m.id];
      if (p) (m.ok ? p[0] : p[1])(m.value);
    }
  });

  // Files dropped on the window: the web view gives their bytes, not their paths, so each one is
  // sent to the app (POST app://main/__drop), which keeps it in a temporary folder and answers
  // its path. The viewer then gets drag and drop events with paths.
  const fire = (payload) => dropHandlers.forEach((cb) => cb({ payload }));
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
    event: {
      listen: (name, cb) => {
        (listeners[name] = listeners[name] || []).push(cb);
        return Promise.resolve(() => {});
      },
    },
    core: {
      invoke: (cmd, args) => new Promise((ok, ko) => {
        const id = next++;
        pending[id] = [ok, ko];
        send({ kind: "invoke", id, cmd, args: args || {} });
      }),
    },
    webview: {
      getCurrentWebview: () => ({
        onDragDropEvent: (cb) => { dropHandlers.push(cb); return Promise.resolve(() => {}); },
      }),
    },
  };
})();
