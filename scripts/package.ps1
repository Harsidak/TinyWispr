# Run in PowerShell 7 from a Windows x64 host after cargo build --release --bins.
param([string]$ModelDir, [string]$NsisZip)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
Set-Location (Split-Path -Parent $PSScriptRoot)
New-Item -ItemType Directory -Force target/models, target/tools, dist | Out-Null

function Assert-Digest([string]$Path, [string]$Expected) {
    if ((Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash -ne $Expected) {
        throw "Checksum failed for $Path"
    }
}
function Get-Asset([string]$Url,[string]$Path,[string]$Expected) {
    if (!(Test-Path -LiteralPath $Path)) {
        Invoke-WebRequest -Uri $Url -OutFile "$Path.part" -MaximumRetryCount 3
        Assert-Digest "$Path.part" $Expected
        Move-Item -LiteralPath "$Path.part" -Destination $Path -Force
    }
    Assert-Digest $Path $Expected
}
$rev = '0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239'
$root = "https://huggingface.co/TelegramMessenger/TinyASR/resolve/$rev/models"
function Add-Model([string]$Name,[string]$Packed,[string]$Digest) {
    $file = "target/models/$Name"
    if ($ModelDir) {
        Copy-Item -LiteralPath (Join-Path $ModelDir $Name) -Destination $file -Force
    } else {
        Get-Asset "$root/$Name.gz" "$file.gz" $Packed
        $source = [IO.File]::OpenRead((Resolve-Path "$file.gz").Path)
        try {
            $gzip = [IO.Compression.GZipStream]::new($source,[IO.Compression.CompressionMode]::Decompress)
            $output = [IO.File]::Create((Join-Path $PWD $file))
            try { $gzip.CopyTo($output) } finally { $output.Dispose(); $gzip.Dispose() }
        } finally { $source.Dispose() }
    }
    Assert-Digest $file $Digest
}
Add-Model 'en-ru-uk.tzf' '5215d4e6c90b9c119f1267862d83833ba5b6ea9c28c5df4ebefe4265e26f2f53' '78ab8bfdf294829dcc804ec9403283bb9ce4e69483ea59812c49ea5934b7ee69'
Add-Model 'silero_vad.onnx' '4f4fd094f7d05a852d037c5c190c91fd2c0b87047f4f788da63ad7322e7fbc13' 'f6f4407b41e05e277e7f5cfd9b9ae957b1dfe763c6076a934734c0b448e09b31'
$hash = 'ba63dffc4410ee89193e1cb5a41989991bd77c61068da17e3156d136b7b0b3d8'
if (!$NsisZip) {
    $NsisZip = 'target/tools/nsis.zip'
    Get-Asset 'https://github.com/tauri-apps/binary-releases/releases/download/nsis-3.13/nsis-3.13.zip' $NsisZip $hash
}
Assert-Digest $NsisZip $hash
Expand-Archive -LiteralPath $NsisZip -DestinationPath target/tools -Force
& .\target\tools\nsis-3.13\makensis.exe /V2 packaging\setup.nsi
if ($LASTEXITCODE) { throw 'NSIS failed' }
$sha = (Get-FileHash dist/TinyWispr-Setup.exe).Hash.ToLowerInvariant()
"$sha  TinyWispr-Setup.exe" | Set-Content -Encoding ascii dist/SHA256SUMS.txt
