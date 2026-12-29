'use strict';
// Bundle names are part of the contract with the download page and update-local.sh.
const fs = require('node:fs');
const path = require('node:path');
const { execFileSync } = require('node:child_process');
const { version } = require('../package.json');
const out = path.resolve('dist');
const base = 'MultiChat-' + version;
const packages = {
  'darwin-aarch64': base + '-mac-arm64.app.tar.gz',
  'darwin-x86_64': base + '-mac-x64.app.tar.gz',
  'windows-x86_64': base + '-setup.exe',
  'linux-x86_64': base + '.AppImage'
};
function manifest(dir, signed) {
  const platforms = {};
  for (const name of [base + '-mac-arm64.dmg', base + '-mac-x64.dmg',base + '-mac-arm64.zip',base + '-mac-x64.zip',base + '-win-x64.zip',base + '-setup.exe',base + '.AppImage',base + '.tar.xz',base + '.deb']) {
    if (!fs.statSync(path.join(dir, name)).size) throw Error('Arquivo vazio ' + name);
  }
  if (!signed) return;
  for (const [key, file] of Object.entries(packages)) {
    const signature = fs.readFileSync(path.join(dir, file + '.sig'), 'utf8').trim();
    if (!signature || !fs.statSync(path.join(dir, file)).size) throw Error('Atualização incompleta ' + key);
    platforms[key] = { signature, url: 'https://github.com/maiconfontana/multichat/releases/download/v' + version + '/' + file };
  }
  fs.writeFileSync(path.join(dir, 'latest.json'), JSON.stringify({version, platforms, pub_date:new Date().toISOString()},null,2));
}
function windowsZip(release, destination) {
  // Git Bash puts GNU tar ahead of the Windows archiver. GNU tar treats
  // drive letters as remote hosts and cannot produce a ZIP with -a.
  const tar = process.platform === 'win32'
    ? path.join(process.env.SystemRoot, 'System32', 'tar.exe')
    : 'bsdtar';
  const files = ['multichat.exe'];
  if (fs.existsSync(path.join(release, 'WebView2Loader.dll'))) files.push('WebView2Loader.dll');
  execFileSync(tar, ['-a', '-cf', path.resolve(destination), ...files], {cwd:release});
}
// A valid hardened signature can still prevent macOS from showing the prompt.
// Inspect the actual signed entitlements, not just the build configuration.
function verifyMacMedia(info, entitlements) {
  const plist = input => JSON.parse(execFileSync('plutil', ['-convert','json','-o','-','--','-'], {input,encoding:'utf8'}));
  const descriptions = plist(info);
  const signed = entitlements.length ? plist(entitlements) : {};
  for (const key of ['NSMicrophoneUsageDescription','NSCameraUsageDescription','NSScreenCaptureUsageDescription']) {
    if (typeof descriptions[key] !== 'string' || !descriptions[key].trim()) throw Error(key + ' ausente no aplicativo');
  }
  for (const key of ['com.apple.security.device.audio-input','com.apple.security.device.camera']) {
    if (signed[key] !== true) throw Error('Assinatura sem ' + key);
  }
}
function build(target) {
  const signed = !!process.env.MULTICHAT_UPDATER_PUBKEY;
  if (signed !== !!process.env.TAURI_SIGNING_PRIVATE_KEY) throw Error('Configure as duas chaves do atualizador.');
  const bundles = target.endsWith('apple-darwin') ? 'app,dmg' : target.endsWith('windows-msvc') ? 'nsis' : 'deb,appimage';
  const args = [require.resolve('@tauri-apps/cli/tauri.js'), 'build', '--ci', '--target', target, '--bundles', bundles];
  if (signed) args.push('--config', JSON.stringify({bundle:{createUpdaterArtifacts:true},plugins:{updater:{pubkey:process.env.MULTICHAT_UPDATER_PUBKEY}}}));
  execFileSync(process.execPath,args,{stdio:'inherit'});
  fs.mkdirSync(out,{recursive:true});
  const release = path.resolve('src-tauri','target',target,'release');
  const bundle = path.join(release,'bundle');
  function asset(folder, suffix, name, updater = false) {
    const dir = path.join(bundle,folder);
    const files = fs.readdirSync(dir).filter(file => file.endsWith(suffix) && file.includes(version));
    if (files.length !== 1) throw Error('Pacote ausente ou ambíguo em ' + dir + ' ' + suffix);
    const file = path.join(dir,files[0]);
    fs.copyFileSync(file,path.join(out,name));
    if (signed && updater) fs.copyFileSync(file + '.sig',path.join(out, name + '.sig'));
  }
  if (target.endsWith('apple-darwin')) {
    const arch = target.startsWith('aarch64') ? 'arm64':'x64';
    const app = path.join(bundle,'macos','MultiChat.app');
    execFileSync('codesign',['--verify','--deep','--strict',app]);
    verifyMacMedia(
      fs.readFileSync(path.join(app,'Contents','Info.plist')),
      execFileSync('codesign',['--display','--entitlements','-','--xml',app])
    );
    if (process.env.MACOS_DEVELOPER_ID === 'true') {
      execFileSync('xcrun',['stapler','validate',app],{stdio:'inherit'});
      execFileSync('spctl',['--assess','--type','execute',app]);
    }
    const prefix = base + '-mac-' + arch;
    asset('dmg','.dmg',prefix + '.dmg');
    execFileSync('ditto',['-c','-k','--keepParent',app,path.join(out,prefix+'.zip')]);
    if (signed) {
      for (const suffix of ['.app.tar.gz','.app.tar.gz.sig']) fs.copyFileSync(path.join(bundle,'macos','MultiChat'+suffix),path.join(out,prefix+suffix));
    }
  } else if (target.endsWith('windows-msvc')) {
    asset('nsis','-setup.exe',packages['windows-x86_64'],true);
    windowsZip(release, path.join(out, base+'-win-x64.zip'));
  } else if (target === 'x86_64-unknown-linux-gnu') {
    const name = packages['linux-x86_64'];
    asset('appimage','.AppImage',name,true);
    asset('deb','.deb',base+'.deb');
    fs.chmodSync(path.join(out,name),0o755);
    const temp = fs.mkdtempSync(path.join(require('node:os').tmpdir(),'multichat-release-'));
    try {
      execFileSync(path.join(out,name),['--appimage-extract'],{cwd:temp,stdio:'ignore'});
      execFileSync('tar',['-cJf',path.join(out,base+'.tar.xz'),'-C',temp,'squashfs-root']);
    } finally { fs.rmSync(temp,{recursive:true,force:true}); }
  } else throw Error('Destino não suportado ' + target);
}
if (require.main === module) {
  if (process.argv[2]==='manifest') manifest(out,!!process.env.MULTICHAT_UPDATER_PUBKEY);
  else build(process.argv[2]);
}
module.exports = {manifest,packages,base,windowsZip,verifyMacMedia};
