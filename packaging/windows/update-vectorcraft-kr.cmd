@echo off
chcp 65001 >nul
set "SELF_CMD=%~f0"
powershell -NoProfile -ExecutionPolicy Bypass -Command "$c = (Get-Content -LiteralPath $env:SELF_CMD -Encoding UTF8 | Select-Object -Skip 6) -join [char]10; Invoke-Expression $c"
pause
exit /b
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
Write-Host '[VectorCraft 한국어판] GitHub에서 최신 버전 확인 중...' -ForegroundColor Cyan
$headers = @{ 'User-Agent' = 'VectorCraft-KR-Updater' }
$rel = Invoke-RestMethod -Uri 'https://api.github.com/repos/TWkim9777/vectorcraft/releases/latest' -Headers $headers
$asset = $rel.assets | Where-Object { $_.name -like '*-x64-Setup.exe' } | Select-Object -First 1
if (-not $asset) {
  Write-Host '최신 릴리즈에 설치 파일이 없습니다. 잠시 뒤(빌드 중일 수 있음) 다시 실행해 주세요.' -ForegroundColor Yellow
  exit 1
}
$appDir = Split-Path -Parent $env:SELF_CMD
$tagFile = Join-Path $appDir '.release-tag.txt'
$currentTag = if (Test-Path $tagFile) { (Get-Content -LiteralPath $tagFile -Raw).Trim() } else { '' }
Write-Host "지금 설치된 버전: $(if ($currentTag) { $currentTag } else { '알 수 없음' })"
Write-Host "GitHub 최신 버전: $($rel.tag_name)"
if ($currentTag -eq $rel.tag_name) {
  Write-Host '이미 최신 버전입니다.' -ForegroundColor Green
  $ans = Read-Host '그래도 다시 내려받아 설치할까요? (y/N)'
  if ($ans -notin @('y', 'Y')) { exit 0 }
}
$setup = Join-Path $env:TEMP $asset.name
Write-Host "내려받는 중: $($asset.name) (약 $([math]::Round($asset.size / 1MB)) MB)"
Invoke-WebRequest -Uri $asset.browser_download_url -OutFile $setup -Headers $headers
if (Get-Process vectorcraft -ErrorAction SilentlyContinue) {
  Write-Host '실행 중인 VectorCraft를 닫는 중... (저장 안 한 작업은 사라집니다)'
  Stop-Process -Name vectorcraft -Force -ErrorAction SilentlyContinue
  Start-Sleep -Seconds 1
}
Write-Host '설치 중...'
$p = Start-Process -FilePath $setup -ArgumentList '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/SP-' -Wait -PassThru
Remove-Item -LiteralPath $setup -Force -ErrorAction SilentlyContinue
if ($p.ExitCode -ne 0) {
  Write-Host "설치가 끝나지 않았습니다 (코드 $($p.ExitCode))." -ForegroundColor Red
  exit 1
}
Write-Host "업데이트 완료! ($($rel.tag_name))" -ForegroundColor Green
$exe = Join-Path $appDir 'vectorcraft.exe'
if (Test-Path $exe) { Start-Process -FilePath $exe }
