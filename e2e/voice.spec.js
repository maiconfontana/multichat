'use strict';

const { test, expect } = require('@playwright/test');
const path = require('node:path');

test.skip(({ browserName }) => browserName !== 'chromium', 'Usa o dispositivo de teste do Chromium');
test.use({ launchOptions: {
  executablePath: process.env.MULTICHAT_CHROMIUM,
  args: ['--use-fake-device-for-media-stream', '--use-fake-ui-for-media-stream']
} });
test('grava áudio sintético e libera a hibernação depois de stop()', async ({ page }) => {
  const origin = 'https://voice.test';
  await page.route('**/*', route => route.request().url() === origin + '/'
    ? route.fulfill({ contentType: 'text/html', body: '<title>Voz</title>' })
    : route.abort());
  await page.goto(origin);
  await page.evaluate(() => {
    window.activity = [];
    window.__TAURI_INTERNALS__ = {
      async invoke(command, { event }) {
        if (event.type === 'media') window.activity.push(event.active);
      }
    };
  });
  await page.addScriptTag({ path: path.join(__dirname, '../src-tauri/src/media.js') });
  await page.clock.install();
  const result = await page.evaluate(async () => {
    const stream = await navigator.mediaDevices.getUserMedia({ audio: true });
    try {
      const recorder = new MediaRecorder(stream);
      let bytes = 0;
      const done = new Promise((resolve, reject) => {
        recorder.ondataavailable = e => { bytes += e.data.size; };
        recorder.onerror = e => reject(e.error);
        recorder.onstop = () => resolve(bytes);
      });
      recorder.start();
      await new Promise(resolve => setTimeout(resolve, 500));
      recorder.stop();
      return { bytes: await done, tracks: stream.getTracks().map(t => t.kind), active: window.activity };
    } finally {
      stream.getTracks().forEach(t => t.stop());
    }
  });
  expect(result.bytes).toBeGreaterThan(0);
  expect(result.tracks).toEqual(['audio']);
  expect(result.active).toEqual([true]);
  // MediaStreamTrack.stop() does not dispatch "ended". Exercise the bridge timer.
  await page.clock.fastForward(11000);
  expect(await page.evaluate(() => window.activity)).toEqual([true, false]);
});

test('câmera e microfone virtuais permanecem protegidos com clones e vídeo desativado', async ({ page }) => {
  await page.route('**/*', route => route.fulfill({contentType:'text/html', body:'<title>Vídeo</title>'}));
  await page.goto('https://video.test/');
  await page.clock.install();
  await page.evaluate(() => {
    window.activity = [];
    window.__TAURI_INTERNALS__ = {
      async invoke(_, {event}) { window.activity.push(event.active); }
    };
  });
  await page.addScriptTag({path:path.join(__dirname, '../src-tauri/src/media.js')});
  const kinds = await page.evaluate(async () => {
    const source = await navigator.mediaDevices.getUserMedia({ video:true, audio:true });
    window.video = source.getVideoTracks()[0].clone();
    window.video.enabled = false;
    window.copy = source.clone();
    source.getTracks().forEach(t => t.stop());
    return window.copy.getTracks().map(t => t.kind).sort();
  });
  expect(kinds).toEqual(['audio','video']);
  await page.clock.fastForward(11000);
  await page.evaluate(() => window.copy.getTracks().forEach(t => t.stop()));
  await page.clock.fastForward(11000);
  expect(await page.evaluate(() => window.activity)).toEqual([true]);
  await page.evaluate(() => window.video.stop());
  await page.clock.fastForward(11000);
  expect(await page.evaluate(() => window.activity)).toEqual([true,false]);
});
