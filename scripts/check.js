'use strict';
const { execFileSync } = require('node:child_process');
const fs = require('node:fs');
for (const dir of ['src', 'src-tauri/src', 'ui', 'scripts', 'e2e', 'test']) {
  for (const name of fs.readdirSync(dir).filter(s => s.endsWith('.js'))) {
    execFileSync(process.execPath, ['--check', dir + '/' + name], { stdio:'inherit' });
  }
}
execFileSync(process.execPath, ['scripts/gen-whats-new.js','--check'], { stdio:'inherit' });
