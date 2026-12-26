param(
    [Parameter(Mandatory=$true)][string]$CertificateThumbprint,
    [Parameter(Mandatory=$true)][string]$SignTool,
    [string]$TimestampUrl = 'http://timestamp.digicert.com'
)
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path -Parent $PSScriptRoot)
$thumbprint = $CertificateThumbprint.Replace(' ', '')
$cert = Get-Item "Cert:\CurrentUser\My\$thumbprint" -ErrorAction Stop
if (-not $cert.HasPrivateKey) { throw 'Certificate has no accessible private key.' }
if ($cert.NotAfter -lt (Get-Date)) { throw 'Certificate is expired.' }
if (-not ($cert.EnhancedKeyUsageList.ObjectId -contains '1.3.6.1.5.5.7.3.3')) { throw 'Certificate is not for code signing.' }

function Sign-File([string]$Path) {
    & $SignTool sign /sha1 $thumbprint /fd SHA256 /tr $TimestampUrl /td SHA256 $Path
    if ($LASTEXITCODE -ne 0) { throw "Signing failed: $Path" }
    & $SignTool verify /pa /v $Path
    if ($LASTEXITCODE -ne 0) { throw "Windows trust verification failed: $Path" }
}
$engineDir = Join-Path (Get-Location) 'target\signing'
New-Item -ItemType Directory -Force $engineDir | Out-Null
$engine = Join-Path $engineDir 'Pso2Patch.exe'
$csc = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
& $csc /nologo /optimize+ /target:exe /platform:x64 "/out:$engine" backend\Pso2Engine.cs backend\ArchiveTransaction.cs backend\Pso2Cli.cs
if ($LASTEXITCODE -ne 0) { throw 'PSO2 backend compile failed.' }
Sign-File $engine
$env:PSO2_ENGINE_EXE = $engine
try {
    cargo build --release --locked
    if ($LASTEXITCODE -ne 0) { throw 'Launcher compile failed.' }
} finally {
    Remove-Item Env:PSO2_ENGINE_EXE -ErrorAction SilentlyContinue
}
Sign-File 'target/release/lockdown_localization.exe'
Get-FileHash 'target/release/lockdown_localization.exe' -Algorithm SHA256
