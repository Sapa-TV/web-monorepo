# Component releases

`cog.toml` defines three independent Cocogitto packages: `backend`, `extension`
and `catalog-contract`. Each package owns its version, changelog, tag queue and
artifact:

- `backend-v<version>` updates `apps/backend/Cargo.toml`, writes
  `apps/backend/CHANGELOG.md`, pushes the GHCR image tagged with the release tag
  and creates a GitHub Release.
- `extension-v<version>` updates `apps/extension/package.json`, writes
  `apps/extension/CHANGELOG.md`, builds the extension from the tag and creates a
  GitHub Release with `extension-<version>.zip` and `extension-<version>.crx`.
  The moving `extension-latest` tag and release carry fixed asset names
  `extension.zip` and `extension.crx`:
  `https://github.com/Sapa-TV/web-monorepo/releases/download/extension-latest/extension.zip`
  and
  `https://github.com/Sapa-TV/web-monorepo/releases/download/extension-latest/extension.crx`.
- `catalog-contract-v<version>` updates
  `packages/catalog-contract/package.json`, writes
  `packages/catalog-contract/CHANGELOG.md` and creates a GitHub Release. It is
  not published to npm.

The pilot extension outside this repository is not part of these releases.

## First release

The repository starts without component tags. An automatic push run does not
create baseline tags until a release tag exists. Run the CI workflow manually
with `release=bootstrap` once to create the initial component tags, changelogs
and artifacts. Later pushes to `main` run `release=auto` after validation.
Bootstrap refuses to run when any component tag already exists.

## Extension signing key

Store the PEM private key for the CRX in the repository secret
`EXTENSION_CRX_KEY`. Use the same key for every extension release. The release
job fails when the secret is missing or Chromium cannot sign the CRX. To enable
browser auto-update later, add `update_url` to the manifest only when an update
server is available.

Component releases are created with `--latest=false` so the GitHub Latest badge
does not represent one component over another.
