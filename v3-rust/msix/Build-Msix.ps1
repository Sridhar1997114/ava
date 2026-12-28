param(
    [string]$PublisherCN = "",
    [string]$IdentityName = "",
    [string]$PublisherDisplay = ""
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$msixRoot = $PSScriptRoot
$stage = Join-Path $msixRoot "stage"
$outMsix = Join-Path $msixRoot "AVA_2.0.0.0_x64.msix"

$makeappx = Get-Command makeappx.exe -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source
if (-not $makeappx) {
    $sdkHit = Get-ChildItem "C:\Program Files (x86)\Windows Kits\10\bin\*\x64\makeappx.exe" -ErrorAction SilentlyContinue | Sort-Object FullName -Descending | Select-Object -First 1
    if ($sdkHit) { $makeappx = $sdkHit.FullName }
}
if (-not $makeappx) {
    Write-Error "makeappx.exe not found. Install the Windows 10/11 SDK (winget install Microsoft.WindowsSDK.10.0.22621) and re-run."
}

if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
New-Item -ItemType Directory -Path $stage -Force | Out-Null
New-Item -ItemType Directory -Path (Join-Path $stage "Assets") -Force | Out-Null
New-Item -ItemType Directory -Path (Join-Path $stage "ort") -Force | Out-Null
New-Item -ItemType Directory -Path (Join-Path $stage "models\parakeet-tdt-0.6b-v3-int8") -Force | Out-Null

Copy-Item (Join-Path $root "target\release\ava.exe") (Join-Path $stage "ava.exe") -Force
Copy-Item (Join-Path $root "assets\ava.ico") (Join-Path $stage "ava.ico") -Force
Copy-Item (Join-Path $root "assets\THIRD_PARTY_LICENSES.txt") (Join-Path $stage "THIRD_PARTY_LICENSES.txt") -Force
Copy-Item (Join-Path $root "assets\ort\onnxruntime.dll") (Join-Path $stage "ort\onnxruntime.dll") -Force
Copy-Item (Join-Path $root "assets\ort\onnxruntime_providers_shared.dll") (Join-Path $stage "ort\onnxruntime_providers_shared.dll") -Force
Copy-Item (Join-Path $root "assets\parakeet-tdt-0.6b-v3-int8\*") (Join-Path $stage "models\parakeet-tdt-0.6b-v3-int8") -Force
Copy-Item (Join-Path $msixRoot "Assets\*") (Join-Path $stage "Assets") -Force

$manifestText = Get-Content (Join-Path $msixRoot "AppxManifest.xml") -Raw -Encoding UTF8
if ($PublisherCN) { $manifestText = $manifestText -replace 'CN=REPLACE-WITH-PARTNER-CENTER-PUBLISHER-ID', $PublisherCN }
if ($IdentityName) { $manifestText = $manifestText -replace 'Name="AGNAA\.AVAVoiceAgent"', ('Name="' + $IdentityName + '"') }
if ($PublisherDisplay) { $manifestText = $manifestText -replace '<PublisherDisplayName>[^<]+</PublisherDisplayName>', ('<PublisherDisplayName>' + $PublisherDisplay + '</PublisherDisplayName>') }

if ($manifestText -match 'REPLACE-WITH-PARTNER-CENTER-PUBLISHER-ID') {
    Write-Warning "AppxManifest.xml still contains placeholder Publisher CN. Pass -PublisherCN 'CN=...' from Partner Center before Store upload!"
}
Set-Content -Path (Join-Path $stage "AppxManifest.xml") -Value $manifestText -Encoding UTF8

if (Test-Path $outMsix) { Remove-Item $outMsix -Force }
& $makeappx pack /o /d $stage /p $outMsix
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
Write-Host ("Built Store package: {0}" -f $outMsix)
