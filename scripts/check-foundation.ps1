$ErrorActionPreference = 'Stop'

$root = Split-Path -Parent $PSScriptRoot
$requiredFiles = @(
    'README.md'
    'CHANGELOG.md'
    'docs/ARCHITECTURE.md'
    'docs/AUTH.md'
    'docs/BLOCKERS.md'
    'docs/PROGRESS.md'
    'docs/THREAT_MODEL.md'
)
foreach ($file in $requiredFiles) {
    if (-not (Test-Path -LiteralPath (Join-Path $root $file) -PathType Leaf)) {
        throw "Missing milestone file $file"
    }
}

git -C $root diff --check HEAD
if ($LASTEXITCODE -ne 0) { throw 'Working tree whitespace check failed.' }
git -C $root show --format= --check HEAD
if ($LASTEXITCODE -ne 0) { throw 'Commit whitespace check failed.' }

Write-Output 'SANA foundation checks passed.'
