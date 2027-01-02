# PowerShell 7. Launch from any directory after compiling the release evaluator.
[CmdletBinding()]
param([switch]$Windows,[switch]$Notepad,[switch]$Open,[string[]]$Report=@())
$ErrorActionPreference='Stop'
$PSNativeCommandUseErrorActionPreference=$false
$root=Split-Path $PSScriptRoot
$exe=Join-Path $root 'target/release/TinyWispr-Eval.exe'
if(!(Test-Path $exe)){throw 'Build TinyWispr-Eval first. See evals/README.md.'}
$dir=Join-Path $root ('.local/evals/'+[datetime]::UtcNow.ToString('yyyyMMdd-HHmmss-fff'))
New-Item -ItemType Directory -Path $dir -Force | Out-Null
$bundle=@()
$failed=$false
$incomplete=@()
foreach($key in @('core','extended','windows','notepad')){
    $path=Join-Path $dir "$key.json"
    if($key -in @('windows','notepad')){
        if($key -eq 'windows' -and !$Windows){continue}
        if($key -eq 'notepad'){
            if(!$Notepad){continue}
            if(Get-Process Notepad -ErrorAction SilentlyContinue){Write-Warning 'Notepad already open. Leaving it untouched.'; $incomplete+=$key; continue}
        }
        Write-Host 'Waiting for the disposable Windows test editor. Click it if needed.'
        $errPath=Join-Path $dir "$key-error.txt"
        $proc=Start-Process -FilePath $exe -ArgumentList $key -WindowStyle $(if($key -eq 'windows'){'Normal'}else{'Hidden'}) -PassThru -RedirectStandardOutput $path -RedirectStandardError $errPath
        Start-Sleep -Milliseconds 700
        if($key -eq 'notepad'){
            $shell=New-Object -ComObject WScript.Shell
            for($attempt=0; $attempt -lt 6 -and !$proc.HasExited; $attempt++){
                Start-Sleep -Milliseconds 650
                $editor=@(Get-Process Notepad -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowTitle -like "*TinyWisprProbe-$($proc.Id)-*" })
                if(!$proc.HasExited -and $editor.Count -eq 1){
                    $null=$shell.AppActivate($editor[0].Id)
                }
            }
        }elseif(!$proc.HasExited){
            # Only request activation of this child. The native probe independently
            # verifies its own HWND and focused control before any insertion.
            $shell=New-Object -ComObject WScript.Shell
            $null=$shell.AppActivate($proc.Id)
            Start-Sleep -Milliseconds 350
            if(!$proc.HasExited){$null=$shell.AppActivate('TinyWispr • delivery test')}
        }
        $proc.WaitForExit()
        $code=$proc.ExitCode
        if($code -notin @(0,1)){
            Write-Warning "Windows test incomplete. $(Get-Content $errPath -Raw)"
            $incomplete+=$key
            continue
        }
    }else{
        & $exe (Join-Path $PSScriptRoot "replay/$key.json") > $path
        $code=$LASTEXITCODE
        if($code -notin @(0,1)){throw "Failed to run $key"}
    }
    $data=Get-Content $path -Raw | ConvertFrom-Json
    if(!$data.cases.Count){throw "No results for $key"}
    $failed=$failed -or $code -ne 0
    $bundle+=@{label=$key;data=$data}
    Write-Host "$key  $($data.cases.Count) cases, status $code"
}
foreach($path in $Report){
    $data=Get-Content -LiteralPath $path -Raw | ConvertFrom-Json
    if($data.schema -notin @(1,'windows-1') -or !$data.cases.Count){throw 'Invalid additional report'}
    $kind=if($data.schema -eq 'windows-1'){'Windows'}elseif($data.overall.wav_count){'WAV'}else{'Text'}
    $bundle+=@{label="$kind $($bundle.Count-1)";data=$data}
}
# Encode data rather than inserting arbitrary JSON in a script context.
$payload=[Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes((ConvertTo-Json -InputObject $bundle -Depth 16 -Compress)))
$out=Join-Path $dir 'dashboard.html'
$html=(Get-Content (Join-Path $PSScriptRoot 'dashboard/index.html') -Raw).Replace('__REPORTS__',$payload)
if($incomplete.Count){
    $html=$html.Replace('<main>',"<main><p class='state bad'>Incomplete tests · $($incomplete -join ', ')</p>")
}
$html | Set-Content $out -Encoding utf8NoBOM
Write-Output $out
if($Open){Start-Process -FilePath $out}
if($incomplete.Count){exit 2}
if($failed){exit 1}
exit 0
