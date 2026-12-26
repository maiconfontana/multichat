'use strict';
const { execFileSync } = require('node:child_process');
const assert = require('node:assert/strict');

// Restrict the snapshot to counters. Exclude unrelated or older processes
// that inherited a parent PID from before that PID was reused.
function snapshot() {
  const query = `
    $ErrorActionPreference = 'Stop'
    Get-CimInstance -ClassName Win32_Process -Property ProcessId,ParentProcessId,WorkingSetSize,CreationDate |
      Select-Object ProcessId,ParentProcessId,WorkingSetSize,@{Name='Started';Expression={$_.CreationDate.Ticks}} |
      ConvertTo-Json -Compress
  `;
  return JSON.parse(execFileSync('powershell.exe',
    ['-NoLogo','-NoProfile','-NonInteractive','-Command',query],
    { encoding:'utf8', timeout:10000, windowsHide:true }));
}

function windowsSample(root, rows = snapshot()) {
  const byId = new Map(rows.map(p => [p.ProcessId, p]));
  const children = new Map();
  for (const p of rows) {
    const parent = byId.get(p.ParentProcessId);
    if (!parent || parent.Started > p.Started) continue;
    if (!children.has(parent.ProcessId)) children.set(parent.ProcessId, []);
    children.get(parent.ProcessId).push(p.ProcessId);
  }
  const tree = new Set([root]);
  let total = 0;
  for (const pid of tree) {
    const bytes = Number(byId.get(pid)?.WorkingSetSize);
    assert(Number.isSafeInteger(bytes) && bytes >= 0, 'missing working set');
    total += bytes;
    for (const child of children.get(pid) || []) tree.add(child);
  }
  assert(tree.size >= 4, 'incomplete process tree');
  // The working set includes shared pages. Compare only within Windows.
  return [tree.size, (total / 1048576).toFixed(2), (byId.get(root).WorkingSetSize / 1048576).toFixed(2)];
}

module.exports = { windowsSample };
