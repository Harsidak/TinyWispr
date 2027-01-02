# Windows PowerShell 5.1 with local SAPI voices. PCM bytes stay in the pipe.
$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Speech
$v=New-Object System.Speech.Synthesis.SpeechSynthesizer
$voices=@($v.GetInstalledVoices() | Where-Object {$_.Enabled -and $_.VoiceInfo.Culture.Name -like 'en-*'} | ForEach-Object {$_.VoiceInfo.Name})
if(!$voices.Count){throw 'An English desktop voice is required'}
$fmt=New-Object System.Speech.AudioFormat.SpeechAudioFormatInfo(16000,[System.Speech.AudioFormat.AudioBitsPerSample]::Sixteen,[System.Speech.AudioFormat.AudioChannel]::Mono)
$items=Get-Content -LiteralPath "$PSScriptRoot\..\replay\speech.template.json" -Raw -Encoding UTF8 | ConvertFrom-Json
foreach($row in $items){
    if($row.group -eq 'whisper'){continue}
    $index=[int]($row.id.Split('_')[-1])-1
    $voice=$voices[$index % [Math]::Min([int]2,[int]$voices.Count)]
    $v.SelectVoice($voice)
    $v.Rate=if($row.group -eq 'fast'){4}else{0}
    $stream=New-Object IO.MemoryStream
    $v.SetOutputToAudioStream($stream,$fmt)
    $v.Speak($row.spoken)
    $v.SetOutputToNull()
    [Console]::WriteLine(($row.id+'|'+$voice+'|'+[Convert]::ToBase64String($stream.ToArray())))
    $stream.Dispose()
}
$v.Dispose()
