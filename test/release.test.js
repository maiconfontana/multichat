const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { manifest, packages, base } = require('../scripts/release');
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
