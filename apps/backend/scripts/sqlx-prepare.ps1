# Regenerates or verifies sqlx offline metadata (.sqlx).
# Rule: changed a query or a migration -> run `just sqlx-prepare` -> commit updated .sqlx.
param([switch]$Check)
$ErrorActionPreference = "Stop"

$backendDir = Join-Path $PSScriptRoot ".."
$repoDir = Join-Path (Join-Path $backendDir "..") ".."
$storageDir = Join-Path $repoDir "crates\storage-sqlite"
$dbPath = Join-Path $repoDir "data\server.db"
New-Item -ItemType Directory -Force -Path (Split-Path $dbPath) | Out-Null
# Same DB the app uses via .env; absolute because query! macros expand under a
# rustc whose cwd is the workspace root.
$env:DATABASE_URL = "sqlite:" + ($dbPath -replace '\\', '/') + "?mode=rwc"
Remove-Item Env:SQLX_OFFLINE -ErrorAction SilentlyContinue

Push-Location $storageDir
try {
    sqlx database create
    if ($LASTEXITCODE -ne 0) { throw "sqlx database create failed" }

    sqlx migrate run
    if ($LASTEXITCODE -ne 0) { throw "sqlx migrate run failed" }

    if ($Check) {
        cargo sqlx prepare --check -- --all-targets
    } else {
        cargo sqlx prepare -- --all-targets
    }
    if ($LASTEXITCODE -ne 0) { throw "cargo sqlx prepare failed" }
} finally {
    Pop-Location
}
