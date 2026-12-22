<picture>
  <source media="(prefers-color-scheme: dark)" srcset="brand/mark-on-dark.svg">
  <img src="brand/mark.svg" alt="Dockmo" width="56">
</picture>

# Contributing to Dockmo

Thanks for helping! Dockmo is a free hobby project.

- Keep dependencies minimal and permissively licensed (MIT, Apache-2.0, BSD,
  ISC, Zlib). Pin versions and commit lockfiles.
- No telemetry, no outbound connections by default. Any internet feature must
  be opt-in, labeled, direct to the service, and listed in docs/PRIVACY.md.
- Phones send action IDs only. Never add an API that runs a command, path or
  script sent by the phone.
- All user-facing text goes through `t()` with keys in
  `web/shared/i18n/en.json`.
- Before a pull request: `cargo fmt --all`, `cargo clippy --all-targets -- -D warnings`,
  `cargo test`, and in `web/`: `npm run typecheck && npm test && npm run build`.
- Write original code. Don't copy code, designs or text from other projects.

## Keep secrets out

Install [gitleaks](https://github.com/gitleaks/gitleaks), then turn on the
check once per clone:

```sh
git config core.hooksPath .githooks
```

It stops a commit that contains a key, token, personal email or home folder
path. CI runs the same check. If a secret does get pushed, revoke it first;
deleting the commit is not enough.

## Be kind

Be respectful and patient. Maintainers may remove comments or block people who
aren't.

## License

Contributions are dual-licensed MIT OR Apache-2.0, like the project.
