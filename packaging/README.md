# Packaging

Templates for package managers. `scripts/fill-packaging.sh <version> <SHA256SUMS>`
fills in the version and checksums from a release build. Nothing here is
published automatically: each submission needs the maintainer's approval.

- **Scoop** (`scoop/dockmo.json`): goes into a `dockmo/scoop-bucket` repo (to be created).
- **Homebrew** (`homebrew/dockmo.rb`): goes into a `dockmo/homebrew-tap` repo (to be created).
- **winget** (`winget/`): submitted as a pull request to microsoft/winget-pkgs.

## Releasing

1. Raise the version, merge, and run the Build workflow with "release" set to
   `v<version>` (or push that tag). It
   makes a draft release.
2. On the computer that holds the update key, run
   `node scripts/sign-release.mjs <version> "What's new"`. It checks the draft's
   files, asks for the key's password, and adds the signed update list.
3. Review the draft and publish it. Without step 2, installed copies don't
   hear about the release.

To replace an update key: add the new public key to
`crates/dockmo-server/src/update/keys.txt`, remove the old one, and sign that
release with a key that installed copies already trust (the spare).

The repository must be public before any of these can download releases.
