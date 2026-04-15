# Landing Page & Website — Design Spec

**Date:** 2026-04-15
**Status:** Approved

---

## Overview

Add a marketing landing page for Velvet by introducing a Cargo workspace. The current desktop app becomes one workspace member; a new `velvet-site` crate holds a Dioxus web landing page. The two crates share a repository but are fully independent — no shared code, no cross-contamination of dependencies.

The website's goal is to drive downloads of the desktop app. Target audience: developers and broader technical users (QA, product people, anyone who tests APIs).

---

## Architecture

### Workspace structure

```
velvet/                        ← workspace root
├── Cargo.toml                 ← [workspace] members = ["velvet", "velvet-site"]
├── velvet/                    ← current desktop app (moved into sub-crate)
│   ├── Cargo.toml             ← dioxus desktop + rfd + directories + all current deps
│   ├── Dioxus.toml            ← platform = "desktop"
│   └── src/
│       └── main.rs, components/, engine/, icons.rs, ...
└── velvet-site/               ← new landing page
    ├── Cargo.toml             ← dioxus web only, no heavy deps
    ├── Dioxus.toml            ← platform = "web"
    └── src/
        └── main.rs            ← LandingPage root component + all page components
```

### velvet-site dependencies

- `dioxus = { version = "0.7.4", features = ["web"] }`
- `getrandom = { version = "0.4", features = ["wasm_js"] }` (wasm32 compat)
- Tailwind CSS via `asset!()` macro

No desktop-only crates (rfd, directories, tokio, reqwest) are present in `velvet-site`.

### Root workspace Cargo.toml

```toml
[workspace]
members = ["velvet", "velvet-site"]
resolver = "2"
```

---

## Landing Page

### Visual style

Dark & Minimal — matches the desktop app.
- Background: slate-900 (`#0f172a`)
- Accents: indigo-500 (`#6366f1`)
- Body text: slate-100 / slate-400
- No gradients, no decorative noise

### Sections (top to bottom)

1. **Nav** — logo (VELVET wordmark, indigo) + GitHub link + Download CTA button
2. **Hero** — headline + subheadline with the 200MB stat + dual CTA (Download + GitHub)
3. **Screenshot** — full-width app preview image showing the Velvet UI
4. **Features** — 3-column grid
   - Native performance (Rust + Dioxus, instant startup)
   - 200MB, not 1GB (no Electron tax)
   - No bloat (tabs, environments, collections — nothing extra)
5. **Bottom CTA** — closing download push ("Ready to switch? Free. Open source.")
6. **Footer** — GitHub link, license

### Key messaging

The primary hook is the memory comparison: **200MB vs 1GB**. This is a concrete, verifiable claim that resonates with both developers (who know the Electron tax) and broader technical users (who feel the slowness).

Hero headline direction: *"The HTTP client that doesn't eat your RAM."*

---

## Components

All components live in `velvet-site/src/main.rs` (or split into `components/` if the file grows):

| Component     | Responsibility                                      |
|---------------|-----------------------------------------------------|
| `App`         | Root, wraps stylesheet                              |
| `Nav`         | Top bar with logo and download button               |
| `Hero`        | Headline, subhead, dual CTA buttons                 |
| `Screenshot`  | App preview image (asset)                           |
| `Features`    | 3-column feature grid                               |
| `BottomCta`   | Closing download section                            |
| `Footer`      | GitHub / license links                              |

---

## Build & Deploy

| Target  | Command                                              | Output         |
|---------|------------------------------------------------------|----------------|
| Desktop | `cd velvet && dx bundle --release`                   | macOS app bundle |
| Website | `cd velvet-site && dx build --platform web --release` | `dist/` → static host |

The website `dist/` folder deploys to any static host (GitHub Pages, Netlify, Vercel). No server required.

---

## Out of scope

- Shared component library between `velvet` and `velvet-site`
- Blog, docs, or changelog section
- Analytics or contact form
- Windows / Linux download variants (can be added later)
