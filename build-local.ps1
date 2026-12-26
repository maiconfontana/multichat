param([switch]$Dir)
$ErrorActionPreference = "Stop"
Set-Location $PSScriptRoot
foreach ($Tool in @("node","npm","cargo")) { Get-Command $Tool -ErrorAction Stop | Out-Null }
npm ci
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
npm run check
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
npm test
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
if ($Dir) { npm run pack } else { npm run dist }
exit $LASTEXITCODE
