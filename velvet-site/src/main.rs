//! Builds the Velvet website as static HTML.
//!
//! `cargo run -p velvet-site --release -- <out dir>` writes `<out>/index.html`
//! and the files it links to under `<out>/assets/`. The page is rendered here
//! at build time with Dioxus SSR, so visitors and crawlers get the full
//! content in the HTML and no WASM or JavaScript is shipped.

use std::path::PathBuf;
use std::{env, fs, process};

use dioxus::prelude::*;

mod assets;
mod components;
mod icons;

use assets::asset;
use components::{BottomCta, Contact, Download, Features, Footer, Hero, Nav, Showcase};

const TITLE: &str = "Velvet · A fast, native API client";
const DESCRIPTION: &str = "Velvet is a native API client for macOS, Windows and Linux. Collections, environments and variables, with no Electron underneath.";
const FONTS: &str = "https://fonts.googleapis.com/css2?family=Inter:wght@400;500;600;700;800&family=JetBrains+Mono:wght@400;500&display=swap";

fn main() {
    let out = PathBuf::from(env::args().nth(1).unwrap_or_else(|| "dist".into()));
    if let Err(err) = build(&out) {
        eprintln!("velvet-site: could not write {}: {err}", out.display());
        process::exit(1);
    }
    println!("velvet-site: wrote {}", out.join("index.html").display());
}

fn build(out: &std::path::Path) -> std::io::Result<()> {
    fs::create_dir_all(out)?;
    fs::write(out.join("index.html"), render_page())?;
    assets::write_used(out)
}

/// The whole document: a hand-written `<head>` around the rendered body.
fn render_page() -> String {
    let body = dioxus::ssr::render_element(rsx! { Page {} });
    let favicon = asset("favicon.png");
    // Inlined so the first paint needs no second request for styles.
    let css = assets::read("tailwind.css");
    format!(
        r##"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title}</title>
<meta name="description" content="{description}">
<meta name="theme-color" content="#101922">
<meta property="og:type" content="website">
<meta property="og:title" content="{title}">
<meta property="og:description" content="{description}">
<link rel="icon" type="image/png" href="{favicon}">
<link rel="preconnect" href="https://fonts.googleapis.com">
<link rel="preconnect" href="https://fonts.gstatic.com" crossorigin>
<link rel="stylesheet" href="{fonts}">
<style>{css}</style>
</head>
<body>
{body}
</body>
</html>
"##,
        title = TITLE,
        description = DESCRIPTION,
        fonts = FONTS.replace('&', "&amp;"),
    )
}

#[component]
fn Page() -> Element {
    rsx! {
        div { class: "min-h-screen bg-canvas text-slate-100 font-sans overflow-x-hidden",
            Nav {}
            main {
                Hero {}
                Features {}
                Showcase {}
                Download {}
                Contact {}
                BottomCta {}
            }
            Footer {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_has_content_without_scripts() {
        let html = render_page();
        for text in [
            "<h1",
            "id=\"features\"",
            "id=\"download\"",
            "id=\"contact\"",
            "Velvet-macos-arm64.dmg",
        ] {
            assert!(html.contains(text), "missing {text}");
        }
        assert!(!html.contains("<script"), "the site should ship no scripts");
        assert!(
            html.contains("/assets/workbench-"),
            "screenshots should be fingerprinted"
        );
    }

    #[test]
    fn writes_page_and_assets() {
        let out = env::temp_dir().join(format!("velvet-site-test-{}", process::id()));
        build(&out).unwrap();
        let html = fs::read_to_string(out.join("index.html")).unwrap();
        for entry in fs::read_dir(out.join("assets")).unwrap() {
            let name = entry.unwrap().file_name().into_string().unwrap();
            assert!(
                html.contains(&format!("/assets/{name}")),
                "{name} is not linked"
            );
        }
        fs::remove_dir_all(out).ok();
    }
}
