# Code review protocol

Every pull request gets an automated review in two stages, run by
`.github/workflows/claude-review.yml`:

1. **Reviewer.** A Claude session reads the PR diff and the code around it and proposes
   *candidate findings*.
2. **Validator.** A second, separate Claude session gets only the candidate findings (not
   the reviewer's reasoning), re-reads the code itself, and gives each one a verdict:
   `confirmed`, `rejected` or `uncertain`.
3. **Post.** A script (not Claude) posts only the `confirmed` findings to the PR, as one
   review with inline comments. Rejected and uncertain findings are listed, collapsed, in
   the review summary so false positives stay visible and the protocol can be tuned.
   Every run posts: a re-run after new commits with nothing new to report posts a short
   "No new findings" review, so the PR shows its latest commit was reviewed.

Neither Claude session can push, approve, request changes or comment. They read code and
return JSON; the posting script is the only thing that writes to the PR, and it only ever
submits a `COMMENT` review. A human still decides whether to merge.

Humans reviewing by hand, or a local Claude asked to "review this PR", follow the same
rules below.

## What counts as a finding

A finding is a **defect the PR introduces or makes worse**, that a reader can check
against the code. Each one needs:

- the file and line in the PR's new code,
- what is wrong, in one sentence,
- a **concrete failure scenario**: the input, user, or state, and the wrong outcome
  (panic, wrong request sent, saved collection lost or unreadable, secret leaked, UI
  frozen, build broken, ...),
- the code that shows it (a short quote).

If you cannot write a concrete failure scenario, it is not a finding.

### Not findings

- Formatting, naming, import order, or clippy-style lints. (`cargo fmt --check` and
  `clippy -D warnings` already fail the `Rust checks` workflow.)
- Taste: "consider extracting", "could be simpler", alternative designs.
- Speculation: "might be a problem if...", without showing the code path that gets there.
- Problems in code the PR does not touch and does not newly depend on. (A changed caller
  that now reaches an old bug *is* in scope.)
- Missing tests on their own. Report the bug the test would have caught, if there is one.
- Praise or summaries of what the PR does.
- Something a stacked PR leaves for a later layer, when its description says so
  (the review workflow puts the title and description in `.claude-review-tmp/pr.md`). In a
  stack (see `AGENTS.md`), review only this layer's diff against its own base.

## Severity

| Severity | Meaning | Examples |
|---|---|---|
| `blocker` | Wrong behaviour for real users on a normal path, security or privacy hole, data loss, or the build breaks. Should not merge as is. | `app_data.json` saved by the last release no longer loads; `velvet-cli` stops compiling; panic on an empty response body; `{{var}}` sent unresolved in a header. |
| `major` | Real bug on a less common path, or a regression of existing behaviour, or a broken project rule that has user-visible effect. | Import panics on a malformed Postman file instead of showing an error; network error swallowed instead of shown in the response pane; blocking I/O on the UI thread. |
| `minor` | Correct today, but a project rule from `AGENTS.md` is broken or a latent bug is likely to bite soon. | `unwrap()` on a value that is currently always `Some`; leftover debug print of a request's headers. |

At most 10 findings per review, most severe first. Prefer 3 real findings over 10 weak
ones.

## Reviewer rules

1. Read `AGENTS.md` (and any nested `AGENTS.md` or `CLAUDE.md` under changed directories)
   first. Project rules there count as review criteria.
2. Look at the whole diff (`git diff BASE...HEAD`), then open the changed files and their
   callers. Do not judge a hunk without reading the code around it.
3. For every candidate, trace the failure scenario through the actual code before
   writing it down. If a guard elsewhere prevents it, drop it.
4. Skip anything already raised in an earlier review on this PR (given to you as
   `previous findings`), unless the code changed and the issue is still there.
5. Return JSON matching the schema. `line` is a line number in the **new** version of
   the file.

## Validator rules

The validator assumes each finding is wrong until the code proves it right.

1. Treat each finding independently. Do not take the reviewer's explanation as evidence.
2. Open the file at the given line in the PR head and read enough context: the function,
   its callers, and any guard, type, middleware or constraint that could prevent the
   failure.
3. `confirmed` only if you can follow the failure scenario step by step through the
   code and it really produces the stated wrong outcome. Quote the lines that prove it.
4. `rejected` if any of these hold: the code does not do what the finding says; the
   scenario is prevented elsewhere (name where); the line is not changed by the PR and
   the PR does not newly reach it; it is style, taste or speculation; it duplicates
   another finding (keep the better one).
5. `uncertain` if confirming needs information outside the repo (production data, a
   third-party API's behaviour) or you could not trace it fully. Uncertain findings are
   not posted inline.
6. You may correct `line` (if it points at the wrong line) and `severity` (up or down)
   on a confirmed finding. Say why in `reason`.
7. Return JSON matching the schema, one verdict per finding id.

## What to look hardest at in this repo (velvet)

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

## Changing this protocol

Edit this file. Both stages read it on every run, so a change takes effect on the next
PR push. If the validator keeps rejecting a kind of finding, add it to "Not findings"
above rather than relying on the validator to catch it every time.
