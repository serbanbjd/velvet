# Contributing to Velvet

Thanks for helping! Bug reports, feature ideas and pull requests are all welcome.

## Reporting bugs and ideas

Use [GitHub Issues](https://github.com/serbanbjd/velvet/issues/new/choose). The
**Report a bug** item in the app's gear menu opens the same page. Include your
Velvet version (gear menu) and OS, and replace real tokens or private URLs with
placeholders.

Security problems go through a [private advisory](https://github.com/serbanbjd/velvet/security/advisories/new)
instead; see [SECURITY.md](SECURITY.md).

## Building

You need stable Rust and the [Dioxus CLI](https://dioxuslabs.com/learn/0.7/getting_started)
(`cargo install dioxus-cli`). On Linux, Dioxus desktop also needs the WebKitGTK
development packages.

```bash
cd velvet && dx serve           # run the desktop app
cargo run -p velvet-cli -- --help
cargo test --workspace
```

## Pull requests

- Keep a PR to one change, and describe what it does and how you tested it.
- CI runs `cargo fmt --all --check`, `cargo test --workspace --locked` and
  `cargo clippy --workspace --all-targets --locked -- -D warnings`; run them
  before pushing.
- The code conventions (Dioxus 0.7, signals, the design tokens in
  `velvet/tailwind.css`, where data is stored) are in [AGENTS.md](AGENTS.md).
- UI changes: a before/after screenshot in both themes helps review a lot.
- Add a line to the `Unreleased` section of [CHANGELOG.md](CHANGELOG.md) for
  anything users will notice.

## License

Velvet is dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE),
at your option. Unless you say otherwise, any contribution you submit is
dual-licensed the same way, without any additional terms or conditions.
