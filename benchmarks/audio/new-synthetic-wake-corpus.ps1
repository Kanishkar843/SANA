param([Parameter(Mandatory)][string]$OutputDirectory)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Speech
$directory = New-Item -ItemType Directory -Force -Path $OutputDirectory
$phrases = @(
    @{ Text = 'Sana.'; Wake = $true }
    @{ Text = 'Sana, open calculator.'; Wake = $true }
    @{ Text = 'Sana, what time is it?'; Wake = $true }
    @{ Text = 'Sana, set a reminder.'; Wake = $true }
    @{ Text = 'Sauna, open calculator.'; Wake = $false }
    @{ Text = 'Santa is coming.'; Wake = $false }
    @{ Text = 'Anna, what time is it?'; Wake = $false }
    @{ Text = 'I saw an announcement.'; Wake = $false }
    @{ Text = 'Open calculator.'; Wake = $false }
    @{ Text = 'Today is a nice day.'; Wake = $false }
)
$format = New-Object System.Speech.AudioFormat.SpeechAudioFormatInfo(16000, 'Sixteen', 'Mono')
$voice = New-Object System.Speech.Synthesis.SpeechSynthesizer
try {
    $index = 0
    $manifest = foreach ($rate in @(-2, 0, 2)) {
        $voice.Rate = $rate
        foreach ($phrase in $phrases) {
            $name = 'clip-{0:D2}.wav' -f $index++
            $voice.SetOutputToWaveFile((Join-Path $directory.FullName $name), $format)
            $voice.Speak($phrase.Text)
            $voice.SetOutputToNull()
            @{ file = $name; wake = $phrase.Wake }
        }
    }
    $manifest | ConvertTo-Json | Set-Content -Encoding utf8 -LiteralPath (Join-Path $directory.FullName 'manifest.json')
    Write-Output "Generated $index synthetic clips through the Windows system voice."
} finally {
    $voice.Dispose()
}
