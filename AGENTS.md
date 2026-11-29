# Precommit

We need to make sure the app builds, on all platforms, before we can commit.
please do 
```bash
dx bundle 
```

# The name of the app is "Velvet". Please use this name in all documentation and UI elements.

1. Framework Version & Constraints
   Version: Strictly Dioxus 0.7.

Context: No cx: Scope in component signatures. Use Element as the return type.

Macros: Use the new rsx! syntax (no commas between attributes).

State: Prefer use_signal over any older hooks. Use .read() and .write() for signal access.

2. UI & Design
   Follow the Velvet design system: the color tokens in `velvet/tailwind.css` (both
   themes) and the existing components. New screens should look like they belong next to
   the workbench and the environments page.

Tailwind CSS: Use the built-in Dioxus 0.7 Tailwind support. Avoid external CSS files unless strictly necessary for custom animations.

Reactivity: UI elements must be bound to Signals. If a user types in the URL bar, the underlying Tab signal must update immediately.

3. Networking & Concurrency
   Runtime: Tokio is the backend driver.

Client: Maintain a single reqwest::Client (wrapped in a use_context_provider) to reuse connection pools.

Async Patterns: Use spawn or use_resource for network calls. Never block the UI thread.

Variable Resolver: Before any network call, strings must pass through the Resolver service to interpolate {{env_vars}}.

4. Data Persistence
   `app_data.json` holds app state (window, theme, network settings, the open workspace)
   and lists the workspaces; each workspace's collections, environments, history and tabs
   are in `workspaces/<id>.json` beside it. Older single-file data still loads and is split
   on the next save; in memory it is all one `AppData`. The data folder is one the user can
   choose (default: the platform data directory from the `directories` crate). All file handling lives in
   `velvet-core/src/persistence.rs`: where the folder is, backups on launch, setting an
   unreadable file aside, and atomic writes. velvet-cli uses the same module, and talks to
   a running app through `velvet-core/src/control.rs`.
   A top-level collection with a `path` is kept in that folder as YAML files instead
   (`collection.yaml`, one `<request>.yaml` per request, a subfolder with `folder.yaml` per
   folder) so teams can commit it to git; the workspace file keeps only a stub. See
   `velvet-core/src/collection_files.rs`: a save never overwrites a folder that changed on
   disk since Velvet last read or wrote it, and the app (`velvet/src/collection_sync.rs`)
   reads changed folders again every 2 seconds.

Schema: Use the recursive CollectionItem enum for infinite folder nesting.

Atomic Saves: Use serde_json and ensure file writes are atomic to prevent corruption.

5. Coding Style
   Component Structure: One component per file in src/components/.

Logic Separation: Keep networking, data and file logic in the `velvet-core` crate (imported
as `engine` in the app and the CLI) and UI in `velvet/src/components/`. `velvet-core` must
not depend on Dioxus or rfd, so the CLI and its tests build without the desktop libraries.

Error Handling: Use Result and anyhow. Never unwrap() on network calls; display errors in the UI response pane.

# Code review

Every PR gets an automated two-stage Claude review (a reviewer, then an independent
validator that drops false positives; only confirmed findings are posted). The protocol,
severities and this repo's focus areas are in
[`.github/claude-review/REVIEW.md`](.github/claude-review/REVIEW.md). Follow it for any
manual review too, and update it when a kind of finding keeps getting rejected.

Every PR must also pass the `Rust checks` workflow: `cargo fmt --all --check`,
`cargo clippy --workspace --all-targets --locked -- -D warnings` and
`cargo test --workspace --locked`. It is the only check that compiles `velvet-cli`, which
depends on `velvet-core`, so run all three locally before pushing. Code inside `rsx!`
is not touched by `cargo fmt`; `dx fmt` formats it if you want.

# Stacked pull requests

Ship a feature as a **stack of small PRs** rather than one large PR. GitHub supports
stacks natively ([docs](https://docs.github.com/en/pull-requests/reference/stacked-pull-requests)):
each PR targets the branch of the PR below it, reviewers see only that layer's diff, and
the stack merges bottom-up.

## When to stack

- Stack when a change would go over roughly 400 changed lines, or mixes kinds of work
  that review differently (engine vs UI, refactor vs behaviour change, CLI vs app).
- Do not stack a small fix. One focused PR is still the default for small work.
- Typical layers for a Velvet feature, bottom to top:
  1. refactor or preparation with no behaviour change,
  2. `velvet-core` (models, persistence, networking) with its unit tests,
  3. `velvet-cli` support, if any,
  4. UI in `velvet/src/components`,
  5. docs, skills and website.

## Rules for each layer

- **Each layer must build and pass `cargo test --workspace` on its own.** The `Rust
  checks` workflow and the Claude review run on every PR in the stack, against that
  layer's own diff. Never leave a layer that only compiles once the next one lands.
- One purpose per layer. Its title says what it does; its description starts with a
  `Stack: 2 of 4` line and links the PRs below and above it, then says what this layer
  does and what is deliberately left to a later layer, so a reviewer does not flag it as
  missing.
- Put a fix in the layer it belongs to, then rebase the layers above it. Do not patch a
  lower layer's bug from a higher one.
- Keep a stack short: 2 to 5 PRs. Longer stacks multiply CI and review runs.

## Creating a stack

**With the `gh stack` CLI** (on a machine with `gh` and the extension installed:
`gh extension install github/gh-stack`, and optionally `gh skill install github/gh-stack`
for local agents):

```bash
gh stack init feature-engine      # first layer, on top of main
# ...commit...
gh stack add feature-cli          # next layer
# ...commit...
gh stack submit                   # push, open PRs with chained bases, link the stack
```

**Without the CLI** (cloud agent sessions, which cannot install `gh` extensions), an
agent creates and links the stack itself. Never leave linking to the person.

1. Create one branch per layer, each branched from the one below it. In a Claude session
   with an assigned branch `claude/xyz`, name the layers `claude/xyz-1-engine`,
   `claude/xyz-2-cli`, ... (a ref cannot be both `claude/xyz` and `claude/xyz/...`).
2. Push all of them, then open the PRs bottom-up: the bottom PR's base is `main`, and
   each PR above uses the branch of the PR below as its base.
3. **Link them into a stack right away** with the
   [Stacks REST API](https://docs.github.com/rest/pulls/stacks), PR numbers bottom to top
   (at least two, forming a base-to-head chain):

   ```bash
   curl -sS -X POST https://api.github.com/repos/serbanbjd/velvet/stacks \
     -H "Accept: application/vnd.github+json" -H "Content-Type: application/json" \
     -d '{"pull_requests":[58,59,60]}'
   ```

   In Claude cloud sessions the outbound proxy authenticates `api.github.com` requests
   as the person, so plain `curl` works; do not pass the session's `GH_TOKEN`, which
   `gh` rejects. The GitHub MCP tools have no stack call. The response's `number` is
   the stack number. Check with `curl -s ".../stacks?pull_request=<pr>"`.
4. Put the `Stack: n of m` lines and links in each PR description, then tell the person
   the stack is open and linked. If the call fails, say why and give the fallback: the
   "turn into a stack" banner on github.com, or `gh stack link <pr1> <pr2> ...`.

Until a stack is linked, its PRs are only "hand-stacked": GitHub does not rebase them
after a merge, and merging an upper PR would merge it into the branch below instead of
`main`. That is why linking is part of opening the stack, not a follow-up.

## Changing a stack

- With the CLI: `gh stack down` / `gh stack checkout <branch>`, commit,
  `gh stack rebase --upstack`, `gh stack push`. After a merge, `gh stack sync --prune`.
- To add a layer on top of a linked stack, open its PR with the current top branch as
  base, then `POST /repos/serbanbjd/velvet/stacks/<stack-number>/add` with
  `{"pull_requests":[<new-pr>]}`.
- Without the CLI: commit on the lower branch, then rebase each branch above onto the
  one below it in order and push with `--force-with-lease` (only branches this session
  created). Or click **Rebase stack** in the merge box: GitHub does a server-side
  cascading rebase (those commits are not signed).

## Merging

- Stacks merge **bottom-up**. Merging a PR also merges every unmerged PR below it, as one
  operation; a mid-stack PR cannot merge alone. Squash gives one commit per PR.
- A PR can merge only when it **and every PR below it** pass required checks and reviews,
  and the stack has a linear history (otherwise use **Rebase stack** first).
- After the bottom PR merges, GitHub rebases the next PR onto `main` automatically. That
  push re-runs `Rust checks` and the Claude review on it.
- Merging stays a human decision: agents merge a stack (on the website or with
  `gh stack merge`) only when the person asks.

## Limits

- All branches must be in this repository (no forks). Not supported in GitHub Desktop.
- Bypass rules can only merge the bottom PR, not the whole stack.
- The REST merge endpoints need the asynchronous merge API for stacks; the plain
  "merge a pull request" call does not merge a stack.
- Once every PR in a stack has merged, the stack is closed; new work starts a new stack.
