# Review focus for velvet

The shared protocol (what counts as a finding, severity, reviewer and validator rules) is
`lib/PROTOCOL.md` in `serbanbjd/claude-review`. This file adds what is specific to this
project, and wins where the two disagree.

## Not findings (project-specific)

- Formatting, naming, import order, or clippy-style lints: `cargo fmt --check` and `clippy -D warnings` already fail the `Rust checks` workflow.
- In a stack (see `AGENTS.md`), anything this layer says it leaves for a later layer.

## Severity examples

| Severity | Meaning | Examples in this project |
|---|---|---|
| `blocker` | Wrong behaviour for real users on a normal path, security or privacy hole, data loss, or the build breaks. Should not merge as is. | `app_data.json` saved by the last release no longer loads; `velvet-cli` stops compiling; panic on an empty response body; `{{var}}` sent unresolved in a header. |
| `major` | Real bug on a less common path, or a regression of existing behaviour, or a broken project rule that has user-visible effect. | Import panics on a malformed Postman file instead of showing an error; network error swallowed instead of shown in the response pane; blocking I/O on the UI thread. |
| `minor` | Correct today, but a project rule from `AGENTS.md` is broken or a latent bug is likely to bite soon. | `unwrap()` on a value that is currently always `Some`; leftover debug print of a request's headers. |

## What to look hardest at

The workspace has four crates: `velvet-core` (the engine: models, persistence,
networking, importers, live control), `velvet` (the Dioxus desktop app), `velvet-cli` and
`velvet-site` (the website). The app and `velvet-cli` both depend on `velvet-core`; inside
them it is imported as `engine`, so `crate::engine::models` is `velvet_core::models`.
`velvet-core` must not depend on Dioxus, rfd or anything else that needs the desktop
libraries.

- **Shared engine.** A change to a type or function in `velvet-core/src/` must still
  compile and behave correctly in `velvet-cli`. A new field on `CollectionItem`,
  `RequestData`, `AuthConfig` and friends that the CLI constructs (for example in
  `velvet-cli/src/tree.rs`) without setting is a `blocker`, because the CLI stops
  building. The `Rust checks` workflow catches the compile error; you still check that the
  CLI does the right thing with the new field (a folder the CLI creates should get the
  same default as one the app creates).
- **Saved data compatibility.** Users keep their collections, environments and settings
  in JSON files written by older versions. A new field without `#[serde(default)]`, a
  renamed field or enum variant without `#[serde(alias = ...)]`, or a removed variant
  makes existing files fail to load: `blocker`. Writes must stay atomic (temp file, then
  rename) so a crash cannot leave a half-written file (`major`).
- **Variable resolution.** Every string that leaves the app in a request (URL, query,
  headers, body, auth fields, OAuth token URL and credentials) must go through the
  resolver before sending, with collection variables and the active environment in the
  documented precedence. A new field sent as typed, with `{{var}}` unresolved, is
  `blocker` on a normal path.
- **Secrets.** Tokens, passwords and client secrets must not be printed, logged, put in
  error messages, or written to exports and the CLI's `--json` output unless the user
  asked for that value. A new place that leaks one is `blocker` (`privacy`).
- **Errors and panics.** No `unwrap()`/`expect()` on network results, file I/O or
  anything parsed from user input or imported files (Postman, Insomnia, OpenAPI/Swagger,
  cURL): a panic there is `major`, or `blocker` on a normal path. Network and parse
  errors are shown in the response pane or the import dialog, not swallowed.
- **UI thread.** Network calls and slow file I/O run in `spawn`/`use_resource`, never
  blocking a component's render or event handler (`major`). Keep the single shared
  `reqwest::Client` from context; building a new client per request is `minor`.
- **CLI contract.** `velvet-cli` is used by scripts and agents. Changing a flag, exit
  code or the shape of `--json` output without updating `skills/velvet/SKILL.md` is
  `major`, and changing exit codes or JSON shape at all is a breaking change the PR
  description must say.
- **Release wiring.** The app and site versions live in `velvet/Cargo.toml` and
  `velvet-site/Cargo.toml` and must match (see `.claude/skills/release/SKILL.md`). A
  change to the `dioxus-cli` version in `.github/workflows/build.yml` that does not match
  the `dioxus` crate version is `major` (bundles fail to build).
