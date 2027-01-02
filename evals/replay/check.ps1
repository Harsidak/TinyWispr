# Run from the repository root in PowerShell 7 after building the release binary.
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
python -B -m unittest discover -s evals/bench -p 'test_*.py'
if ($LASTEXITCODE) { throw 'Offline scoring audit failed' }
cargo test --offline --locked --release --test replay_score
if ($LASTEXITCODE) { throw 'Rust replay scoring audit failed' }
$exe = Resolve-Path 'target/release/TinyWispr-Eval.exe'
$folder = New-Item -ItemType Directory -Path (Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid().ToString()))
function Invoke-EvalCheck([int]$Expected, [string[]]$Arguments) {
    $json = & $exe @Arguments 2>$null
    if ($LASTEXITCODE -ne $Expected) { throw "Unexpected exit code $LASTEXITCODE, expected $Expected" }
    if ($Expected -ne 2) { return ($json | ConvertFrom-Json) }
}
try {
    foreach($arguments in @('--verify','--live60 --verify')){
        $trial=Start-Process -FilePath 'target/release/TinyWispr-Trial.exe' -ArgumentList $arguments -PassThru -Wait -WindowStyle Hidden
        if($trial.ExitCode -ne 0){throw "Trial verification failed for $arguments"}
    }
    $core = Invoke-EvalCheck 0 @('evals/replay/core.json')
    if ($core.overall.passed -lt 39 -or $core.overall.unexpected_enters -ne 0 -or $null -ne $core.overall.raw_wer_percent) { throw 'Fixture regression' }
    $extended = Invoke-EvalCheck 0 @('evals/replay/extended.json')
    if ($extended.overall.passed -ne 129 -or $extended.overall.names -ne 48) { throw 'Extended suite regression' }
    $before = Join-Path $folder 'before.json'
    $after = Join-Path $folder 'after.json'
    $inputFile = Join-Path $folder 'case.json'
    $core | ConvertTo-Json -Depth 12 | Set-Content $before -Encoding utf8NoBOM
    $pair = Invoke-EvalCheck 0 @('compare',$before,$before)
    if ($pair.pairs -ne $core.overall.attempts) { throw 'Lost pairs' }
    $core.cases[0].exact = $false
    $core.cases[0].action_ok = $false
    $core.cases[0].unexpected_enter = $true
    $core | ConvertTo-Json -Depth 12 | Set-Content $after -Encoding utf8NoBOM
    $diff = Invoke-EvalCheck 1 @('compare',$before,$after)
    if ($diff.regressed.Count -ne 1 -or $diff.new_action_failures.Count -ne 1) { throw 'Missed mutation' }
    $core.suite_sha256 = '0' * 64
    $core | ConvertTo-Json -Depth 12 | Set-Content $after -Encoding utf8NoBOM
    Invoke-EvalCheck 2 @('compare',$before,$after)
    $case = '{"id":"test","group":"probe","spoken":"Safe token.","expected":"Safe token Mira.","names":["Mira"]}'
    "[$case,$case]" | Set-Content $inputFile -Encoding utf8NoBOM
    Invoke-EvalCheck 2 @($inputFile)
    "[$case]" | Set-Content $inputFile -Encoding utf8NoBOM
    $result = Invoke-EvalCheck 1 @($inputFile)
    if ($result.overall.output.deletions -ne 1 -or $result.overall.missed -ne 1) { throw 'Missing fact escaped scoring' }
    if (($result | ConvertTo-Json -Depth 12) -match 'Safe token|Mira') { throw 'Text leaked to report' }
    'Offline replay checks passed'
} finally {
    foreach ($file in @('before.json','after.json','case.json')) {
        Remove-Item -LiteralPath (Join-Path $folder $file) -ErrorAction SilentlyContinue
    }
    Remove-Item -LiteralPath $folder.FullName
}
# The last negative probe intentionally returns 1. Report success only after
# all assertions and cleanup have completed without throwing.
exit 0
