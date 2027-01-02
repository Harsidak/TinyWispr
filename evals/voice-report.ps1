# PowerShell 7. A local-only report. No audio, raw dictation or prompt strings are exported.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Directory,
    [string]$First,
    [string]$Previous,
    [string]$Dashboard,
    [int]$WatchProcess=0
)
$ErrorActionPreference='Stop'
function Measure-VoiceRun($records,[string]$label,[int]$misreads) {
    $rows=@($records)
    $ms=@($rows | Where-Object { $null -ne $_.delay } | ForEach-Object { [int]$_.delay } | Sort-Object)
    $n=$ms.Count
    $summary=[ordered]@{
        label=$label; n=$rows.Count; misreads=$misreads; words=0; errors=0; raw=0
        names=0; miss=0; extra=0; perfect=0; actions=0; inserted=$n
        median=$null; p95=$null; groups=@{}
    }
    if($n){
        $summary.median=($ms[[math]::Floor(($n-1)/2)] + $ms[[math]::Floor($n/2)])/2
        $summary.worst=$ms[-1]
        $summary.p95=$ms[[math]::Ceiling(0.95*$n)-1]
    }
    foreach($row in $rows){
        $g=$row.group
        if($g -notin @('Everyday','Fast','Whisper','Difficult words','Names','Literal')){throw 'Unknown trial condition'}
        if(!$summary.groups.ContainsKey($g)){$summary.groups[$g]=@{words=0;errors=0}}
        $f=$row.final_
        if($f.n -le 0 -or $row.raw.n -ne $f.n){throw 'Invalid word count'}
        $edits=$f.s+$f.d+$f.i
        $summary.words+=$f.n
        $summary.errors+=$edits
        $summary.raw+=($row.raw.s+$row.raw.d+$row.raw.i)
        $summary.names+=$f.names
        $summary.miss+=$f.miss
        $summary.extra+=$f.extra
        $summary.perfect+=[int]($edits -eq 0)
        $summary.actions+=[int]$row.command
        $summary.groups[$g].words+=$f.n
        $summary.groups[$g].errors+=$edits
    }
    return $summary
}
function Read-VoiceRun([string]$path,[string]$label){
    $data=Get-Content -LiteralPath $path -Raw | ConvertFrom-Json
    if($data.Count -ne 2){throw 'Expected saved TinyWispr trial scores'}
    $summary=Measure-VoiceRun $data[0] $label $data[1]
    if($label -eq 'Live 60' -and $summary.n -gt 0){
        $bankPath=Join-Path $PSScriptRoot 'replay/speech.template.json'
        $revision=(Get-FileHash $bankPath -Algorithm SHA256).Hash.ToLowerInvariant()
        $bank=Get-Content $bankPath -Raw | ConvertFrom-Json
        $identified=@($data[0] | Where-Object { $_.prompt_id }).Count
        $summary.verifiedIds=$identified -eq $summary.n
        $summary.reviewed=@($data[0] | Where-Object { $_.reviewed }).Count
        if($identified){
            for($i=0;$i -lt $summary.n;$i++){
                if($data[0][$i].prompt_id -cne "$revision/$($bank[$i].id)"){throw 'Mismatched prompt ID or revision. Preserve these scores and investigate before comparing.'}
            }
        }
    }
    # Word counts can flag a sequencing problem. They cannot reconstruct speech.
    if($label -eq 'Live 60' -and $summary.n -ge 40){
        $bank=Get-Content (Join-Path $PSScriptRoot 'replay/speech.template.json') -Raw | ConvertFrom-Json
        $same=0; $next=0
        $stop=[math]::Min([int]$summary.n,59)
        for($i=30;$i -lt $stop;$i++){
            $score=$data[0][$i].final_
            $length=$score.n-$score.d+$score.i
            $same+=[int]($length -eq $score.n)
            $next+=[int]($length -eq ($bank[$i+1].spoken -split '\s+').Count)
        }
        $summary.alignment=@{same=$same;next=$next;total=$stop-30;flag=($next -ge 0.6*($stop-30) -and $next-$same -ge 5)}
    }
    return $summary
}
$prior=@()
if($First){$prior+=Read-VoiceRun $First 'First 30'}
if($Previous){$prior+=Read-VoiceRun $Previous 'Previous 30'}
foreach($run in $prior){if($run.n -ne 30){throw 'Incomplete baseline'}}
$template=if($Dashboard){Get-Content -LiteralPath $Dashboard -Raw}else{Get-Content (Join-Path $PSScriptRoot 'dashboard/index.html') -Raw}
if(!$template.Contains('<main>') -or $template.Contains('id="voiceProgress"')){throw 'Use an original dashboard template'}
$panel=Get-Content (Join-Path $PSScriptRoot 'dashboard/voice.html') -Raw
$inputPath=Join-Path $Directory 'trial-current.json'
$out=Join-Path $Directory 'dashboard.html'
$comparison=Join-Path $Directory 'comparison.json'
$last=-1
$watch=if($WatchProcess){Get-Process -Id $WatchProcess -ErrorAction SilentlyContinue}
do {
    $current=if(Test-Path -LiteralPath $inputPath){Read-VoiceRun $inputPath 'Live 60'}else{Measure-VoiceRun @() 'Live 60' 0}
    if($current.n -gt 60){throw 'Invalid live trial length'}
    if($current.n -ne $last){
        $json=ConvertTo-Json -InputObject ($prior+@($current)) -Depth 8 -Compress
        $base64=[Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes($json))
        $template.Replace('<main>','<main>'+$panel.Replace('__LIVE__',$base64)) | Set-Content -LiteralPath "$out.tmp" -Encoding utf8NoBOM
        [IO.File]::Move("$out.tmp",$out,$true)
        $json | Set-Content -LiteralPath $comparison -Encoding utf8NoBOM
        $last=$current.n
    }
    if($current.n -eq 60 -or !$watch -or $watch.HasExited){break}
    Start-Sleep -Seconds 2
}while($true)
Write-Output $out
