'use strict';
const { spawn } = require('node:child_process');
const { createServer } = require('node:http');
const fs = require('node:fs');
const path = require('node:path');
const os = require('node:os');
const assert = require('node:assert/strict');
const cwd = path.resolve(__dirname, '..');
const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'multichat-qa-'));
const seen = [];
const fixture = `<!doctype html><meta charset="utf-8"><title>Fixture</title><body>Perfil isolado
<script>
(async () => {
  const name = location.pathname.slice(1);
  // Probe the actual account engine without requesting any device or picker.
  // WebKitGTK builds can lack some of these APIs entirely.
  const media = { secure:isSecureContext, rtc:typeof RTCPeerConnection,
    recorder:typeof MediaRecorder, enumerate:typeof navigator.mediaDevices?.enumerateDevices };
  for (const method of ['getUserMedia','getDisplayMedia']) {
    const devices = navigator.mediaDevices;
    media[method] = typeof devices?.[method];
    if (media[method] !== 'function') continue;
    try {
      const stream = await devices[method]({audio:false,video:false});
      stream.getTracks().forEach(t => t.stop());
      media[method] = 'unexpected stream';
    } catch (e) {
      media[method] = e.name;
    }
  }
  const blocked = [];
  for (const [cmd, args] of [['control',{command:{action:'state'}}],['assistant',{task:{action:'settings'}}],['update',{action:'check'}],['atp_login',{id:'11111111-1111-4111-8111-111111111111'}]]) {
    try { await window.__TAURI_INTERNALS__.invoke(cmd,args) } catch { blocked.push(cmd); }
  }
  const db = await new Promise((resolve,reject)=>{
    const req=indexedDB.open('profile',1);
    req.onupgradeneeded=()=>req.result.createObjectStore('kv');
    req.onsuccess=()=>resolve(req.result);
    req.onerror=()=>reject(req.error);
  });
  const stored = await new Promise((resolve,reject)=>{
    const tx=db.transaction('kv','readwrite'), kv=tx.objectStore('kv'), read=kv.get('name');
    kv.put(name,'name');
    tx.oncomplete=()=>resolve(read.result);
    tx.onabort=()=>reject(tx.error);
  });
  const prior = [localStorage.name||'', document.cookie.split('=')[1]||'', stored||''];
  const fresh = prior.every(v=>!v);
  if (!fresh && !prior.every(v=>v===name)) throw Error('profile mismatch');
  localStorage.name=name;
  document.cookie='profile='+name+'; Path=/; Max-Age=600';
  await fetch('/result',{method:'POST',body:JSON.stringify({name,prior,blocked,media,permission:Notification.permission})});
  document.title='(' + ((name==='alpha'?3:7) + (fresh?0:10)) + ') Fixture';
})().catch(e => { document.title='(99) '+e; });
</script>`;
const server = createServer((req, res) => {
  let body = '';
  req.on('data', chunk => { body += chunk; });
  req.on('end', () => {
    if (req.url === '/result') {
      seen.push(JSON.parse(body)); res.end('ok'); return;
    }
    if (req.url === '/v1/responses') {
      if (req.headers.authorization !== 'Bearer fixture-key' || !JSON.parse(body).input) res.writeHead(400);
      res.end('{"output_text":"OK"}'); return;
    }
    res.setHeader('Content-Type','text/html');
    if (req.url === '/call') {
      res.end('<iframe src="/share"></iframe>'); return;
    }
    if (req.url === '/share') {
      // Simulate only the innermost frame's signal, without opening a device.
      // The enclosing frame must have the real account media script injected.
      res.end(`<script>
        parent.postMessage({multichatCapture:true}, '*');
        onmessage = e => {
          if (e.source === top && e.data === 'stop') parent.postMessage({multichatCapture:false}, '*');
        };
      </script>`); return;
    }
    res.end(fixture);
  });
});
function run(program, args, env) {
  return new Promise((resolve, reject) => {
    const child = spawn(program, args, {cwd,env:{...process.env,...env},stdio:'inherit',timeout:300000});
    child.on('error',reject);
    child.on('exit',(code, signal)=>code===0?resolve():reject(Error('Falha no processo ' + (signal||code))));
  });
}
server.listen(0,'127.0.0.1',async () => {
  try {
    if (!process.env.MULTICHAT_QA_BINARY) await run(process.execPath,[require.resolve('@tauri-apps/cli/tauri.js'),'build','--debug','--no-bundle','--features','native-qa','--config',JSON.stringify({identifier:'com.maiconfontana.multichat.qa'})]);
    const binary = process.env.MULTICHAT_QA_BINARY || path.join(cwd,'src-tauri','target','debug',process.platform==='win32'?'multichat.exe':'multichat');
    for (const phase of ['first','restart',...(process.argv.includes('--sites') ? ['sites'] : []),'cleanup']) {
      if (phase==='cleanup') {
        const config = JSON.parse(fs.readFileSync(path.join(dir,'settings.json')));
        for (const id of config.verifyCleanup) {
          // Reproduce the late writes observed after closing WebKitGTK.
          const late = path.join(dir,'profiles',id);
          fs.mkdirSync(late,{recursive:true});
          fs.writeFileSync(path.join(late,'late-write'),'fixture');
        }
      }
      await run(binary,[],{MULTICHAT_QA_PHASE:phase,MULTICHAT_QA_URL:'http://127.0.0.1:'+server.address().port,MULTICHAT_QA_DIR:dir});
    }
    assert.deepEqual(seen.map(s=>s.name),['alpha','beta','alpha','alpha','beta']);
    console.log('Account media APIs and invalid requests', JSON.stringify(seen[0].media));
    for (const [i,s] of seen.entries()) {
      assert.equal(s.media.secure, true);
      for (const method of ['getUserMedia','getDisplayMedia']) {
        const result = s.media[method];
        if (process.platform === 'linux' && result === 'undefined') continue;
        assert.ok(['TypeError','InvalidStateError','NotAllowedError','NotSupportedError'].includes(result), method + ': ' + result);
      }
      if (process.platform !== 'linux') {
        for (const key of ['rtc','recorder','enumerate']) assert.equal(s.media[key], 'function', key);
      }
      assert.deepEqual(s.blocked,['control','assistant','update','atp_login']);
      assert.equal(s.permission, i >= 2 && s.name === 'alpha' ? 'denied' : 'granted');
      assert.deepEqual(s.prior,Array(3).fill(i < 2 ? '' : s.name));
    }
    const finalConfig = JSON.parse(fs.readFileSync(path.join(dir,'settings.json')));
    assert.equal(finalConfig.accounts.length,0);
    assert.deepEqual(finalConfig.cleanup,[]);
    assert.deepEqual(finalConfig.verifyCleanup,[]);
    const profiles=path.join(dir,'profiles');
    if (fs.existsSync(profiles)) assert.deepEqual(fs.readdirSync(profiles),[]);
    console.log('PASS – duas contas, três armazenamentos, reinício, permissões e exclusão.');
  } catch (err) { console.error(err); process.exitCode=1; }
  finally { server.close(); fs.rmSync(dir,{recursive:true,force:true,maxRetries:6,retryDelay:200}); }
});
