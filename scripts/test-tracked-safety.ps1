$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
$scanner = Join-Path $PSScriptRoot 'check-tracked-safety.ps1'
$pwsh = (Get-Process -Id $PID).Path
$sandbox = if ($env:RUNNER_TEMP) { $env:RUNNER_TEMP } else {
    Join-Path (Split-Path -Parent $PSScriptRoot) 'local-data'
}
$workspace = (New-Item -ItemType Directory -Force -Path $sandbox).FullName
$fixture = (New-Item -ItemType Directory -Path (Join-Path $workspace ('safety-' + [guid]::NewGuid()))).FullName

function Require-Git {
    param([Parameter(ValueFromRemainingArguments)][string[]]$GitArguments)
    & git @GitArguments | Out-Null
    if ($LASTEXITCODE -ne 0) { throw 'Could not prepare the test Git index.' }
}

function Assert-Scan {
    param([string]$Target, [int]$Expected, [string]$Message, [string]$Hidden = '')
    $output = (& $pwsh -NoProfile -NonInteractive -File $wrapper -Scanner $scanner -Repository $Target 2>&1 | Out-String)
    $status = $LASTEXITCODE
    if ($status -ne $Expected -or -not $output.Contains($Message) -or ($Hidden -and $output.Contains($Hidden))) {
        throw "Unexpected scanner result for the '$Message' case. Exit status $status."
    }
}

try {
    $wrapper = Join-Path $fixture 'wrapper.ps1'
    @'
param($Scanner, $Repository)
$ErrorActionPreference = 'Stop'
& $Scanner -Repository $Repository
if ((Test-Path -LiteralPath variable:LASTEXITCODE)) { exit $LASTEXITCODE }
'@ | Set-Content -LiteralPath $wrapper

    $repo = (New-Item -ItemType Directory -Path (Join-Path $fixture 'repo')).FullName
    Require-Git -C $repo init -q
    $readme = Join-Path $repo 'README.md'
    Set-Content -LiteralPath $readme -Value 'Ordinary test content.'
    Require-Git -C $repo add -- README.md
    Assert-Scan $repo 0 'Tracked-file safety check passed.'

    $artifact = 'private-fixture.wav'
    Set-Content -LiteralPath (Join-Path $repo $artifact) -Value 'Dummy data.'
    Require-Git -C $repo add -- $artifact
    Assert-Scan $repo 1 'Recording or speech model weights' $artifact
    Require-Git -C $repo rm --cached -- $artifact

    $dummy = 'ghp_' + ('Z' * 40)
    Set-Content -LiteralPath $readme -Value $dummy
    Require-Git -C $repo add -- README.md
    Assert-Scan $repo 1 'GitHub token' $dummy
    Assert-Scan (Join-Path $fixture 'missing') 1 'Could not enumerate the Git index.'

    Set-Content -LiteralPath (Join-Path $repo '.git/index') -Value 'Invalid synthetic index.'
    Assert-Scan $repo 1 'Could not enumerate the Git index.'

    $grepRepo = (New-Item -ItemType Directory -Path (Join-Path $fixture 'grep-failure')).FullName
    Require-Git -C $grepRepo init -q
    # A valid index entry with a nonexistent blob lets ls-files succeed but
    # makes git grep fail when it tries to read the staged content.
    $missingBlob = '1' * 40
    Require-Git -C $grepRepo update-index --add --cacheinfo "100644,$missingBlob,bad.txt"
    Assert-Scan $grepRepo 1 'The credential scan could not complete'
} finally {
    $resolved = (Resolve-Path -LiteralPath $fixture).Path
    if ($resolved -eq $fixture -and (Split-Path -Parent $resolved) -eq $workspace) {
        Remove-Item -LiteralPath $resolved -Recurse -Force
    }
}
Write-Output 'Safety scanner regression checks passed.'
exit 0
