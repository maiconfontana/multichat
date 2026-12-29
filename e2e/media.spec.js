'use strict';

const path = require('node:path');
const fs = require('node:fs');
const { test, expect } = require('@playwright/test');
const script = path.join(__dirname, '../src-tauri/src/media.js');

test('a recusa rápida libera a conta mesmo com a confirmação de início atrasada', async ({ page }) => {
  await page.evaluate(() => {
    window.applied = [];
    let release;
    const delay = new Promise(resolve => { release = resolve; });
    window.confirmStart = release;
    window.__TAURI_INTERNALS__ = {
      async invoke(_, {event}) {
        if (event.active) await delay;
        window.applied.push(event.active);
      }
    };
    const reject = async () => { throw new TypeError('restrições inválidas'); };
    Object.defineProperty(navigator, 'mediaDevices', { value: {
      getUserMedia: reject, getDisplayMedia: reject
    } });
  });
  await page.addScriptTag({ path: script });
  await page.evaluate(async () => {
    for (const method of ['getUserMedia','getDisplayMedia']) {
      await navigator.mediaDevices[method]({video:false,audio:false}).catch(() => {});
    }
    window.confirmStart();
  });
  await expect.poll(() => page.evaluate(() => window.applied), {timeout:1500}).toEqual([true,false]);
});

test('protege solicitações pendentes e preserva erros e cancelamentos do navegador', async ({ page }) => {
  await page.evaluate(() => {
    window.activity = [];
    window.__TAURI_INTERNALS__ = {
      async invoke(_, {event}) { window.activity.push(event.active); }
    };
    window.failure = new DOMException('negado', 'NotAllowedError');
    Object.defineProperty(navigator, 'mediaDevices', { value: {
      getDisplayMedia(options) {
        if (options !== window.options) throw Error('restrições alteradas');
        return new Promise((_, reject) => { window.cancel = () => reject(window.failure); });
      },
      getUserMedia() { throw window.failure; }
    } });
  });
  await page.addScriptTag({ path: script });
  const result = await page.evaluate(async () => {
    const d = navigator.mediaDevices;
    window.options = { video: true, audio: false };
    const request = d.getDisplayMedia(window.options);
    const pending = window.activity.slice();
    window.cancel();
    const display = await request.catch(e => e === window.failure);
    const camera = await d.getUserMedia({ video: true }).catch(e => e === window.failure);
    return { pending, display, camera, activity: window.activity };
  });
  expect(result).toEqual({ pending:[true], display:true, camera:true, activity:[true,false] });
});

test('agrega captura da página e de frames aninhados, mesmo em outras origens', async ({ page }) => {
  await page.clock.install();
  await page.route('https://**/*', route => route.fulfill({ contentType:'text/html', body:'<title>Teste</title>' }));
  // A deterministic screen track for each origin, including the innermost
  // frame. The production observer must relay and aggregate its lifecycle.
  await page.addInitScript({ content: `
    Object.defineProperty(navigator, 'mediaDevices', { value: {
      async getDisplayMedia() {
        const t = new EventTarget();
        t.readyState = 'live';
        t.stop = () => {
          t.readyState = 'ended';
          t.dispatchEvent(new Event('ended'));
        };
        return {getTracks: () => [t]};
      }
    } });
  ` + fs.readFileSync(script, 'utf8') });
  await page.goto('https://call.test/');
  await page.evaluate(() => {
    window.activity = [];
    window.__TAURI_INTERNALS__ = {
      async invoke(_, {event}) { window.activity.push(event.active); }
    };
    window.postMessage({multichatCapture:true}, '*');
  });
  const frame = async (parent, url) => {
    await parent.evaluate(src => new Promise(resolve => {
      const el = document.createElement('iframe');
      el.src = src;
      el.onload = () => resolve();
      document.body.append(el);
    }), url);
    return page.frame({url});
  };
  const child = await frame(page, 'https://child.test/');
  const inner = await frame(child, 'https://share.test/');
  const second = await frame(page, 'https://other.test/');
  const activity = () => page.evaluate(() => window.activity);
  const signal = (f, active) => f.evaluate(async on => {
    if (on) window.stream = await navigator.mediaDevices.getDisplayMedia({video:true});
    else window.stream.getTracks()[0].stop();
  }, active);
  expect(await activity()).toEqual([]);
  await signal(inner, true);
  await expect.poll(activity).toEqual([true]);
  await signal(second, true);
  await signal(inner, false);
  await page.clock.fastForward(11000);
  expect(await activity()).toEqual([true]);
  await signal(second, false);
  await expect.poll(activity).toEqual([true,false]);
  await signal(inner, true);
  await expect.poll(activity).toEqual([true,false,true]);
  await page.evaluate(() => document.querySelector('iframe').remove());
  await page.clock.fastForward(11000);
  await expect.poll(activity).toEqual([true,false,true,false]);
});
