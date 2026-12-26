'use strict';
// Run after npm run test:native (on Mac build the QA bundle as in README).
// Read process counters, never page contents.
const { execFileSync, spawn } = require('node:child_process');
const fs = require('node:fs');
const { createServer } = require('node:http');
const { createInterface } = require('node:readline');
const path = require('node:path');
const os = require('node:os');
const assert = require('node:assert/strict');
const { windowsSample } = require('./ram-windows');
const windows = process.platform === 'win32';
const mac = process.platform === 'darwin';
const soak = process.argv.includes('--soak');

const html = `<!doctype html><meta charset="utf-8"><title>Fixture</title><body>
<script>
(async () => {
  const page = Number(location.search.slice(1)) || 0;
  const name = location.pathname.slice(1);
  if (page && localStorage.name !== name) throw Error('profile');
  localStorage.name = name;
  for (let i = 0; i < 240; i++) {
    const row = document.createElement('div');
    row.textContent = name + ' ' + i;
    document.body.append(row);
  }
  // Keep the same volume of decoded media alive in each live document.
  const images = [];
  for (let i = 0; i < 16; i++) {
    const canvas = document.createElement('canvas');
    canvas.width = 512; canvas.height = 256;
    const ctx = canvas.getContext('2d');
    ctx.fillStyle = 'rgb(' + i * 12 + ',100,' + page * 35 + ')';
    ctx.fillRect(0, 0, 512, 256);
    ctx.fillStyle = 'white'; ctx.fillText(name + '-' + page + '-' + i, 50, 50);
    const img = new Image();
    img.src = canvas.toDataURL();
    document.body.prepend(img);
    images.push(img.decode());
  }
  await Promise.all(images);
  if (page < 4) setTimeout(() => { location.search = '?' + (page + 1); }, 600);
  else document.title = name === 'alpha' ? '(31) Alpha' : '(41) Beta';
})();
</script>`;

function linuxSample(root) {
  const children = new Map();
  const rows = execFileSync('ps', ['-eo','pid=,ppid='], {encoding:'utf8'});
  for (const line of rows.trim().split('\n')) {
    const [pid, ppid] = line.trim().split(/\s+/).map(Number);
    if (!children.has(ppid)) children.set(ppid, []);
    children.get(ppid).push(pid);
  }
  let count = 0, total = 0, main = 0;
  function visit(pid) {
    try {
      const info = fs.readFileSync('/proc/' + pid + '/smaps_rollup', 'utf8');
      const kib = Number(info.match(/^Pss:\s+(\d+)/m)[1]);
      total += kib;
      if (pid === root) main = kib;
      count++;
    } catch (e) {
      if (!['ENOENT','ESRCH'].includes(e.code)) throw e;
    }
    for (const child of children.get(pid) || []) visit(child);
  }
  visit(root);
  assert(main && count >= 4, 'incomplete process tree');
  return [count,(total/1024).toFixed(2),(main/1024).toFixed(2)];
}

// LaunchServices creates a separate launch domain for this disposable Mac
// bundle. Running the binary via spawn would include unrelated XPC services.
function macSample(pid) {
  const output = execFileSync('python3', ['scripts/medir-macos.py', '--pid', String(pid), '--amostras', '1'],
    {encoding:'utf8', timeout:5000});
  const fields = output.trim().split('\n').at(-1).split(';').slice(1).map(x=>Number(x.replace(',','.')));
  assert(fields.length === 7 && fields.every(Number.isFinite) && fields[2] > 0);
  return fields;
}
async function run(url, phase, round) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-pss-'));
  const env = { MULTICHAT_QA_DIR:dir, MULTICHAT_QA_PHASE:phase, MULTICHAT_QA_URL:url };
  const bundle = path.resolve('src-tauri/target/debug/bundle/macos/MultiChatQA.app');
  const log = path.join(dir, 'qa.log');
  const binary = path.resolve('src-tauri/target/debug', windows ? 'multichat.exe' : 'multichat');
  const child = spawn(mac ? '/usr/bin/open' : binary, mac ? [
    '-n','-g','-W','--stdout',log,'--stderr',path.join(dir,'qa.err'),
    ...Object.entries(env).flatMap(([key,val])=>['--env',key+'='+val]), bundle
  ] : [], {
    env: {...process.env, ...env},
    timeout: soak ? 270000 : 90000, stdio: ['ignore','pipe','inherit']
  });
  const exit = new Promise((resolve,reject) => {
    child.once('error', reject);
    child.once('exit', resolve);
  });
  const rows = [];
  const samples = soak ? 36 : 15;
  const sample = mac ? macSample : windows ? windowsSample : linuxSample;
  let timer, failure, watcher, pid = child.pid;
  const settled = 'QA ' + phase + ' settled';
  function begin() {
    const start = performance.now();
    function read() {
      try {
        const fields = sample(pid);
        const elapsed = ((performance.now()-start)/1000).toFixed(2);
        rows.push(soak ? [elapsed,...fields] : [round,phase,rows.length+1,...fields.slice(0,2)]);
      } catch (e) { failure = e; }
      if (rows.length === samples || failure) clearInterval(timer);
    }
    timer = setInterval(read, soak ? 5000 : 1000);
    if (soak) read();
  }
  if (mac) {
    watcher = setInterval(() => {
      if (!fs.existsSync(log) || !fs.readFileSync(log,'utf8').includes(settled)) return;
      clearInterval(watcher);
      try {
        const ps = execFileSync('ps',['-axo','pid=,comm='],{encoding:'utf8'});
        const matches = ps.split('\n').filter(line=>line.endsWith(' ' + bundle + '/Contents/MacOS/multichat'));
        assert.equal(matches.length,1,'expected one QA bundle');
        pid = parseInt(matches[0],10);
        begin();
      } catch(e) { failure = e; }
    },200);
  } else {
    createInterface({input:child.stdout}).on('line', line=>{ if (line === settled) begin(); });
  }
  try {
    assert.equal(await exit, 0);
    if (failure) throw failure;
    if (mac) {
      const output = fs.readFileSync(log,'utf8');
      assert(output.includes('QA ' + phase + ' PASS'), output.slice(-600));
    }
    assert.equal(rows.length, samples);
    for (const row of rows) console.log(row.join(';'));
  } finally {
    clearInterval(watcher);
    clearInterval(timer);
    // WebKitGTK helpers may still be flushing storage after the parent exits.
    await new Promise(resolve => setTimeout(resolve, 600));
    fs.rmSync(dir, {recursive:true,force:true,maxRetries:6,retryDelay:200});
  }
}

if (process.platform !== 'linux' && !((windows || mac) && soak))
  throw Error('Use Linux para comparar caches ou --soak com um aplicativo de teste.');
const server = createServer((req, res) => {
  res.writeHead(200, {'Content-Type':'text/html; charset=utf-8'});
  res.end(html);
});
server.listen(0, '127.0.0.1', async () => {
  try {
    const url = 'http://127.0.0.1:' + server.address().port;
    if (soak) {
      const metric = windows ? 'WorkingSet' : 'PSS';
      console.log(mac ? 'segundo;total_MiB;principal_MiB;conteudo_MiB;maior_conteudo_MiB;gpu_MiB;rede_MiB;outros_xpc_MiB'
        : 'segundo;processos;total_' + metric + '_MiB;principal_' + metric + '_MiB');
      await run(url, 'memory-soak', 1);
      return;
    }
    console.log('rodada;configuracao;segundo;processos;PSS_MiB');
    const phases = ['memory-control','memory'];
    for (let round = 1; round <= 2; round++) {
      for (const phase of phases) await run(url, phase, round);
      phases.reverse();
    }
  } catch (err) { console.error(err); process.exitCode = 1; }
  finally { server.close(); }
});
