[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [string]$ModelDirectory,
    [switch]$AcceptDownload,
    [switch]$Omnilingual,
    [string]$AssetCacheDirectory
)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$sizeLabel = if ($Omnilingual) { '365,439,124' } else { '134,044,444' }
if (-not $AcceptDownload) {
    throw "Review the upstream speech assets and run with -AcceptDownload to install $sizeLabel bytes."
}
if (-not [IO.Path]::IsPathRooted($ModelDirectory)) {
    throw 'Supply an absolute model directory under your SANA app data directory.'
}

$release = 'https://github.com/k2-fsa/sherpa-onnx/releases/download'
$assets = @(
    @{
        Release = 'kws-models'
        File = 'sherpa-onnx-kws-zipformer-gigaspeech-3.3M-2024-01-01.tar.bz2'
        Output = 'sherpa-onnx-kws-zipformer-gigaspeech-3.3M-2024-01-01'
        Size = 17626723
        Sha256 = 'F170013B4716E41B62B9BFD809687C207CEF798EF9BC6534D524E17AF9B6561A'
        Keep = @(
            'encoder-epoch-12-avg-2-chunk-16-left-64.int8.onnx'
            'decoder-epoch-12-avg-2-chunk-16-left-64.int8.onnx'
            'joiner-epoch-12-avg-2-chunk-16-left-64.int8.onnx'
            'tokens.txt'
            'README.md'
        )
        ModelSizes = @(4807159, 277985, 163380, 5006, 726)
    }
    @{
        Release = 'asr-models'
        File = 'sherpa-onnx-whisper-tiny.tar.bz2'
        Output = 'sherpa-onnx-whisper-tiny'
        Size = 116204861
        Sha256 = 'C46116994E539AA165266D96B325252728429C12535EB9D8B6A2B10F129E66B1'
        Keep = @('tiny-encoder.int8.onnx', 'tiny-decoder.int8.onnx', 'tiny-tokens.txt')
        ModelSizes = @(12937772, 89855401, 816730)
    }
    @{
        Release = 'asr-models'
        File = 'silero_vad.int8.onnx'
        Output = 'silero_vad.int8.onnx'
        Size = 212860
        Sha256 = 'C36D490AFF5AB924CA6C7AEEC4D8F6BD3D22DB6FA17611B9C5B17EAE58AC3A20'
        Keep = @()
    }
)

if ($Omnilingual) {
    $modelRelease = 'https://huggingface.co/csukuangfj/sherpa-onnx-omnilingual-asr-1600-languages-300M-ctc-int8-2025-11-12/resolve/6abf1ece20cd2308bdb7d13cd78ec1c44fa4c094'
    $assets = @(
        @{ File = 'model.int8.onnx'; Output = 'omni-asr-int8.onnx'; Size = 365352120; Sha256 = 'E7C4E54EE4C4C47829CC6667D5D00ED8EA7BEF1DcfEef0FCE766F77752A2726C'; Keep = @(); Url = "$modelRelease/model.int8.onnx"; Ranged = $true }
        @{ File = 'tokens.txt'; Output = 'omni-asr-tokens.txt'; Size = 86423; Sha256 = 'A7A044C52CB29CBE8B0DC1953E92CEFD4CA16B0ED968177B6BEAB21F9A7D0B31'; Keep = @(); Url = "$modelRelease/tokens.txt" }
        @{ File = 'LICENSE'; Output = 'omni-asr-LICENSE.txt'; Size = 581; Sha256 = 'A70A523BAFBB595C2844104FEB313D204904DAC91C3D186C05F22A10A71C7A94'; Keep = @(); Url = "$modelRelease/LICENSE" }
    )
}

function Receive-SpeechAsset {
    param($Asset, [string]$Archive, [string]$Url)

    if ($AssetCacheDirectory) {
        Copy-Item -LiteralPath (Join-Path $AssetCacheDirectory $Asset.File) -Destination $Archive
        return
    }
    $curl = Join-Path $env:SystemRoot 'System32/curl.exe'
    $options = @('--fail', '--silent', '--show-error', '--location', '--connect-timeout', '20',
        '--max-time', '150', '--retry', '2', '--retry-all-errors', '--proto', '=https', '--proto-redir', '=https')
    if (-not $Asset.Ranged) {
        & $curl @options --output $Archive $Url
        if ($LASTEXITCODE -ne 0) { throw "Download failed: $($Asset.File)" }
        return
    }

    $part = "$Archive.part"
    $headers = "$Archive.headers"
    $target = [IO.File]::Create($Archive)
    try {
        for ($start = 0; $start -lt $Asset.Size; $start += 6000000) {
            $end = [Math]::Min($start + 5999999, $Asset.Size - 1)
            & $curl @options --range "$start-$end" --dump-header $headers --output $part $Url
            if ($LASTEXITCODE -ne 0) { throw "A model download part failed: $($Asset.File)" }
            $expected = "Content-Range: bytes $start-$end/$($Asset.Size)"
            if ((Get-Item -LiteralPath $part).Length -ne $end - $start + 1 -or
                -not ((Get-Content -LiteralPath $headers) -contains $expected)) {
                throw "Unexpected model download part: $($Asset.File)"
            }
            $source = [IO.File]::OpenRead($part)
            try { $source.CopyTo($target) } finally { $source.Dispose() }
        }
    } finally { $target.Dispose() }
}

$destination = (New-Item -ItemType Directory -Path $ModelDirectory -Force).FullName
$staging = (New-Item -ItemType Directory -Path (Join-Path $destination ('.download-' + [Guid]::NewGuid()))).FullName
try {
    foreach ($asset in $assets) {
        $output = Join-Path $destination $asset.Output
        if (Test-Path -LiteralPath $output) {
            if ($asset.Keep.Count -eq 0) {
                if ((Get-FileHash -LiteralPath $output -Algorithm SHA256).Hash -ne $asset.Sha256) {
                    throw "Remove the invalid local asset before reinstalling: $($asset.Output)"
                }
            } else {
                for ($index = 0; $index -lt $asset.Keep.Count; $index++) {
                    $file = Join-Path $output $asset.Keep[$index]
                    if (-not (Test-Path -LiteralPath $file -PathType Leaf) -or
                        (Get-Item -LiteralPath $file).Length -ne $asset.ModelSizes[$index]) {
                        throw "Remove the incomplete model folder before reinstalling: $($asset.Output)"
                    }
                }
            }
            continue
        }
        $archive = Join-Path $staging $asset.File
        $url = if ($asset.Url) { $asset.Url } else { "$release/$($asset.Release)/$($asset.File)" }
        Receive-SpeechAsset $asset $archive $url
        if ((Get-Item -LiteralPath $archive).Length -ne $asset.Size -or
            (Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash -ne $asset.Sha256) {
            throw "Size or SHA-256 mismatch: $($asset.File)"
        }
        if ($asset.Keep.Count -eq 0) {
            Move-Item -LiteralPath $archive -Destination $output
            continue
        }

        $files = $asset.Keep | ForEach-Object { "$($asset.Output)/$_" }
        & "$env:SystemRoot\System32\tar.exe" -xf $archive -C $staging @files
        if ($LASTEXITCODE -ne 0) {
            throw "Extraction failed: $($asset.File)"
        }
        Move-Item -LiteralPath (Join-Path $staging $asset.Output) -Destination $output
        Remove-Item -LiteralPath $archive
    }
    Write-Output 'SANA speech assets are ready.'
} finally {
    $resolved = (Resolve-Path -LiteralPath $staging).Path
    $safePrefix = $destination.TrimEnd('\') + '\' + '.download-'
    if ($resolved.StartsWith($safePrefix, [StringComparison]::OrdinalIgnoreCase)) {
        Remove-Item -LiteralPath $resolved -Recurse -Force
    }
}
