param([string]$Restore='')
$ErrorActionPreference='Stop'
Set-Location -LiteralPath $PSScriptRoot
$stamp=Get-Date -Format yyyyMMddHHmmss
$database='inventra'
if (Test-Path .env) {
    $name=Get-Content -LiteralPath .env | Where-Object {$_ -match '^DB_NAME=[a-z0-9_]+$'} | Select-Object -Last 1
    if ($name) {$database=$name.Split('=')[1]}
}
function Invoke-DatabaseCommand {
    & docker compose exec -T database @args
    if ($LASTEXITCODE) {throw 'PostgreSQL command failed'}
}
if ($Restore) {
    $file=(Resolve-Path -LiteralPath $Restore).Path
    $new="inventra_$stamp"
    & docker compose cp "$file" "database:/tmp/$stamp.dump"
    if ($LASTEXITCODE) {throw 'Copy failed'}
    Invoke-DatabaseCommand createdb -U inventra $new
    Invoke-DatabaseCommand pg_restore --single-transaction --exit-on-error -U inventra -d $new "/tmp/$stamp.dump"
    Invoke-DatabaseCommand psql -v ON_ERROR_STOP=1 -U inventra -d $new -c 'DELETE FROM sessions'
    Write-Host "Verified restore to $new. Original database is unchanged."
    if ((Read-Host "Type $new to switch Inventra to this database") -eq $new) {
        $lines=@(Get-Content -LiteralPath .env | Where-Object {$_ -notmatch '^DB_NAME='})
        $lines+="DB_NAME=$new"
        $lines | Set-Content -LiteralPath .env -Encoding ascii
        & docker compose up -d server
        if ($LASTEXITCODE) {throw 'Server restart failed'}
    }
} else {
    New-Item -ItemType Directory -Force -Path backups | Out-Null
    Invoke-DatabaseCommand pg_dump -U inventra -Fc --exclude-table-data=sessions -d $database -f "/tmp/$stamp.dump"
    & docker compose cp "database:/tmp/$stamp.dump" "./backups/$stamp.dump"
    if ($LASTEXITCODE) {throw 'Copy failed'}
    Write-Host "backups/$stamp.dump"
}
Invoke-DatabaseCommand rm -f "/tmp/$stamp.dump"
