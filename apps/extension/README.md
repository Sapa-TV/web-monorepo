# Extension

Manifest V3 extension for Twitch content scripts. The background service worker
is the only part that downloads, decodes and validates the emote catalog.

## Catalog contract and transport

The shared contract lives in `crates/catalog-model`. It generates the catalog
OpenAPI schema, TypeScript types, JSON Schema runtime parser, limits and
compatibility policy into `@sapa-tv-ru/catalog-contract`. The backend and the
extension use the same manifest and archive limits.

The transport is a ZIP archive with `manifest.json` at the archive root and all
asset paths relative to that root. The backend serves it at
`GET /api/catalog/archive`. The manifest has no separate version field:
compatibility is defined by the transport version and contract package.

## Catalog URL

`src/config.ts` holds the default catalog URL and its matching host permission.
The options page stores `catalogUrl` in `chrome.storage.local`. A custom origin
needs its host permission, so the options page requests
`optional_host_permissions` on save.

A normalized catalog URL defines one identity: request URL, host permission and
cache key. Changing the URL cancels an in-flight load for the old URL and
removes its cached archive.

## Loading and delivery

The background service worker loads the catalog in this order: remote archive,
cached archive, bundled local archive, unavailable. The remote request has a
3000 ms timeout and sends `If-None-Match` when a cached ETag exists. Cache
entries live in IndexedDB keyed by catalog URL.

The archive is decoded once in the background. The manifest is validated by the
contract parser, archive entries are bounded by contract limits, and only
referenced files are accepted. Content receives the validated manifest and asset
bytes over the extension port; it never receives archive bytes. Asset transfers
acknowledge each chunk, have a timeout, and revoke object URLs when the catalog
is replaced or the page unloads.

The local archive is optional. Put it at `public/catalog/archive.zip` to include
it in the build. It uses the same ZIP format and manifest as the remote archive.

## Browser smoke test

```sh
pnpm --filter extension test:browser
```

The smoke test builds the extension, starts the backend with a temporary catalog
and without `CORS_ORIGINS`, opens unpacked Chromium, loads a Twitch page and
checks that the background worker fetched and cached the remote catalog for the
configured URL. It adds `http://127.0.0.1/*` to the copied manifest so the local
backend can be reached without an interactive permission prompt.

Install Playwright Chromium once before the first run:

```sh
pnpm --filter extension exec playwright-core install chromium
```

Branded Chrome builds no longer support `--load-extension`. Set `CHROME_PATH` to
a Chromium or Chrome for Testing executable to use another browser. Set
`HEADED=1` to watch the browser.

## Release

`manifest.config.ts` reads `version` from `package.json`. The `extension-v*`
release builds `dist`, checks the manifest version and writes
`release/extension-<version>.zip` plus a signed
`release/extension-<version>.crx`. CRX signing requires `EXTENSION_CRX_KEY_PATH`
to point to the PEM private key; set the `EXTENSION_CRX_KEY` repository secret
for CI. See `docs/release.md`.

```sh
EXTENSION_CRX_KEY_PATH=/path/to/key.pem \
	pnpm --filter extension exec node scripts/package-release.mjs --version <version>
```

## Commands

```sh
pnpm --filter extension check
pnpm --filter extension test
pnpm --filter extension build
pnpm --filter extension test:browser
```
