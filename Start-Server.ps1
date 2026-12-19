param([string]$LanIP='')
$ErrorActionPreference = 'Stop'
Set-Location -LiteralPath $PSScriptRoot
if (-not (Test-Path -LiteralPath '.env')) {
    $bytes = New-Object byte[] 32
    $generator = [Security.Cryptography.RandomNumberGenerator]::Create()
    $generator.GetBytes($bytes)
    $generator.Dispose()
    $password = [BitConverter]::ToString($bytes).Replace('-','')
    "DB_PASSWORD=$password" | Set-Content -LiteralPath '.env' -Encoding ascii
}
$compose = @('compose','-f','compose.yaml')
if ($LanIP) {
    $ip = [IPAddress]::Parse($LanIP)
    if ($ip.ToString() -notmatch '^(10\.|192\.168\.|172\.(1[6-9]|2[0-9]|3[01])\.)') {throw 'Use a private IPv4 address on this server.'}
    $env:SERVER_IP = $ip.ToString()
    $compose += @('-f','compose.lan.yaml')
}
& docker @compose up -d --build
if ($LASTEXITCODE) {throw 'Docker Compose failed.'}
for ($i=0;$i -lt 45;$i++) {
    try {$config = Invoke-RestMethod 'http://127.0.0.1:8787/api/config' -TimeoutSec 2;break}
    catch {Start-Sleep -Seconds 2}
}
if (-not $config) {throw 'Check docker compose logs server'}
if (-not $config.organization) {& docker @compose logs --tail 5 server}
if ($LanIP) {
    & docker @compose cp proxy:/data/caddy/pki/authorities/local/root.crt ./Inventra-CA.crt
    if ($LASTEXITCODE) {throw 'Check Caddy logs and export the public CA certificate.'}
    Write-Host "https://${LanIP}:8443"
}
Write-Host 'http://127.0.0.1:8787'
