// Spike: window.__TAURI__ (commands, events, drops) over Prism's web messages.
(() => {
  const listeners = {}, pending = {};
  let next = 1, lastPayload = null;
  const send = (v) => window.prismHost && prismHost.postMessage(JSON.stringify(v));
  window.addEventListener("message", (e) => {
    const m = e.data;
    if (!m || typeof m !== "object") return;
    if (m.kind === "event") (listeners["botgma:" + m.name] || []).forEach((cb) => cb({ payload: m.data }));
    else if (m.kind === "reply") {
      const p = pending[m.id];
      delete pending[m.id];
      if (p) (m.ok ? p[0] : p[1])(m.value);
    } else if (m.kind === "ping") {
      lastPayload = m.payload;
      send({ kind: "pong", n: m.n });
    } else if (m.kind === "echo") {
      send({ kind: "echoed", len: JSON.stringify(lastPayload).length, sent: Date.now(), payload: lastPayload });
    }
  });
  window.__TAURI__ = {
    event: { listen: (name, cb) => { (listeners[name] = listeners[name] || []).push(cb); return Promise.resolve(() => {}); } },
    core: { invoke: (cmd, args) => new Promise((ok, ko) => { const id = next++; pending[id] = [ok, ko]; send({ kind: "invoke", id, cmd, args }); }) },
    webview: { getCurrentWebview: () => ({ onDragDropEvent: () => Promise.resolve(() => {}) }) },
  };

  const ready = () => new Promise((done) => {
    const check = () => (document.querySelector("#layer svg [data-id]") ? done() : setTimeout(check, 50));
    check();
  });
  const t0 = performance.now();
  ready().then(() => {
    send({ kind: "metrics", text: `page shown ${Math.round(performance.now() - t0)} ms after the script started` });
    send({ kind: "ready" });
    if (SPIKE_AUTOPLAY) setTimeout(autoplay, 1500);
  });

  // Real wheel events on the stage, one per 16 ms, frames timed with requestAnimationFrame
  // (the gesture and the 800 ms after it, when the viewer re-renders sharp).
  async function phase(name, steps, delta, at) {
    const stage = document.getElementById("stage");
    const frames = [];
    let last = performance.now(), running = true;
    const tick = (t) => { frames.push(t - last); last = t; if (running) requestAnimationFrame(tick); };
    requestAnimationFrame(tick);
    for (let i = 0; i < steps; i++) {
      stage.dispatchEvent(new WheelEvent("wheel", { ...delta, clientX: at.x, clientY: at.y, deltaMode: 0, bubbles: true, cancelable: true }));
      await new Promise((r) => setTimeout(r, 16));
    }
    await new Promise((r) => setTimeout(r, 800));
    running = false;
    const sorted = [...frames].sort((a, b) => a - b);
    const mean = frames.reduce((a, b) => a + b, 0) / frames.length;
    const p95 = sorted[Math.floor(sorted.length * 0.95)];
    send({ kind: "metrics", text: `${name}: ${frames.length} frames, mean ${mean.toFixed(1)} ms, p95 ${p95.toFixed(1)} ms, worst ${sorted[sorted.length - 1].toFixed(1)} ms, ${frames.filter((f) => f > 34).length} over 34 ms` });
  }

  async function autoplay() {
    const rounds = 3;
    for (let round = 0; round < rounds; round++) {
      const screens = [...document.querySelectorAll("#layer svg [data-id] [data-id]")];
      const r = screens[(round * 7) % screens.length].getBoundingClientRect();
      const at = { x: r.left + r.width / 2, y: r.top + Math.min(r.height / 3, 200) };
      await phase(`round ${round} zoom in to a screen`, 60, { deltaX: 0, deltaY: -3.5, ctrlKey: true }, at);
      await phase(`round ${round} pan right`, 60, { deltaX: 6, deltaY: 2 }, at);
      await phase(`round ${round} pan left`, 60, { deltaX: -6, deltaY: -2 }, at);
      await phase(`round ${round} zoom in more`, 40, { deltaX: 0, deltaY: -3.5, ctrlKey: true }, at);
      await phase(`round ${round} zoom out`, 100, { deltaX: 0, deltaY: 3.5, ctrlKey: true }, at);
    }
    send({ kind: "metrics", text: "autoplay done" });
  }
})();
