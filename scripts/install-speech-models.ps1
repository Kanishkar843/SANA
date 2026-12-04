[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [string]$ModelDirectory,
    [switch]$AcceptDownload
)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

if (-not $AcceptDownload) {
    throw 'Review the upstream speech assets and run with -AcceptDownload to install 134,044,444 bytes.'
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
        $url = "$release/$($asset.Release)/$($asset.File)"
        & "$env:SystemRoot\System32\curl.exe" --fail --silent --show-error --location --connect-timeout 20 --max-time 180 --retry 3 --retry-all-errors --retry-max-time 500 --proto '=https' --proto-redir '=https' --output $archive $url
        if ($LASTEXITCODE -ne 0) {
            throw "Download failed: $($asset.File)"
        }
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
