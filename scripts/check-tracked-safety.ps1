[CmdletBinding()]
param([string]$Repository = (Split-Path -Parent $PSScriptRoot))

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false

# The index view matches the next commit locally and the checked-out tree in CI.
# Capture native output and report only the rule name, even when a secret is in
# the file name itself. Never show matching contents or raw Git diagnostics.
$index = @(git -C $Repository -c core.quotePath=false ls-files --cached -z 2>$null)
if ($LASTEXITCODE -ne 0) { throw 'Could not enumerate the Git index.' }
$paths = ($index -join "`n").Split([char]0, [System.StringSplitOptions]::RemoveEmptyEntries)

$artifactRules = [ordered]@{
    'Environment or credential file' = '(?i)(^|/)(\.env(?!\.example$)(\.[^/]+)?|credentials?(\.json|\.toml)?|profile\.dpapi|auth\.json|id_(rsa|ecdsa|ed25519))$|\.(pfx|p12|pem|key|kdbx|dpapi)$'
    'Assistant data or private fixture' = '(?i)(^|/)(local-data|user-recordings|benchmarks/samples)(/|$)|\.(db|sqlite[0-9]*)(-wal|-shm|-journal)?$'
    'Recording or speech model weights' = '(?i)(^|/)(models|speech-assets/models)(/|$)|\.(wav|wave|mp3|m4a|aac|flac|ogg|opus|wma|onnx|gguf|safetensors|tflite|pt|pth|nemo)$'
    'Build or installer output' = '(?i)(^|/)(node_modules|dist|target|__pycache__)(/|$)|\.(exe|dll|msi|msix|appx|pdb)$'
}

$secretRules = [ordered]@{
    'Private key material' = '-----BEGIN ([A-Z0-9]+ )*PRIVATE KEY-----'
    'OpenAI or compatible API key' = '(^|[^A-Za-z0-9_])sk-(proj-|svcacct-|admin-)?[A-Za-z0-9_-]{32,}'
    'GitHub token' = '(^|[^A-Za-z0-9_])(gh[pousr]_[A-Za-z0-9_]{32,}|github_pat_[A-Za-z0-9_]{38,})'
    'Cloud or webhook credential' = '(^|[^A-Za-z0-9_])((AKIA|ASIA)[A-Z0-9]{16}|AIza[A-Za-z0-9_-]{35}|xox[baprs]-[A-Za-z0-9-]{20,})'
    'Signed token' = '(^|[^A-Za-z0-9_])eyJ[A-Za-z0-9_-]{8,}\.eyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{16,}'
    'Literal OAuth or bearer credential' = '(access_token|refresh_token|id_token|client_secret|api[_-]?key)["'']?[[:space:]]*[:=][[:space:]]*["''][A-Za-z0-9_./~+=-]{25,}|[Bb]earer[[:space:]]+[A-Za-z0-9_./~+=-]{25,}'
}

$findings = [System.Collections.Generic.List[string]]::new()
foreach ($rule in $artifactRules.GetEnumerator()) {
    foreach ($path in $paths) {
        if ($path -match $rule.Value) {
            $findings.Add($rule.Key)
            break
        }
    }
}

foreach ($rule in $secretRules.GetEnumerator()) {
    $diagnostic = @(git -C $Repository grep --cached --quiet --no-textconv --text --extended-regexp -e $rule.Value -- 2>&1)
    $grepStatus = $LASTEXITCODE
    # Quiet mode emits no matches. Git can still return 1 and print a read
    # error, so a clean no-match requires both status 1 and no diagnostics.
    if ($diagnostic.Count -gt 0 -or $grepStatus -notin @(0, 1)) {
        throw "The credential scan could not complete the '$($rule.Key)' check."
    }
    if ($grepStatus -eq 0) { $findings.Add($rule.Key) }
}

if ($findings.Count -gt 0) {
    throw ("Tracked-file safety check failed.`n- " + ($findings -join "`n- "))
}

Write-Output 'Tracked-file safety check passed.'
# git grep uses 1 for no matches. Report the validated script result to callers
# that propagate the last native exit status, including the Actions pwsh wrapper.
exit 0
