const { ipcRenderer } = require('electron');

let instanceId = null;
let instanceName = null;
let Constants = null;
let lastUnread = 0;

// ── WebAuthn (chave de acesso/Touch ID) ──
// Builds não assinados pela Apple (assinatura ad-hoc) não podem exibir o
// prompt de chave de acesso no macOS: faltam os entitlements
// com.apple.developer.webauthn.*. Nesse estado o Chromium nunca mostra a
// janela de segurança e a chamada fica pendendo para sempre — o login da
// Microsoft trava em "Verificando...". Nas páginas de autenticação da
// Microsoft escondemos o PublicKeyCredential para o site nem oferecer
// passkey (cai direto no fluxo de senha); nas demais, fazemos as chamadas
// falharem rápido para o site mostrar as alternativas de login.
// Quando o app for assinado com Developer ID + entitlements webauthn,
// remover este bloco.
if (process.platform === "darwin") {
	try {
		const host = location.hostname;
		if (/^(login\.live\.com|login\.microsoftonline\.com|login\.microsoftonline\.us|login\.partner\.microsoftonline\.cn)$/.test(host))
			delete window.PublicKeyCredential;
	} catch (e) {}
	try {
		const failFast = () => Promise.reject(new DOMException(
			"Chave de acesso não suportada nesta versão do MultiChat.", "NotAllowedError"));
		navigator.credentials.get = failFast;
		navigator.credentials.create = failFast;
	} catch (e) {}
}

const MAX_RECENT_NOTIFICATIONS = 64;
const recentNotifications = new Map();
let clickListenerRegistered = false;

function rememberNotification(tag, instance) {
	if (!tag || !instance) return;
	recentNotifications.delete(tag);
	recentNotifications.set(tag, instance);
	if (recentNotifications.size > MAX_RECENT_NOTIFICATIONS) {
		const oldestKey = recentNotifications.keys().next().value;
		if (oldestKey !== undefined) recentNotifications.delete(oldestKey);
	}
}

function forgetNotification(tag, instance) {
	if (!tag) return;
	if (recentNotifications.get(tag) === instance) recentNotifications.delete(tag);
}

function registerClickListener() {
	if (clickListenerRegistered || !Constants?.event?.fireNotificationClick) return;
	clickListenerRegistered = true;
	ipcRenderer.on(Constants.event.fireNotificationClick, (event, tag) => {
		const instance = tag ? recentNotifications.get(tag) : null;
		if (instance && typeof instance.onclick === 'function') {
			instance.onclick();
		}
	});
}

function emitNotification(title, options = {}, instance = null) {
	if (!instanceId || !Constants) return;
	const opts = options && typeof options === 'object' ? options : {};
	const tag = opts.tag || '';
	if (instance && tag) rememberNotification(tag, instance);

	const notifData = {
		id: instanceId,
		title: title,
		options: {
			body: opts.body || '',
			tag,
			icon: opts.icon || ''
		}
	};

	// Fetch icon if provided
	if (opts.icon && typeof fetch === 'function' && typeof FileReader === 'function') {
		fetch(opts.icon)
			.then(r => r.blob())
			.then(blob => new Promise(res => {
				const reader = new FileReader();
				reader.onload = e => res(e.target.result);
				reader.readAsDataURL(blob);
			}))
			.then(dataUrl => {
				notifData.icon = dataUrl;
				ipcRenderer.send(Constants.event.newRendererNotification, notifData);
			})
			.catch(() => {
				ipcRenderer.send(Constants.event.newRendererNotification, notifData);
			});
	} else {
		ipcRenderer.send(Constants.event.newRendererNotification, notifData);
	}
}

// Intercept window.Notification to forward to main process
class GenericNotificationServer {
	constructor(title, options = {}) {
		this._tag = options && options.tag ? options.tag : '';
		this.onclick = null;
		this.onclose = null;
		emitNotification(title, options, this);
	}

	static permission = 'granted';
	static maxActions = 3;
	static requestPermission(cb) {
		if (typeof cb === 'function') cb('granted');
		return Promise.resolve('granted');
	}
	close() {
		forgetNotification(this._tag, this);
		if (typeof this.onclose === 'function') this.onclose();
	}
}

window.Notification = GenericNotificationServer;

if (typeof ServiceWorkerRegistration !== 'undefined' && ServiceWorkerRegistration.prototype) {
	ServiceWorkerRegistration.prototype.showNotification = function showNotification(title, options = {}) {
		emitNotification(title, options);
		return Promise.resolve();
	};
}

// Watch document title for unread count: e.g. "(3) Teams", "(12) Telegram"
const extractUnreadFromTitle = () => {
	const match = document.title.match(/^\((\d+)\)/);
	const unread = match ? parseInt(match[1], 10) : 0;
	if (unread !== lastUnread && instanceId && Constants) {
		lastUnread = unread;
		ipcRenderer.send(Constants.event.updateUnreadMessages, { id: instanceId, unread });
	}
};

// Title mutation observer
const titleEl = typeof document !== 'undefined' ? document.querySelector('title') : null;
if (titleEl) {
	new MutationObserver(extractUnreadFromTitle).observe(titleEl, { childList: true, characterData: true });
} else if (typeof setInterval === 'function') {
	setInterval(extractUnreadFromTitle, 2000);
}

ipcRenderer.on("init-generic-instance", (event, data) => {
	instanceId = data.id;
	instanceName = data.name;
	Constants = data.constants;
	registerClickListener();
	console.log(`Generic messenger initialized for "${instanceName} (${instanceId})"`);
});

if (typeof module !== 'undefined' && module.exports) {
	module.exports = { GenericNotificationServer, emitNotification };
}
