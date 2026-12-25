# Packaging

Templates for package managers. `scripts/fill-packaging.sh <version> <SHA256SUMS>`
fills in the version and checksums from a release build. Nothing here is
published automatically: each submission needs the maintainer's approval.

- **Scoop** (`scoop/dockmo.json`): goes into a `dockmo/scoop-bucket` repo (to be created).
- **Homebrew** (`homebrew/dockmo.rb`): goes into a `dockmo/homebrew-tap` repo (to be created).
- **winget** (`winget/`): submitted as a pull request to microsoft/winget-pkgs.

## Mac app

`macos/bundle.sh` makes and signs `Dockmo.app`. macOS ties permissions such as
Accessibility to the app's signature. Signed ad hoc, every version looks like a
new app and people have to allow it again. Signed with the same certificate
each time, even a self-made one, it stays the same app
(`macos/test-signing.sh` checks this). The first change from ad hoc to a
certificate asks once more. It does not remove the "Not Opened" warning; only a
paid Apple account does.

To use one, set the two repository secrets named in the "Mac app" step of
`.github/workflows/build.yml`: the certificate with its key as a .p12 file in
base64, and that file's password. Losing the key only means
people allow Dockmo once more.

Don't change `macos/Info.plist` or the icon lightly: updates replace only the
program inside the app, and its signature covers those files.

## Install scripts

`install.sh` and `install.ps1` in the repository root fetch the newest
published release, so merge changes to them only when a release that
understands them is out. `--install` first shipped after 0.1.1.

## Releasing

1. Raise the version, merge, and run the Build workflow with "release" set to
   `v<version>` (or push that tag). It makes a draft release.
2. On the computer that holds the update key, run
   `node scripts/sign-release.mjs <version> "What's new"`. It checks the draft's
   files, asks for the key's password, and adds the signed update list.
3. Review the draft and publish it. Without step 2, installed copies don't
   hear about the release.

To replace an update key: add the new public key to
`crates/dockmo-server/src/update/keys.txt`, remove the old one, and sign that
release with a key that installed copies already trust (the spare).

The repository must be public before any of these can download releases.
