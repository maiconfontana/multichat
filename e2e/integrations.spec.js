'use strict';

const { test, expect } = require('@playwright/test');
const path = require('node:path');
const { pathToFileURL } = require('node:url');
const { version } = require('../package.json');

test('sinaliza a captura até a última faixa de mídia terminar', async ({ page }) => {
  await page.evaluate(() => {
    window.activity = [];
    window.__TAURI_INTERNALS__ = {
      async invoke(command, { event }) {
        if (event.type === 'media') window.activity.push(event.active);
      }
    };
    const media = async () => {
      const track = new EventTarget();
      track.stop = () => {
        track.readyState = 'ended';
        track.dispatchEvent(new Event('ended'));
      };
      return { getTracks: () => [track] };
    };
    Object.defineProperty(navigator, 'mediaDevices', {
      value: { getUserMedia: media, getDisplayMedia: media }, configurable: true
    });
  });
  await page.addScriptTag({ path: path.join(__dirname, '../src-tauri/src/bridge.js') });
  const activity = await page.evaluate(async () => {
    const audio = await navigator.mediaDevices.getUserMedia({ audio: true });
    const screen = await navigator.mediaDevices.getDisplayMedia({ video: true });
    audio.getTracks()[0].stop();
    screen.getTracks()[0].stop();
    return window.activity;
  });
  expect(activity).toEqual([true, false]);
});

test('o adaptador lê só o contexto visível e preserva rascunhos do usuário', async ({ page }) => {
  await page.setContent(`
    <div id="main">
      <header><span title="Cliente de teste">Cliente de teste</span></header>
      <div class="message-in" style="display:none">Oculta</div>
      <div class="message-in" style="position:absolute;top:1500px">Fora da tela</div>
      <div class="message-in"><div data-pre-plain-text="ontem"><span class="selectable-text">Olá</span></div></div>
      <div class="message-out"><div class="selectable-text">Bom dia</div></div>
      <footer><div contenteditable="true" role="textbox"></div></footer>
    </div>
  `);
  await page.addScriptTag({ path: path.join(__dirname, '../src/whatsapp-assistant-adapter.js') });
  const context = await page.evaluate(() => extractVisibleContext(document));
  expect(context.messages).toEqual([{direction:'in', text:'Olá'}, {direction:'out', text:'Bom dia'}]);
  const insert = () => page.evaluate(id => insertDraft(document, id, 'Para revisar'), context.conversationId);
  await expect(insert()).resolves.toBe(true);
  await expect(insert()).rejects.toThrow(/Já existe um rascunho/);
  await page.locator('header span').evaluate(el => { el.title = 'Outra conversa'; });
  await expect(insert()).rejects.toThrow(/A conversa mudou/);
  await expect(page.getByRole('textbox')).toHaveText('Para revisar');
});

test('downloads usam os nove arquivos da versão publicada e oferecem alternativa sem API', async ({ page }) => {
  const errors = [];
  page.on('pageerror', err => errors.push(err.message));
  let offline = false;
  await page.route(/^https?:\/\//, route => {
    if (offline || !route.request().url().startsWith('https://api.github.com/')) return route.abort();
    const names = ['-setup.exe', '-win-x64.zip', '-mac-arm64.dmg', '-mac-arm64.zip', '-mac-x64.dmg', '-mac-x64.zip', '.AppImage', '.deb', '.tar.xz'];
    return route.fulfill({
      json: { tag_name: 'v' + version, assets: names.map(s => ({ name:'MultiChat-' + version + s, size:123 })) },
      headers: { 'Access-Control-Allow-Origin': '*' }
    });
  });
  await page.goto(pathToFileURL(path.join(__dirname, '../docs/index.html')).href);
  const downloads = page.locator('#dl-windows a, #dl-macos a, #dl-linux a');
  await expect(downloads).toHaveCount(9);
  const prefix = 'https://github.com/maiconfontana/multichat/releases/download/v' + version + '/';
  for (const anchor of await downloads.all()) expect((await anchor.getAttribute('href')).startsWith(prefix)).toBe(true);
  await expect(page.locator('#sha-link')).toHaveAttribute('href', prefix + 'SHA256SUMS.txt');
  offline = true;
  await page.reload();
  await expect(page.locator('#release-status')).toContainText('GitHub');
  await expect(downloads).toHaveCount(3);
  for (const anchor of await downloads.all()) await expect(anchor).toHaveAttribute('href', /releases\/latest$/);
  expect(errors).toEqual([]);
});
