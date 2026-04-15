# Landing Page — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Restructure the project as a Cargo workspace and add a `velvet-site` Dioxus web crate containing a dark, minimal marketing landing page for the Velvet desktop app.

**Architecture:** The root `Cargo.toml` becomes a workspace manifest with two members: `velvet` (the existing desktop app, files moved into a sub-directory) and `velvet-site` (a new Dioxus web crate with the landing page). The two crates share no code or dependencies.

**Tech Stack:** Rust, Dioxus 0.7.4, Tailwind CSS v4, `dx` CLI

---

## File Map

| Action | Path | Purpose |
|--------|------|---------|
| Replace | `Cargo.toml` | Workspace manifest (`[workspace]` only) |
| Create | `velvet/Cargo.toml` | Desktop app sub-crate manifest (current root content) |
| Create | `velvet/Dioxus.toml` | Desktop Dioxus config (moved from root) |
| Move | `src/` → `velvet/src/` | All existing app source |
| Move | `assets/` → `velvet/assets/` | Icons + built tailwind CSS |
| Move | `tailwind.css` → `velvet/tailwind.css` | Tailwind source for the app |
| Move | `package.json` → `velvet/package.json` | Tailwind npm dep for the app |
| Move | `package-lock.json` → `velvet/package-lock.json` | npm lockfile |
| Create | `velvet-site/Cargo.toml` | Web site crate manifest |
| Create | `velvet-site/Dioxus.toml` | Web Dioxus config |
| Create | `velvet-site/src/main.rs` | Full landing page (all components) |
| Create | `velvet-site/tailwind.css` | Tailwind source for the site |
| Create | `velvet-site/assets/tailwind.css` | Built Tailwind output (committed as initial empty, rebuilt by dev) |
| Create | `velvet-site/package.json` | Tailwind npm dep for the site |

`Cargo.lock` stays at the workspace root (shared lock file — do not move it).
`target/` stays at the workspace root (shared build cache — do not move it).

---

## Task 1: Create workspace root Cargo.toml

**Files:**
- Replace: `Cargo.toml`

- [ ] **Step 1: Replace root Cargo.toml with workspace manifest**

Overwrite `Cargo.toml` with:

```toml
[workspace]
members = ["velvet", "velvet-site"]
resolver = "2"
```

---

## Task 2: Move existing desktop app into velvet/ sub-crate

**Files:**
- Create: `velvet/Cargo.toml`
- Create: `velvet/Dioxus.toml`
- Move: `src/` → `velvet/src/`
- Move: `assets/` → `velvet/assets/`
- Move: `tailwind.css` → `velvet/tailwind.css`
- Move: `package.json` → `velvet/package.json`
- Move: `package-lock.json` → `velvet/package-lock.json`

- [ ] **Step 1: Create the velvet/ sub-directory**

```bash
mkdir velvet
```

- [ ] **Step 2: Create velvet/Cargo.toml**

```toml
[package]
name = "velvet"
version = "0.3.0"
edition = "2021"

[dependencies]
dioxus = { version = "0.7.4", features = ["desktop"] }
tokio = { version = "1", features = ["sync", "time"] }
reqwest = { version = "0.13.2", default-features = false, features = ["json", "rustls", "query", "multipart", "form"] }
rfd = "0.15"
serde = { version = "1.0", features = ["derive"] }
serde_json = "1.0"
regex = "1.10"
once_cell = "1.21.3"
html-escape = "0.2.13"
web-time = "1.1"
directories = "6.0.0"

[target.'cfg(target_arch = "wasm32")'.dependencies]
getrandom = { version = "0.4.2", features = ["wasm_js"] }

[profile.release]
opt-level = 3
lto = true
```

- [ ] **Step 3: Move source files into velvet/**

```bash
mv src velvet/src
mv assets velvet/assets
mv tailwind.css velvet/tailwind.css
mv package.json velvet/package.json
mv package-lock.json velvet/package-lock.json
```

- [ ] **Step 4: Move Dioxus.toml into velvet/**

```bash
mv Dioxus.toml velvet/Dioxus.toml
```

---

## Task 3: Verify desktop app still builds

- [ ] **Step 1: Install npm deps for the app**

```bash
cd velvet && npm install
```

- [ ] **Step 2: Rebuild Tailwind CSS for the app**

```bash
cd velvet && npx tailwindcss -i tailwind.css -o assets/tailwind.css
```

Expected: `assets/tailwind.css` is written (non-zero size).

- [ ] **Step 3: Check the desktop app compiles**

```bash
cd velvet && dx build
```

Expected: build succeeds, no errors. The `dx` CLI reads `velvet/Dioxus.toml` and builds the desktop target.

- [ ] **Step 4: Commit workspace restructure**

```bash
cd ..
git add Cargo.toml velvet/
git commit -m "chore: restructure as Cargo workspace, move app into velvet/ sub-crate"
```

---

## Task 4: Create velvet-site crate scaffold

**Files:**
- Create: `velvet-site/Cargo.toml`
- Create: `velvet-site/Dioxus.toml`
- Create: `velvet-site/package.json`
- Create: `velvet-site/tailwind.css`
- Create: `velvet-site/assets/tailwind.css` (empty placeholder)
- Create: `velvet-site/src/main.rs` (minimal hello world)

- [ ] **Step 1: Create velvet-site/Cargo.toml**

```toml
[package]
name = "velvet-site"
version = "0.1.0"
edition = "2021"

[dependencies]
dioxus = { version = "0.7.4", features = ["web"] }

[target.'cfg(target_arch = "wasm32")'.dependencies]
getrandom = { version = "0.4.2", features = ["wasm_js"] }
```

- [ ] **Step 2: Create velvet-site/Dioxus.toml**

```toml
[application]
name = "velvet-site"
default_platform = "web"
out_dir = "dist"

[web.app]
title = "Velvet — Native HTTP Client for macOS"

[web.watcher]
reload_html = true
watch_path = ["src", "assets"]
```

- [ ] **Step 3: Create velvet-site/package.json**

```json
{
  "devDependencies": {
    "tailwindcss": "^3.4.19"
  }
}
```

- [ ] **Step 4: Create velvet-site/tailwind.css**

```css
@import "tailwindcss";
@source "./src/**/*.{rs,html,css}";
```

- [ ] **Step 5: Create velvet-site/assets/ and empty tailwind.css placeholder**

```bash
mkdir -p velvet-site/assets
touch velvet-site/assets/tailwind.css
mkdir -p velvet-site/src
```

- [ ] **Step 6: Create velvet-site/src/main.rs (minimal, compiles cleanly)**

```rust
use dioxus::prelude::*;

fn main() {
    dioxus::launch(App);
}

#[component]
fn App() -> Element {
    rsx! {
        Stylesheet { href: asset!("/assets/tailwind.css") }
        div { class: "min-h-screen bg-slate-900 text-slate-100 flex items-center justify-center",
            h1 { class: "text-4xl font-bold", "Velvet" }
        }
    }
}
```

---

## Task 5: Verify velvet-site builds (hello world)

- [ ] **Step 1: Install npm deps for the site**

```bash
cd velvet-site && npm install
```

- [ ] **Step 2: Build Tailwind CSS for the site**

```bash
cd velvet-site && npx tailwindcss -i tailwind.css -o assets/tailwind.css
```

Expected: `velvet-site/assets/tailwind.css` written with CSS content.

- [ ] **Step 3: Build the web target**

```bash
cd velvet-site && dx build --platform web
```

Expected: build succeeds. A `dist/` directory is created with `index.html` and the WASM bundle.

- [ ] **Step 4: Commit scaffold**

```bash
cd ..
git add velvet-site/
git commit -m "feat: add velvet-site Dioxus web crate scaffold"
```

---

## Task 6: Implement landing page components

**Files:**
- Replace: `velvet-site/src/main.rs`

All components live in `main.rs`. Replace its entire contents with the following:

- [ ] **Step 1: Write the full landing page**

```rust
use dioxus::prelude::*;

fn main() {
    dioxus::launch(App);
}

#[component]
fn App() -> Element {
    rsx! {
        Stylesheet { href: asset!("/assets/tailwind.css") }
        div { class: "min-h-screen bg-slate-900 text-slate-100 font-sans",
            Nav {}
            Hero {}
            Screenshot {}
            Features {}
            BottomCta {}
            Footer {}
        }
    }
}

#[component]
fn Nav() -> Element {
    rsx! {
        nav { class: "flex items-center justify-between px-8 py-4 border-b border-slate-800",
            span { class: "text-indigo-500 font-bold text-sm tracking-widest uppercase", "Velvet" }
            div { class: "flex items-center gap-5",
                a {
                    href: "https://github.com/serban/velvet",
                    class: "text-slate-400 text-sm hover:text-slate-200 transition-colors",
                    "GitHub"
                }
                a {
                    href: "#download",
                    class: "bg-indigo-500 hover:bg-indigo-400 text-white text-sm font-semibold px-4 py-2 rounded-md transition-colors",
                    "Download"
                }
            }
        }
    }
}

#[component]
fn Hero() -> Element {
    rsx! {
        section { class: "text-center px-8 py-20",
            div { class: "inline-block bg-slate-800 border border-slate-700 text-slate-400 text-xs px-3 py-1 rounded-full mb-6 tracking-widest uppercase",
                "Native · Fast · Minimal"
            }
            h1 { class: "text-5xl font-extrabold leading-tight mb-5 max-w-2xl mx-auto",
                "The HTTP client that doesn't eat your RAM."
            }
            p { class: "text-slate-400 text-lg max-w-xl mx-auto mb-8",
                "200MB. Not 1GB. Velvet is a native macOS app — no Electron, no browser overhead. Just fast."
            }
            div { class: "flex gap-3 justify-center",
                a {
                    id: "download",
                    href: "#download",
                    class: "bg-indigo-500 hover:bg-indigo-400 text-white font-semibold px-6 py-3 rounded-md text-sm transition-colors",
                    "Download for macOS — Free"
                }
                a {
                    href: "https://github.com/serban/velvet",
                    class: "border border-slate-700 text-slate-400 hover:text-slate-200 hover:border-slate-500 font-semibold px-6 py-3 rounded-md text-sm transition-colors",
                    "View on GitHub"
                }
            }
        }
    }
}

#[component]
fn Screenshot() -> Element {
    rsx! {
        section { class: "px-8 pb-16",
            div { class: "max-w-4xl mx-auto bg-slate-800 border border-slate-700 rounded-xl overflow-hidden",
                img {
                    src: asset!("/assets/screenshot.png"),
                    alt: "Velvet app screenshot",
                    class: "w-full block"
                }
            }
        }
    }
}

#[component]
fn Features() -> Element {
    rsx! {
        section { class: "px-8 pb-20",
            p { class: "text-center text-slate-500 text-xs uppercase tracking-widest mb-10", "Why Velvet" }
            div { class: "grid grid-cols-1 md:grid-cols-3 gap-5 max-w-4xl mx-auto",
                FeatureCard {
                    emoji: "⚡",
                    title: "Native performance",
                    body: "Built with Rust and Dioxus. Starts instantly. No JVM, no V8, no browser engine."
                }
                FeatureCard {
                    emoji: "🧠",
                    title: "200MB, not 1GB",
                    body: "No Electron tax. Free up memory for the work that actually matters."
                }
                FeatureCard {
                    emoji: "🎯",
                    title: "No bloat",
                    body: "Tabs, environments, collections. Everything you need. Nothing you don't."
                }
            }
        }
    }
}

#[component]
fn FeatureCard(emoji: &'static str, title: &'static str, body: &'static str) -> Element {
    rsx! {
        div { class: "bg-slate-800 rounded-lg p-6",
            div { class: "text-2xl mb-3", "{emoji}" }
            h3 { class: "text-sm font-semibold mb-2", "{title}" }
            p { class: "text-slate-400 text-sm leading-relaxed", "{body}" }
        }
    }
}

#[component]
fn BottomCta() -> Element {
    rsx! {
        section { class: "text-center px-8 py-16 border-t border-slate-800",
            h2 { class: "text-3xl font-bold mb-3", "Ready to switch?" }
            p { class: "text-slate-400 mb-8", "Free. Open source. Just works." }
            a {
                href: "#download",
                class: "bg-indigo-500 hover:bg-indigo-400 text-white font-semibold px-8 py-3 rounded-md text-sm transition-colors",
                "Download for macOS — Free"
            }
        }
    }
}

#[component]
fn Footer() -> Element {
    rsx! {
        footer { class: "text-center px-8 py-8 border-t border-slate-800 text-slate-600 text-xs",
            div { class: "flex items-center justify-center gap-6",
                a {
                    href: "https://github.com/serban/velvet",
                    class: "hover:text-slate-400 transition-colors",
                    "GitHub"
                }
                span { "MIT License" }
            }
        }
    }
}
```

- [ ] **Step 2: Add a placeholder screenshot asset**

The `Screenshot` component references `assets/screenshot.png`. Add a placeholder so the build doesn't fail — replace it with a real screenshot later.

```bash
# Copy the app icon as a stand-in (replace with a real screenshot when available)
cp velvet/assets/icon.png velvet-site/assets/screenshot.png
```

---

## Task 7: Build Tailwind and verify landing page

- [ ] **Step 1: Rebuild Tailwind CSS to pick up new class names from the components**

```bash
cd velvet-site && npx tailwindcss -i tailwind.css -o assets/tailwind.css
```

Expected: output file grows significantly — all the `slate-*`, `indigo-*`, grid, flex classes are now included.

- [ ] **Step 2: Build the web target**

```bash
cd velvet-site && dx build --platform web
```

Expected: build succeeds with no errors. Check `dist/index.html` exists.

- [ ] **Step 3: Serve locally and visually verify**

```bash
cd velvet-site && dx serve --platform web
```

Open the URL printed by `dx serve` (typically `http://localhost:8080`). Verify:
- Dark background loads (slate-900)
- Nav bar with VELVET logo and Download button visible
- Hero headline renders
- 3 feature cards in a grid
- Bottom CTA section and footer visible

- [ ] **Step 4: Commit landing page**

```bash
cd ..
git add velvet-site/src/main.rs velvet-site/assets/
git commit -m "feat: implement Velvet landing page in velvet-site"
```

---

## Task 8: Final build verification (both crates)

- [ ] **Step 1: Verify desktop app release build**

```bash
cd velvet && dx bundle --release
```

Expected: exits 0. A macOS `.app` bundle is produced in `velvet/dist/`.

- [ ] **Step 2: Verify web release build**

```bash
cd velvet-site && dx build --platform web --release
```

Expected: exits 0. A `velvet-site/dist/` folder with `index.html` and the WASM bundle is produced.

- [ ] **Step 3: Commit final state**

```bash
cd ..
git add .
git commit -m "chore: verify both velvet desktop and velvet-site web builds pass"
```

---

## Notes

- `Cargo.lock` lives at the workspace root and covers both crates — do not move it.
- `target/` at the workspace root is shared between both crates.
- `node_modules/` is per-crate. Each crate has its own `npm install` step.
- The `Screenshot` component uses `assets/screenshot.png` — replace the placeholder icon with a real screenshot of the Velvet UI before deploying.
- GitHub Pages / Netlify / Vercel can deploy `velvet-site/dist/` directly. Point your CI at `cd velvet-site && dx build --platform web --release`.
