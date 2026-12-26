# Workspace tasks
#   just          — list recipes
#   just run      — run the backend
#   just dev      — backend + frontend dev servers in separate windows
#   just dev-admin — seed local dev admin session (cookie sapa_session=devtoken123)
#   just gen      — generate OpenAPI spec to generated/openapi.json
#   just gen-catalog — generate catalog contract spec, transport contract and TS types
#   just sqlx-prepare — regenerate sqlx offline metadata (.sqlx) after query/migration changes
#   just sqlx-check — verify sqlx offline metadata (.sqlx) is up to date
#   just google-key — print GOOGLE_SERVICE_ACCOUNT_KEY_BASE64=... from secrets/google-sa.json
#   just lint     — run custom ast-grep lints (own code only)
#   just lint-test — run ast-grep rule tests (CI-ready)
#   just lint-handlers — check that utoipa handlers stay within 20 lines
#   just astg-update — refresh ast-grep test snapshots after editing rules/cases
#   just astg-one   — run one ast-grep rule test suite (id = rule id)
#   just astg-inspect — show why files/rules are scanned or skipped
#   just astg-pat   — check an ast-grep pattern against Rust code from stdin
#   just check-layers — check the crate dependency graph against arch/layers.json
#   just check      — everything CI runs: layers, ast-grep, handlers, sqlx, fmt, clippy, tests
#   just clippy-linux — clippy on Linux in Docker (Windows never compiles cfg(unix) code)

set dotenv-load
set dotenv-filename := ".env.dev"

# Default: show recipes
default:
    @just --list

# Run the backend (port from config.toml / PORT env, default 3000)
run:
    cargo run -p backend

# Start backend + frontend dev servers in separate terminal windows
dev:
    powershell -NoProfile -Command "Start-Process powershell -ArgumentList '-NoExit','-Command','cargo run -p backend'; Start-Process powershell -ArgumentList '-NoExit','-Command','Set-Location apps/frontend; pnpm run dev'"

# Seed a local dev admin + 30-day session into data/server.db (prints the cookie)
dev-admin:
    node --no-warnings apps/backend/scripts/dev-admin-session.mjs

# Generate OpenAPI spec file
gen path='generated/openapi.json':
    cargo run -p gen-openapi -- {{path}}

# Generate catalog contract spec and TS types
gen-catalog path='generated/catalog.openapi.json':
    cargo run -p gen-catalog-contract -- {{path}}
    pnpm --filter @sapa-tv-ru/catalog-contract build

# Regenerate sqlx offline metadata (.sqlx): run after query or migration changes, then commit .sqlx
sqlx-prepare:
    powershell -NoProfile -ExecutionPolicy Bypass -File apps/backend/scripts/sqlx-prepare.ps1

# Verify sqlx offline metadata (.sqlx) is up to date without modifying it
sqlx-check:
    powershell -NoProfile -ExecutionPolicy Bypass -File apps/backend/scripts/sqlx-prepare.ps1 -Check

# Print GOOGLE_SERVICE_ACCOUNT_KEY_BASE64=<...> for a key file (default: secrets/google-sa.json)
google-key path='secrets/google-sa.json':
    powershell -NoProfile -ExecutionPolicy Bypass -File apps/backend/scripts/google-key.ps1 -Path '{{path}}'

# Generate OpenAPI spec + TS REST client for @sapa-tv-ru/api-client
gen-client:
    just gen
    pnpm --filter @sapa-tv-ru/api-client build

# Custom ast-grep lints, only own code, all targets
lint:
    pnpm exec ast-grep scan

# Run ast-grep rule test suites
lint-test:
    pnpm exec ast-grep test

# Check that utoipa handlers in crates/api stay within 20 lines
lint-handlers:
    node tools/check-handler-lines.mjs

# Refresh committed ast-grep rule test snapshots after editing rules/cases
astg-update:
    pnpm exec ast-grep test -U

# Run a single ast-grep rule test suite, e.g. `just astg-one no-control-flow-in-api`
astg-one id:
    pnpm exec ast-grep test -f {{id}}

# Show why ast-grep scans or skips each file/rule (debug `files`/`ignores` scoping)
astg-inspect:
    pnpm exec ast-grep scan --inspect entity

# Check an ast-grep pattern against Rust code from stdin, e.g. `code | just astg-pat 'if $C { $$$B }'`
astg-pat pattern:
    pnpm exec ast-grep run -p '{{pattern}}' -l rust --stdin

# Check the crate dependency graph against arch/layers.json
check-layers:
    node tools/check-layers.mjs

# Run every check CI runs
check: check-layers lint lint-test lint-handlers
    just sqlx-check
    cargo fmt --all --check
    cargo clippy --workspace --all-targets
    cargo test --doc -p domain
    cargo nextest run --workspace
    pnpm check:generated

# Clippy against Linux targets in Docker; Windows skips cfg(unix) code, CI does not
clippy-linux:
    MSYS_NO_PATHCONV=1 docker run --rm -v "{{justfile_directory()}}:/app" -w /app -e SQLX_OFFLINE=true -v sapa-rustup:/usr/local/rustup -v sapa-cargo:/usr/local/cargo -v sapa-target-linux:/app/target rust:1 sh -ce "rustup toolchain install --profile minimal && rustup component add clippy && cargo clippy --workspace --all-targets"

# Encrypt .env -> .env.sops (needs sops + age, uses .sops.yaml)
encrypt-env:
    sops -e --input-type dotenv --output-type dotenv .env > .env.sops
