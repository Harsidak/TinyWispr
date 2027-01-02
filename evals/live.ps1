# Use a new directory for each independent run. Reuse it only to resume.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Assets,
    [string]$Directory=(Join-Path (Split-Path $PSScriptRoot) '.local/live60-v2'),
    [string]$First,
    [string]$Previous,
    [string]$Dashboard
)
$ErrorActionPreference='Stop'
$exe=Join-Path (Split-Path $PSScriptRoot) 'target/release/TinyWispr-Trial.exe'
if(Get-Process TinyWispr-Trial -ErrorAction SilentlyContinue){throw 'A voice trial is already open.'}
$Assets=(Resolve-Path -LiteralPath $Assets).Path
foreach($name in 'models/en-ru-uk.tzf','models/silero_vad.onnx','dictionary.json'){
    if(!(Test-Path -LiteralPath (Join-Path $Assets $name))){throw "Missing $name in the asset directory"}
}
$Directory=(New-Item -ItemType Directory -Force -Path $Directory).FullName
$reportArgs=@{Directory=$Directory}
if($First){$reportArgs.First=$First}
if($Previous){$reportArgs.Previous=$Previous}
if($Dashboard){$reportArgs.Dashboard=$Dashboard}
$trial=Start-Process -FilePath $exe -ArgumentList @('--live60',('"'+$Assets+'"'),('"'+$Directory+'"')) -WindowStyle Normal -PassThru
& "$PSScriptRoot/voice-report.ps1" @reportArgs -WatchProcess $trial.Id
$series=Get-Content -LiteralPath (Join-Path $Directory 'comparison.json') -Raw | ConvertFrom-Json -NoEnumerate
if($series[-1].n -eq 60){Start-Process (Join-Path $Directory 'dashboard.html')}
