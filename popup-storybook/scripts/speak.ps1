param(
    [Parameter(Mandatory=$true)][string]$Book,
    [string]$Only = "",
    [switch]$Replace
)
# Run in Windows PowerShell 5.1 for the WinRT projection. No network or voice enrollment.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Runtime.WindowsRuntime
$synthType = [Windows.Media.SpeechSynthesis.SpeechSynthesizer,Windows.Media.SpeechSynthesis,ContentType=WindowsRuntime]
$streamType = [Windows.Media.SpeechSynthesis.SpeechSynthesisStream,Windows.Media.SpeechSynthesis,ContentType=WindowsRuntime]
$asTask = [System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {
    $_.Name -eq 'AsTask' -and $_.IsGenericMethod -and $_.GetParameters().Count -eq 1 -and
    $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1'
} | Select-Object -First 1
$waitForSpeech = $asTask.MakeGenericMethod($streamType)
$root = Split-Path -LiteralPath (Resolve-Path -LiteralPath $Book).Path
$plan = Get-Content -LiteralPath $Book -Raw -Encoding UTF8 | ConvertFrom-Json
$voices = $synthType::AllVoices
$synth = New-Object $synthType
try {
    foreach ($shot in $plan.shots) {
        foreach ($line in $shot.lines) {
            if (!$line.local -or ($Only -and $Only -ne $line.id)) {continue}
            if ($line.id -notmatch '^[a-zA-Z0-9_-]+$' -or !$line.text) {throw "Invalid line id or text"}
            $path = Join-Path $root ("sound/" + $line.id + ".wav")
            if ((Test-Path -LiteralPath $path) -and !$Replace) {continue}
            [void][IO.Directory]::CreateDirectory((Split-Path -LiteralPath $path))
            $voice = $voices | Where-Object { $_.DisplayName -eq $line.local -or $_.DisplayName -eq ("Microsoft " + $line.local) } | Select-Object -First 1
            if (!$voice) {throw ("No voice " + $line.local + ". Available: " + ($voices.DisplayName -join ', '))}
            $synth.Voice = $voice
            $rate = if ($null -eq $line.rate) {1.0} else {[double]$line.rate}
            $synth.Options.SpeakingRate = $rate
            $pitch = if ($null -eq $line.pitch) {1.0} else {[double]$line.pitch}
            $synth.Options.AudioPitch = $pitch
            $words = if ($line.say) {$line.say} else {$line.text}
            $task = $waitForSpeech.Invoke($null,@($synth.SynthesizeTextToStreamAsync($words)))
            $stream = $task.GetAwaiter().GetResult()
            $reader = [System.IO.WindowsRuntimeStreamExtensions]::AsStreamForRead($stream)
            $data = New-Object System.IO.MemoryStream
            try {
                $reader.CopyTo($data)
                if ($data.Length -le 44) {throw "Empty speech stream"}
                [IO.File]::WriteAllBytes($path,$data.ToArray())
                Write-Output ($line.id + " " + $voice.DisplayName + " " + $data.Length)
            } finally {
                $data.Dispose()
                $reader.Dispose()
                $stream.Dispose()
            }
        }
    }
} finally {$synth.Dispose()}
