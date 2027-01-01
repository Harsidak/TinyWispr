# Disposable per-user installation. Never uninstall over a real user's settings.
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path -Parent $PSScriptRoot)
$dir = Join-Path $env:LOCALAPPDATA 'Programs\TinyWispr'
$start = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs'
$key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\TinyWispr'
if ((Test-Path $dir) -or (Test-Path $key) -or (Test-Path "$start\TinyWispr*.lnk") -or
    (Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -ErrorAction SilentlyContinue).TinyWispr) {
    throw 'Run the installer smoke test on a clean Windows profile.'
}
function Invoke-Checked([string]$File,[string]$Arguments) {
    $proc = Start-Process -FilePath $File -ArgumentList $Arguments -WindowStyle Hidden -Wait -PassThru
    if ($proc.ExitCode -ne 0) { throw "$File exited with code $($proc.ExitCode)" }
}
$setup = (Resolve-Path dist/TinyWispr-Setup.exe).Path
Invoke-Checked $setup '/S'
foreach ($file in 'TinyWispr.exe','TinyWispr-Trial.exe') {
    if ((Get-FileHash "$dir\$file").Hash -ne (Get-FileHash "target\release\$file").Hash) { throw $file }
}
foreach ($name in 'en-ru-uk.tzf','silero_vad.onnx') {
    if ((Get-FileHash "$dir\models\$name").Hash -ne (Get-FileHash "target\models\$name").Hash) { throw $name }
}
Invoke-Checked "$dir\TinyWispr-Trial.exe" '--verify'
if (!(Test-Path "$start\TinyWispr.lnk") -or !(Test-Path "$start\TinyWispr Voice Trial.lnk")) { throw 'Shortcut missing' }
if ((Get-FileHash "$dir\dictionary.json").Hash -ne (Get-FileHash packaging/dictionary.json).Hash) {throw 'Unexpected dictionary'}
Add-Content "$dir\dictionary.json" ' '
$before = (Get-FileHash "$dir\dictionary.json").Hash
Invoke-Checked $setup '/S'
if ($before -ne (Get-FileHash "$dir\dictionary.json").Hash) {throw 'Upgrade replaced the dictionary'}
Invoke-Checked "$dir\Uninstall.exe" '/S'
if ((Test-Path "$dir\TinyWispr.exe") -or (Test-Path "$start\TinyWispr.lnk") -or (Test-Path $key)) {throw 'Uninstall failed'}
if ($before -ne (Get-FileHash "$dir\dictionary.json").Hash) {throw 'Uninstall removed user data'}
Remove-Item -LiteralPath "$dir\dictionary.json"
if (!(Get-ChildItem -LiteralPath $dir -Force)) { Remove-Item -LiteralPath $dir }
'Verified both binaries, speech models, voice trial, shortcuts, upgrade and uninstall.'
