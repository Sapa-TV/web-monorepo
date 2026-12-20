# Extension

Manifest V3 extension for Twitch content scripts. The background service worker
is the only part that downloads the emote catalog.

## Catalog transport

The shared protocol lives in `crates/catalog-model/src/transport.rs` and is
generated into `@sapa-tv-ru/catalog-contract` as `CATALOG_TRANSPORT`. The
endpoint returns a ZIP archive with `manifest.json` at the archive root and all
asset paths relative to that root. The backend serves it at
`GET /api/catalog/archive`.

## Catalog URL

`src/config.ts` holds the default catalog URL and its matching host permission.
The options page stores `catalogUrl` in `chrome.storage.local`. A custom origin
needs its host permission, so the options page requests
`optional_host_permissions` on save.

## Fallbacks

The background service worker loads the catalog in this order: remote archive,
cached archive, bundled local archive, unavailable. The remote request has a
3000 ms timeout and sends `If-None-Match` when a cached ETag exists. Cache
entries live in IndexedDB.

The local archive is optional. Put it at `public/catalog/archive.zip` to include
it in the build. It uses the same ZIP format and manifest as the remote archive.

## Browser smoke test

```sh
pnpm --filter extension test:browser
```

The smoke test builds the extension, starts the backend with a temporary catalog
and without `CORS_ORIGINS`, opens unpacked Chromium, loads a Twitch page and
checks that the content script received the remote catalog through the
background worker. It adds `http://127.0.0.1/*` to the copied manifest so the
local backend can be reached without an interactive permission prompt.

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
