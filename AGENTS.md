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

2. UI & Design (Stitch Integration)
   All UI components must be derived from the Stitch MCP layout.

Tailwind CSS: Use the built-in Dioxus 0.7 Tailwind support. Avoid external CSS files unless strictly necessary for custom animations.

Reactivity: UI elements must be bound to Signals. If a user types in the URL bar, the underlying Tab signal must update immediately.

3. Networking & Concurrency
   Runtime: Tokio is the backend driver.

Client: Maintain a single reqwest::Client (wrapped in a use_context_provider) to reuse connection pools.

Async Patterns: Use spawn or use_resource for network calls. Never block the UI thread.

Variable Resolver: Before any network call, strings must pass through the Resolver service to interpolate {{env_vars}}.

4. Data Persistence
   Collections: Save as collections.json in the user's local data directory (use directories crate).

Schema: Use the recursive CollectionItem enum for infinite folder nesting.

Atomic Saves: Use serde_json and ensure file writes are atomic to prevent corruption.

5. Coding Style
   Component Structure: One component per file in src/components/.

Logic Separation: Keep networking logic in src/engine/ and UI in src/components/.

Error Handling: Use Result and anyhow. Never unwrap() on network calls; display errors in the UI response pane.

# Code review

Every PR gets an automated two-stage Claude review (a reviewer, then an independent
validator that drops false positives; only confirmed findings are posted). The protocol,
severities and this repo's focus areas are in
[`.github/claude-review/REVIEW.md`](.github/claude-review/REVIEW.md). Follow it for any
manual review too, and update it when a kind of finding keeps getting rejected.

Every PR must also pass the `Rust checks` workflow (`cargo test --workspace --locked`).
It is the only check that compiles `velvet-cli`, which shares `velvet/src/engine`, so run
`cargo test --workspace` locally after changing the engine.
