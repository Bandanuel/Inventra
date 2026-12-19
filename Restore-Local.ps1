param([Parameter(Mandatory=$true)][string]$Backup)
$ErrorActionPreference='Stop'
$folder=Join-Path $env:LOCALAPPDATA 'local.inventra.client'
if (Get-Process -Name Inventra -ErrorAction SilentlyContinue) {throw 'Close Inventra before restoring.'}
$source=(Resolve-Path -LiteralPath $Backup).Path
New-Item -ItemType Directory -Force -Path $folder | Out-Null
$target=Join-Path $folder 'inventory.db'
$stamp=[Guid]::NewGuid().ToString('N')
$verified=Join-Path $folder "restore-$stamp.db"
foreach ($suffix in @('-wal','-shm','-journal')) {
    if (Test-Path -LiteralPath "$target$suffix") {throw 'Close the app cleanly and check SQLite journal files first.'}
}
& (Join-Path $PSScriptRoot 'Inventra-Server.exe') --restore $source $verified
if ($LASTEXITCODE) {throw 'Backup check failed'}
if (Test-Path -LiteralPath $target) {
    $previous=Join-Path $folder "previous-$stamp.db"
    [System.IO.File]::Replace($verified,$target,$previous)
    Write-Host "Previous database saved to $previous"
} else {[System.IO.File]::Move($verified,$target)}
Write-Host "Restored to $target"
