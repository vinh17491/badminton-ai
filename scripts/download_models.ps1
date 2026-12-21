# Tải model ONNX đã train sẵn (OpenMMLab, Apache-2.0) vào thư mục models/.
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$models = Join-Path $root "models"
New-Item -ItemType Directory -Force $models | Out-Null
$tmp = Join-Path $env:TEMP "badminton-models"
New-Item -ItemType Directory -Force $tmp | Out-Null

$items = @(
  @{ url = "https://download.openmmlab.com/mmpose/v1/projects/rtmposev1/onnx_sdk/yolox_m_8xb8-300e_humanart-c2c7a14a.zip"
     out = "yolox_m_humanart.onnx"
     sha = "3dea6513388889f0fff4b77bf7a26013600321b9eb9ceb0e9a400a82572f5f23" },
  @{ url = "https://download.openmmlab.com/mmpose/v1/projects/rtmposev1/onnx_sdk/rtmpose-m_simcc-body7_pt-body7_420e-256x192-e48f03d0_20230504.zip"
     out = "rtmpose_m_body7_256x192.onnx"
     sha = "5c0a4bf67953e6d2ac43ce15e77dc9d5d354ae18430a47d2c5963a7bc5683e3c" }
)
foreach ($m in $items) {
  $dest = Join-Path $models $m.out
  if ((Test-Path $dest) -and ((Get-FileHash $dest -Algorithm SHA256).Hash -eq $m.sha.ToUpper())) {
    Write-Host "Đã có $($m.out)"; continue
  }
  $zip = Join-Path $tmp ([IO.Path]::GetFileName($m.url))
  Write-Host "Tải $($m.out)..."
  Invoke-WebRequest -Uri $m.url -OutFile $zip -UseBasicParsing
  $dir = Join-Path $tmp ([IO.Path]::GetFileNameWithoutExtension($zip))
  Expand-Archive -Force $zip $dir
  $onnx = Get-ChildItem $dir -Recurse -Filter end2end.onnx | Select-Object -First 1
  Copy-Item $onnx.FullName $dest -Force
  $hash = (Get-FileHash $dest -Algorithm SHA256).Hash
  if ($hash -ne $m.sha.ToUpper()) { throw "Sai checksum $($m.out): $hash" }
  Write-Host "OK $($m.out)"
}
Remove-Item -Recurse -Force $tmp
