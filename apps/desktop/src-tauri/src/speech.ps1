$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Speech
[Console]::InputEncoding = New-Object System.Text.UTF8Encoding($false)
$speech = New-Object System.Speech.Synthesis.SpeechSynthesizer
try {
    $voices = @($speech.GetInstalledVoices() | Where-Object Enabled | ForEach-Object VoiceInfo)
    $speech.SetOutputToDefaultAudioDevice()
    while ($null -ne ($line = [Console]::ReadLine())) {
        $culture = if ($line -match '[\u0B80-\u0BFF]') { 'ta' } else { 'en' }
        $voice = $voices | Where-Object {
            $_.Culture.TwoLetterISOLanguageName -eq $culture
        } | Sort-Object { $_.Gender -ne 'Female' } | Select-Object -First 1
        if ($voice) { $speech.SelectVoice($voice.Name) }
        $speech.Speak($line)
    }
} finally {
    $speech.Dispose()
}
