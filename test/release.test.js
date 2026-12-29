const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { execFileSync } = require('node:child_process');
const { manifest, packages, base, windowsZip, verifyMacMicrophone } = require('../scripts/release');

test('macOS exige a descrição e a autorização de entrada de áudio no pacote', {
  skip: process.platform !== 'darwin'
}, () => {
  const mac = require('../src-tauri/tauri.conf.json').bundle.macOS;
  const read = file => fs.readFileSync(path.join(__dirname, '../src-tauri', file));
  const info = read('Info.plist');
  const entitlements = read(mac.entitlements);
  verifyMacMicrophone(info, entitlements);
  assert.throws(() => verifyMacMicrophone(entitlements, entitlements), /NSMicrophoneUsageDescription/);
  assert.throws(() => verifyMacMicrophone(info, Buffer.alloc(0)), /audio-input/);
  assert.throws(() => verifyMacMicrophone(info, info), /audio-input/);
  assert.throws(() => verifyMacMicrophone(info, entitlements.toString().replace('<true/>','<false/>')), /audio-input/);
});

test('ZIP portátil contém o executável e inclui a DLL apenas quando presente', {
  skip: !['darwin','win32'].includes(process.platform)
}, t => {
  const dir = fs.mkdtempSync(path.join(require('node:os').tmpdir(), 'mc windows zip '));
  t.after(() => fs.rmSync(dir,{recursive:true,force:true}));
  const release = path.join(dir, 'build files');
  const zip = path.join(dir, base+'-win-x64.zip');
  fs.mkdirSync(release);
  fs.writeFileSync(path.join(release, 'multichat.exe'), 'application');
  fs.writeFileSync(path.join(release, 'multichat.pdb'), 'debug');
  const tar = process.platform === 'win32' ? path.join(process.env.SystemRoot, 'System32', 'tar.exe') : 'tar';
  for (const includeDll of [false, true]) {
    if (includeDll) fs.writeFileSync(path.join(release, 'WebView2Loader.dll'), 'loader');
    windowsZip(release, zip);
    assert.equal(fs.readFileSync(zip).readUInt32LE(0), 0x04034b50);
    const entries = execFileSync(tar, ['-tf', zip], {encoding:'utf8'}).trim().split(/\r?\n/);
    assert.deepEqual(entries, includeDll ? ['multichat.exe','WebView2Loader.dll'] : ['multichat.exe']);
  }
});
test('manifesto exige os quatro pacotes assinados e todas as exportações', t => {
  const dir = fs.mkdtempSync(path.join(require('node:os').tmpdir(), 'mc-release-'));
  t.after(() => fs.rmSync(dir,{recursive:true,force:true}));
  assert.throws(()=>manifest(dir,false));
  for (const suffix of ['-mac-arm64.dmg','-mac-x64.dmg','-mac-arm64.zip','-mac-x64.zip','-win-x64.zip','-setup.exe','.AppImage','.tar.xz']) {
    fs.writeFileSync(path.join(dir,base+suffix),'bin');
  }
  assert.throws(()=>manifest(dir,false), /\.deb/);
  fs.writeFileSync(path.join(dir, base + '.deb'), 'bin');
  manifest(dir,false);
  const target=path.join(dir,'latest.json');
  assert.equal(fs.existsSync(target),false);
  assert.throws(()=>manifest(dir,true));
  for (const file of Object.values(packages)) {
    fs.writeFileSync(path.join(dir,file),'bin');
    fs.writeFileSync(path.join(dir,file+'.sig'),'test');
  }
  manifest(dir,true);
  const data=JSON.parse(fs.readFileSync(target));
  assert.equal(Object.keys(data.platforms).length,4);
  assert.equal(data.version,require('../package.json').version);
  assert.ok(data.platforms['darwin-aarch64'].url.endsWith('-mac-arm64.app.tar.gz'));
});
