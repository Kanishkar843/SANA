param([Parameter(Mandatory)][ValidateSet('protect', 'unprotect', 'browser', 'speak')][string]$Mode)

$ErrorActionPreference = 'Stop'
[Console]::InputEncoding = New-Object System.Text.UTF8Encoding($false)
[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding($false)

try {
    switch ($Mode) {
        'protect' {
            Add-Type -AssemblyName System.Security
            $bytes = [Text.Encoding]::UTF8.GetBytes([Console]::In.ReadToEnd())
            $protected = [Security.Cryptography.ProtectedData]::Protect($bytes, $null, 'CurrentUser')
            [Console]::Write([Convert]::ToBase64String($protected))
        }
        'unprotect' {
            Add-Type -AssemblyName System.Security
            $bytes = [Convert]::FromBase64String([Console]::In.ReadToEnd())
            $plain = [Security.Cryptography.ProtectedData]::Unprotect($bytes, $null, 'CurrentUser')
            [Console]::Write([Text.Encoding]::UTF8.GetString($plain))
        }
        'browser' {
            $uri = [uri][Console]::In.ReadToEnd()
            if ($uri.GetLeftPart([UriPartial]::Path) -cne 'https://auth.openai.com/api/accounts/authorize') {
                throw 'Unexpected authorisation URL'
            }
            Start-Process -FilePath $uri.AbsoluteUri
        }
        'speak' {
            Add-Type -AssemblyName System.Speech
            $voice = New-Object System.Speech.Synthesis.SpeechSynthesizer
            try {
                $female = $voice.GetInstalledVoices() | Where-Object {
                    $_.Enabled -and $_.VoiceInfo.Gender -eq 'Female'
                } | Select-Object -First 1
                if ($female) { $voice.SelectVoice($female.VoiceInfo.Name) }
                $voice.SetOutputToDefaultAudioDevice()
                while ($null -ne ($line = [Console]::ReadLine())) {
                    $voice.Speak($line)
                }
            } finally {
                $voice.Dispose()
            }
        }
    }
} catch {
    [Console]::Error.WriteLine('Windows helper failed: ' + $Mode)
    exit 1
}
