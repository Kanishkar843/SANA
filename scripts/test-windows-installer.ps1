[CmdletBinding()]
param([Parameter(Mandatory)][string]$Installer)

$ErrorActionPreference = 'Stop'
$installerPath = (Resolve-Path -LiteralPath $Installer).Path
$registryKey = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\SANA'
$userInstall = "HKCU:\$registryKey"
if ((Test-Path -LiteralPath $userInstall) -or (Test-Path -LiteralPath "HKLM:\$registryKey")) {
    throw 'Use an account without an existing SANA installation for this smoke test.'
}

$testRoot = if ($env:RUNNER_TEMP) { $env:RUNNER_TEMP } else {
    Join-Path (Split-Path -Parent $PSScriptRoot) 'local-data'
}
$directory = (New-Item -ItemType Directory -Force -Path $testRoot).FullName
$scratch = (New-Item -ItemType Directory -Path (Join-Path $directory ('installer-' + [guid]::NewGuid()))).FullName
$install = Join-Path $scratch 'app'
$uninstaller = Join-Path $install 'uninstall.exe'
$native = Join-Path $install 'sana-desktop.exe'
$node = Join-Path $install 'runtime/node.exe'
$bridge = Join-Path $install 'runtime/sana-online.mjs'

try {
    # NSIS expects the unquoted /D parameter last and treats its remainder as the path.
    $setup = Start-Process -FilePath $installerPath -ArgumentList @('/S', "/D=$install") -WindowStyle Hidden -PassThru -Wait
    if ($setup.ExitCode -ne 0) { throw "Installer failed with exit status $($setup.ExitCode)." }
    foreach ($file in @($uninstaller, $native, $node, $bridge, (Join-Path $install 'runtime/install-speech-models.ps1'))) {
        if (-not (Test-Path -LiteralPath $file -PathType Leaf)) { throw 'A required packaged file was missing.' }
    }
    $registered = (Get-ItemProperty -LiteralPath $userInstall -Name InstallLocation).InstallLocation.Trim('"')
    if ((Resolve-Path -LiteralPath $registered).Path -ne (Resolve-Path -LiteralPath $install).Path) {
        throw 'Installer registration did not point to the smoke-test folder.'
    }
    $oldLocal = $env:LOCALAPPDATA
    try {
        $env:LOCALAPPDATA = (New-Item -ItemType Directory -Path (Join-Path $scratch 'profile')).FullName
        $status = (& $node $bridge status) | ConvertFrom-Json
        if ($LASTEXITCODE -ne 0 -or $status.type -ne 'status' -or $status.connected -ne $false) {
            throw 'The bundled online bridge did not start in the fresh profile.'
        }
    } finally {
        $env:LOCALAPPDATA = $oldLocal
    }
    Write-Output 'SANA installed with all runtime resources. The bundled bridge starts signed out.'
} finally {
    if (Test-Path -LiteralPath $uninstaller -PathType Leaf) {
        $uninstall = Start-Process -FilePath $uninstaller -ArgumentList '/S' -WindowStyle Hidden -PassThru -Wait
        if ($uninstall.ExitCode -ne 0) { throw "Uninstaller failed with exit status $($uninstall.ExitCode)." }
        $deadline = [DateTime]::UtcNow.AddSeconds(20)
        while (((Test-Path -LiteralPath $userInstall) -or (Test-Path -LiteralPath $native)) -and [DateTime]::UtcNow -lt $deadline) {
            Start-Sleep -Milliseconds 200
        }
        if ((Test-Path -LiteralPath $userInstall) -or (Test-Path -LiteralPath $native)) {
            throw 'The smoke-test installation was not fully unregistered.'
        }
    }
    $resolved = (Resolve-Path -LiteralPath $scratch).Path
    if ($resolved -eq $scratch -and (Split-Path -Parent $resolved) -eq $directory) {
        Remove-Item -LiteralPath $resolved -Recurse -Force
    }
}
Write-Output 'SANA install and uninstall smoke test passed.'
exit 0
