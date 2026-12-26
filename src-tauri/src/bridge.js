// Runs only in the top frame of an account. The host derives the account
// from the webview label and decides whether to accept each report.
(() => {
  if (window.top !== window || window.__multichat) return;
  const post = event => window.__TAURI_INTERNALS__?.invoke('report', { event }).catch(() => {});
  const whatsapp = location.origin === 'https://web.whatsapp.com';
  const recent = new Map();
  let enabled = window.__multichatEnabled !== false;
  let serial = 0;
  function forget(token) {
    const item = recent.get(token);
    if (!item) return;
    recent.delete(token);
    for (const listener of item.listeners || []) {
      listener.signal?.removeEventListener('abort', listener.abort);
    }
    return item;
  }
  function releaseIfUnused(item) {
    if (!item.listeners?.length && !item.instance?.onclick) delete item.instance;
  }
  // The signal can outlive the page's notification. Keep only its lookup key
  // in the callback, never the notification data or handler closure.
  function onAbort(token) {
    return () => {
      const item = recent.get(token);
      if (!item) return;
      item.listeners = item.listeners.filter(entry => !entry.signal?.aborted);
      releaseIfUnused(item);
    };
  }
  const capture = options => typeof options === 'boolean' ? options : !!options?.capture;
  function notify(title, options) {
    if (!enabled) return;
    const token = String(++serial);
    // Keep the payload and its object graph alive only if the site actually
    // registers a click handler. The WhatsApp fallback needs just a name.
    recent.set(token, { title: whatsapp ? String(title) : '' });
    if (recent.size > 100) forget(recent.keys().next().value);
    post({ type: 'notification', token, title: String(title).slice(0, 160), body: String(options?.body || '').slice(0, 500) });
    return token;
  }
  class MessengerNotification extends EventTarget {
    static get permission() { return enabled ? 'granted' : 'denied'; }
    static requestPermission(callback) {
      callback?.(this.permission);
      return Promise.resolve(this.permission);
    }
    constructor(title, options = {}) {
      super();
      this.title = title;
      this.body = options.body;
      this.icon = options.icon;
      this.tag = options.tag;
      this.data = options.data;
      this.token = notify(title, options);
    }
    set onclick(handler) {
      this._onclick = typeof handler === 'function' ? handler : null;
      const item = recent.get(this.token);
      if (!item) return;
      if (this._onclick) item.instance = this;
      else releaseIfUnused(item);
    }
    get onclick() { return this._onclick ?? null; }
    addEventListener(type, handler, options) {
      super.addEventListener(type, handler, options);
      const item = recent.get(this.token);
      if (!item || type !== 'click' || !handler || options?.signal?.aborted) return;
      const useCapture = capture(options);
      const listeners = item.listeners ||= [];
      if (listeners.some(l => l.handler === handler && l.useCapture === useCapture)) return;
      const signal = options?.signal;
      const abort = signal && onAbort(this.token);
      signal?.addEventListener('abort', abort, { once: true });
      listeners.push({ handler, useCapture, signal, abort });
      item.instance = this;
    }
    removeEventListener(type, handler, options) {
      super.removeEventListener(type, handler, options);
      const item = recent.get(this.token);
      if (type !== 'click' || !item?.listeners) return;
      const useCapture = capture(options);
      const index = item.listeners.findIndex(l => l.handler === handler && l.useCapture === useCapture);
      if (index < 0) return;
      const [entry] = item.listeners.splice(index, 1);
      entry.signal?.removeEventListener('abort', entry.abort);
      releaseIfUnused(item);
    }
    close() {
      if (this.token) {
        forget(this.token);
        this.token = undefined;
        const event = new Event('close');
        this.dispatchEvent(event);
        this.onclose?.(event);
      }
    }
  }
  try { Object.defineProperty(window, 'Notification', { value: MessengerNotification, configurable: true }); } catch {}
  if (window.ServiceWorkerRegistration) {
    try {
      ServiceWorkerRegistration.prototype.showNotification = async function (title, options) {
        notify(title, options);
      };
    } catch {}
  }
  Object.defineProperty(window, '__multichat', { value: {
    enable(value) { enabled = value; },
    click(token) {
      const item = forget(token);
      if (!item) return;
      const event = new Event('click', { cancelable: true });
      item.instance?.dispatchEvent(event);
      item.instance?.onclick?.(event);
      if (whatsapp && !event.defaultPrevented) {
        const matches = [...document.querySelectorAll('#pane-side [title]')].filter(el => el.title === item.title);
        if (matches.length === 1) matches[0].click();
      }
    }
  }});
  let last = -1;
  let pane, title, searchTimer, searchDelay = 250;
  // Styles and scripts in <head> can change continually in a long session.
  // Watch the current title text and only direct children for its replacement.
  const titleObserver = new MutationObserver(records => {
    if (!title?.isConnected || records.some(r => r.target !== document.head)
        || title !== document.head?.querySelector('title')) {
      watchTitle();
      queue();
    }
  });
  function watchTitle() {
    const next = document.head?.querySelector('title');
    if (next === title && title) return;
    titleObserver.disconnect();
    title = next;
    if (document.head) titleObserver.observe(document.head, { childList: true });
    if (title) titleObserver.observe(title, { subtree:true, childList:true, characterData:true });
  }
  const listObserver = whatsapp ? new MutationObserver(records => {
    if (!pane?.isConnected || records.some(r => pane.contains(r.target))) queue();
  }) : null;
  // Chat history (images, typing, scroll) is unrelated to the unread
  // count. Watch the sidebar only when the title has no count. Watch
  // its parents for replacement, without observing their subtrees.
  function watchList(fallback) {
    const next = fallback ? document.getElementById('pane-side') : undefined;
    if (fallback && !next) {
      // No conversation list during login or a remount. Avoid observing all
      // document mutations just to learn that the sidebar has appeared.
      if (!searchTimer) {
        searchTimer = setTimeout(() => { searchTimer = 0; unread(); }, searchDelay);
        searchDelay = Math.min(searchDelay * 2, 2000);
      }
    } else {
      clearTimeout(searchTimer);
      searchTimer = 0;
      searchDelay = 250;
    }
    if (next === pane) return;
    listObserver.disconnect();
    pane = next;
    if (pane) {
      listObserver.observe(pane, {
        subtree: true, childList: true, characterData: true,
        attributeFilter: ['aria-label', 'data-testid']
      });
      for (let node = pane.parentNode; node; node = node.parentNode) {
        listObserver.observe(node, { childList: true });
      }
    }
  }
  function unread() {
    let count = Number(document.title.match(/^\((\d+)\+?\)/)?.[1] || 0);
    if (whatsapp) watchList(!count);
    if (pane) {
      const seen = new Set();
      for (const badge of pane.querySelectorAll('[aria-label*="não lida" i], [aria-label*="unread" i], [data-testid="icon-unread-count"]')) {
        const row = badge.parentElement?.closest('[role="row"]');
        if (!row || !pane.contains(row) || seen.has(row)) continue;
        seen.add(row);
        count += Number((badge.ariaLabel || badge.textContent).match(/\d+/)?.[0] || 1);
      }
    }
    count = Math.min(count, 99999);
    if (count !== last && window.__TAURI_INTERNALS__) {
      last = count;
      post({ type: 'unread', count });
    }
  }
  let pending;
  function queue() {
    if (!pending) pending = setTimeout(() => { pending = 0; unread(); }, 250);
  }
  function observe() {
    unread();
    watchTitle();
  }
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', observe, { once: true });
  else observe();
  // Do not hibernate while a microphone, camera or shared screen is in use.
  const tracks = new Set();
  let trackCheck;
  let capturing = false;
  const refresh = () => {
    for (const t of tracks) if (t.readyState === 'ended') {
      t.removeEventListener('ended', refresh);
      tracks.delete(t);
    }
    // stop() can end a track without an ended event. Only poll during capture.
    if (tracks.size && !trackCheck) trackCheck = setInterval(refresh, 10000);
    if (!tracks.size && trackCheck) { clearInterval(trackCheck); trackCheck = 0; }
    if (capturing !== (tracks.size > 0)) {
      capturing = tracks.size > 0;
      post({ type: 'media', active: capturing });
    }
  };
  for (const name of ['getUserMedia', 'getDisplayMedia']) {
    const devices = navigator.mediaDevices;
    const original = devices?.[name]?.bind(devices);
    if (!original) continue;
    try {
      devices[name] = async (...args) => {
        const stream = await original(...args);
        for (const track of stream.getTracks()) {
          tracks.add(track);
          track.addEventListener('ended', refresh, { once: true });
        }
        refresh();
        return stream;
      };
    } catch {}
  }
  addEventListener('pagehide', () => {
    clearTimeout(pending);
    pending = 0;
    clearTimeout(searchTimer);
    searchTimer = 0;
    searchDelay = 250;
    title = undefined;
    titleObserver.disconnect();
    listObserver?.disconnect();
    pane = undefined;
    clearInterval(trackCheck);
    trackCheck = 0;
    if (capturing) post({ type: 'media', active: false });
    capturing = false;
  });
  addEventListener('pageshow', e => {
    if (!e.persisted) return;
    last = -1;
    observe();
    if (tracks.size) refresh();
  });
  for (const type of ['keydown', 'keyup']) addEventListener(type, e => {
    if (e.isTrusted && !e.repeat && ['Control', 'Meta'].includes(e.key)) post({ type: 'hints', show: type === 'keydown' });
  }, true);
  addEventListener('blur', () => post({ type: 'hints', show: false }));
})();
