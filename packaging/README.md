# Packaging

Templates for package managers. `scripts/fill-packaging.sh <version> <SHA256SUMS>`
fills in the version and checksums from a release build. Nothing here is
published automatically: each submission needs the maintainer's approval.

- **Scoop** (`scoop/dockmo.json`): goes into a `dockmo/scoop-bucket` repo (to be created).
- **Homebrew** (`homebrew/dockmo.rb`): goes into a `dockmo/homebrew-tap` repo (to be created).
- **winget** (`winget/`): submitted as a pull request to microsoft/winget-pkgs.

The repository must be public before any of these can download releases.
