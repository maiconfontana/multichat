const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");

const {parseVersion, compareVersions} = require('../src/update-check');
const ROOT = path.join(__dirname, '..');
test("parseVersion normaliza prefixo v, sufixo de build e completa segmentos", () => {
	assert.deepEqual(parseVersion("v1.6"), { numbers: [1, 6, 0], pre: null });
	assert.deepEqual(parseVersion("1.6.0+build.7"), { numbers: [1, 6, 0], pre: null });
	assert.deepEqual(parseVersion("1.6.0-beta.2"), { numbers: [1, 6, 0], pre: "beta.2" });
	assert.equal(parseVersion(""), null);
	assert.equal(parseVersion("abc"), null);
});

test("compareVersions ordena versões e trata pré-lançamento", () => {
	assert.equal(compareVersions("1.6.0", "1.5.0"), 1);
	assert.equal(compareVersions("1.5.0", "1.6.0"), -1);
	assert.equal(compareVersions("v1.6.0", "1.6.0"), 0);
	assert.equal(compareVersions("1.10.0", "1.9.9"), 1);
	assert.equal(compareVersions("1.6.0-beta.1", "1.6.0"), -1);
	assert.equal(compareVersions("1.6.0", "1.6.0-beta.1"), 1);
});

test('Cargo e Tauri usam a mesma versão do package.json', () => {
  const config = require('../src-tauri/tauri.conf.json');
  const cargo = fs.readFileSync(path.join(ROOT,'src-tauri/Cargo.toml'), 'utf8');
  assert.equal(config.version, '../package.json');
  assert.equal(cargo.match(/^version = "([^"]+)"/m)[1], require('../package.json').version);
});
