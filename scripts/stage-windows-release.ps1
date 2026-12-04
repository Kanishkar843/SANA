param([switch]$WithOnline, [string]$NodeArchive)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$runtime = Join-Path $root 'apps/desktop/src-tauri/runtime'
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'install-speech-models.ps1') -Destination $runtime

if ($WithOnline) {
    npm --prefix (Join-Path $root 'phase-zero') ci --ignore-scripts --no-audit --no-fund
    if ($LASTEXITCODE -ne 0) { throw 'Bridge dependency installation failed.' }
    npm --prefix (Join-Path $root 'phase-zero') run bundle:desktop
    if ($LASTEXITCODE -ne 0) { throw 'Bridge packaging failed.' }
    Copy-Item -LiteralPath (Join-Path $root 'phase-zero/dist/sana-online.mjs') -Destination $runtime

    $node = Join-Path $runtime 'node.exe'
    $license = Join-Path $runtime 'NODE-LICENSE.txt'
    $hash = '247e9693d316da9857e44990e5e11709f596f18112251b8026ec6eed80bdf38a'
    if (-not (Test-Path -LiteralPath $license) -or -not (Test-Path -LiteralPath $node) -or
        (Get-FileHash -LiteralPath $node -Algorithm SHA256).Hash -ne $hash) {
        $archiveHash = '4a191082e9706866830379d577d2cc8a50c776fcd9436a8d061b063ed0d9a0e3'
        $download = Join-Path $runtime 'node.download.zip'
        $candidate = Join-Path $runtime 'node.download.exe'
        try {
            if (-not $NodeArchive) {
                curl.exe --fail --silent --show-error --location --retry 2 --retry-all-errors --max-time 300 --output $download 'https://nodejs.org/dist/v22.23.5/node-v22.23.5-win-x64.zip'
                if ($LASTEXITCODE -ne 0) { throw 'The official Node runtime could not be downloaded.' }
                $NodeArchive = $download
            }
            if ((Get-FileHash -LiteralPath $NodeArchive -Algorithm SHA256).Hash -ne $archiveHash) {
                throw 'The Node runtime archive failed release verification.'
            }
            Add-Type -AssemblyName System.IO.Compression.FileSystem
            $archive = [IO.Compression.ZipFile]::OpenRead((Resolve-Path -LiteralPath $NodeArchive).Path)
            try {
                $prefix = 'node-v22.23.5-win-x64/'
                [IO.Compression.ZipFileExtensions]::ExtractToFile($archive.GetEntry($prefix + 'node.exe'), $candidate, $true)
                [IO.Compression.ZipFileExtensions]::ExtractToFile($archive.GetEntry($prefix + 'LICENSE'), $license, $true)
            } finally { $archive.Dispose() }
            if ((Get-Item -LiteralPath $candidate).Length -ne 87077704 -or
                (Get-FileHash -LiteralPath $candidate -Algorithm SHA256).Hash -ne $hash) {
                throw 'The Node runtime failed release verification.'
            }
            Move-Item -LiteralPath $candidate -Destination $node -Force
        } finally {
            if (Test-Path -LiteralPath $download) { Remove-Item -LiteralPath $download }
            if (Test-Path -LiteralPath $candidate) { Remove-Item -LiteralPath $candidate }
        }
    }
}

Write-Output 'Windows runtime resources staged.'
