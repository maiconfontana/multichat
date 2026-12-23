const test = require("node:test");
const assert = require("node:assert/strict");
const Module = require("node:module");
const path = require("node:path");

function loadPreload() {
	const sent = [];
	const listeners = new Map();
	const originalLoad = Module._load;
	const previousWindow = Object.getOwnPropertyDescriptor(globalThis, "window");
	const previousDoc = Object.getOwnPropertyDescriptor(globalThis, "document");
	const previousSW = Object.getOwnPropertyDescriptor(globalThis, "ServiceWorkerRegistration");
	const previousSetInterval = globalThis.setInterval;

	class FakeServiceWorkerRegistration {
		async showNotification() {
			throw new Error("should be overridden");
		}
	}

	const ipcRenderer = {
		send(channel, payload) {
			sent.push({ channel, payload });
		},
		on(channel, listener) {
			const list = listeners.get(channel) || [];
			list.push(listener);
			listeners.set(channel, list);
		},
	};

	const fakeWindow = {};
	Object.defineProperty(globalThis, "window", { configurable: true, value: fakeWindow });
	Object.defineProperty(globalThis, "document", {
		configurable: true,
		value: { title: "", querySelector: () => null },
	});
	Object.defineProperty(globalThis, "ServiceWorkerRegistration", {
		configurable: true,
		value: FakeServiceWorkerRegistration,
	});
	globalThis.setInterval = () => ({ unref() {} });

	Module._load = function patchedLoad(request, parent, isMain) {
		if (request === "electron") return { ipcRenderer };
		return originalLoad.apply(this, arguments);
	};

	const preloadPath = path.resolve(__dirname, "../src/messenger-preload.js");
	delete require.cache[preloadPath];
	require(preloadPath);

	const emit = (channel, event, data) => {
		for (const listener of listeners.get(channel) || []) {
			listener(event, data);
		}
	};

	emit("init-generic-instance", {}, {
		id: "acc-1",
		name: "ATP Suite",
		constants: {
			event: {
				newRendererNotification: "new-renderer-notification",
				fireNotificationClick: "fire-notification-click",
				updateUnreadMessages: "update-unread-messages",
			},
		},
	});

	const restore = () => {
		Module._load = originalLoad;
		delete require.cache[preloadPath];
		globalThis.setInterval = previousSetInterval;
		for (const [key, desc] of [
			["window", previousWindow],
			["document", previousDoc],
			["ServiceWorkerRegistration", previousSW],
		]) {
			if (desc) Object.defineProperty(globalThis, key, desc);
			else delete globalThis[key];
		}
	};

	return { sent, emit, fakeWindow, FakeServiceWorkerRegistration, restore };
}

test("new window.Notification envia notificação para o processo principal", () => {
	const env = loadPreload();
	try {
		new env.fakeWindow.Notification("Nova mensagem", { body: "Oi", tag: "chat-1" });
		assert.equal(env.sent.length, 1);
		assert.equal(env.sent[0].channel, "new-renderer-notification");
		assert.deepEqual(env.sent[0].payload, {
			id: "acc-1",
			title: "Nova mensagem",
			options: { body: "Oi", tag: "chat-1", icon: "" },
		});
	} finally {
		env.restore();
	}
});

test("ServiceWorkerRegistration.prototype.showNotification também encaminha ao processo principal", async () => {
	const env = loadPreload();
	try {
		const reg = new env.FakeServiceWorkerRegistration();
		await reg.showNotification("Aviso do SW", { body: "Chegou e-mail", tag: "mail-1" });
		assert.equal(env.sent.length, 1);
		assert.equal(env.sent[0].channel, "new-renderer-notification");
		assert.deepEqual(env.sent[0].payload, {
			id: "acc-1",
			title: "Aviso do SW",
			options: { body: "Chegou e-mail", tag: "mail-1", icon: "" },
		});
	} finally {
		env.restore();
	}
});

test("fireNotificationClick dispara onclick na notificação correspondente à tag", () => {
	const env = loadPreload();
	try {
		let clicked = 0;
		const notification = new env.fakeWindow.Notification("Chat", { body: "Olá", tag: "conv-42" });
		notification.onclick = () => {
			clicked += 1;
		};
		env.emit("fire-notification-click", {}, "outra-tag");
		assert.equal(clicked, 0);
		env.emit("fire-notification-click", {}, "conv-42");
		assert.equal(clicked, 1);
		notification.close();
		env.emit("fire-notification-click", {}, "conv-42");
		assert.equal(clicked, 1);
	} finally {
		env.restore();
	}
});
