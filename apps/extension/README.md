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

## Commands

```sh
pnpm --filter extension check
pnpm --filter extension test
pnpm --filter extension build
```
