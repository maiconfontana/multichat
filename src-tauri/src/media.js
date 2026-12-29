// Injected at document start in every account frame. Only the top frame
// reports to Rust. Each child sends its parent a boolean, never media or IPC.
(() => {
  const tracks = new Set();
  const children = new Set();
  let pending = 0;
  let hidden = false;
  let active = false;
  let timer;
  let sending = false;

  // Tauri schedules each report independently. A rejected request can finish
  // before Rust processes its start. Keep one IPC in flight per page and
  // publish the latest state after it settles, without delaying the browser.
  async function report() {
    if (sending) return;
    sending = true;
    let sent;
    do {
      sent = active;
      try {
        await window.__TAURI_INTERNALS__?.invoke('report', { event: { type: 'media', active: sent } });
      } catch {}
    } while (active !== sent);
    sending = false;
  }

  function refresh() {
    for (const t of tracks) if (t.readyState === 'ended') {
      t.removeEventListener('ended', refresh);
      tracks.delete(t);
    }
    // Removed frames can disappear without pagehide. Only direct children
    // can affect this frame, even when they have a different origin.
    for (const child of children) if (child.parent !== window) children.delete(child);
    const next = !hidden && !!(pending || tracks.size || children.size);
    if (next === active) return;
    active = next;
    // MediaStreamTrack.stop() doesn't fire ended. Poll only while busy.
    if (active) timer = setInterval(refresh, 10000);
    else clearInterval(timer);
    if (window === window.top) void report();
    else {
      try { window.parent?.postMessage({ multichatCapture: active }, '*'); } catch {}
    }
  }

  addEventListener('message', e => {
    if (!e.isTrusted || !e.source || e.source === window || e.source.parent !== window
      || typeof e.data?.multichatCapture !== 'boolean') return;
    if (e.data.multichatCapture) children.add(e.source);
    else children.delete(e.source);
    refresh();
  });

  function watch(track) {
    if (tracks.has(track)) return;
    tracks.add(track);
    track.addEventListener('ended', refresh, { once: true });
    watchClones(track, watch);
  }
  function watchStream(stream) {
    for (const track of stream.getTracks()) watch(track);
    watchClones(stream, watchStream);
  }
  function watchClones(source, observe) {
    const clone = source.clone;
    if (typeof clone !== 'function') return;
    try {
      Object.defineProperty(source, 'clone', {
        configurable: true, writable: true,
        value: function cloneMedia(...args) {
          const copy = clone.apply(this, args);
          if (this === source) {
            observe(copy);
            refresh();
          }
          return copy;
        }
      });
    } catch {}
  }

  for (const name of ['getUserMedia', 'getDisplayMedia']) {
    const devices = navigator.mediaDevices;
    const original = devices?.[name]?.bind(devices);
    if (!original) continue;
    try {
      devices[name] = async (...args) => {
        pending++;
        try {
          // Start in the caller's gesture. Never change constraints, prompt
          // decisions or the media returned by the browser.
          const request = original(...args);
          refresh();
          const stream = await request;
          watchStream(stream);
          return stream;
        } finally {
          pending--;
          refresh();
        }
      };
    } catch {}
  }
  addEventListener('pagehide', () => { hidden = true; refresh(); });
  addEventListener('pageshow', e => {
    hidden = false;
    refresh();
    // A navigation can discard the previous document before its IPC reply.
    if (!e.persisted && !active && window === window.top) void report();
  });
})();
