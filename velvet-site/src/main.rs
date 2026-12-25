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
use components::{
    BottomCta, Contact, Download, Features, Footer, Hero, Learn, Nav, Privacy, Showcase,
    PRIVACY_UPDATED,
};

/// Where the site is served. Canonical, Open Graph and sitemap URLs must be absolute.
const SITE_URL: &str = "https://http-velvet.dev";
const TITLE: &str = "Velvet · Fast, native API client for macOS, Windows and Linux";
const DESCRIPTION: &str = "Velvet is a free, open-source API client built in Rust. Collections, environments, GraphQL and WebSockets, with Postman, Insomnia and Bruno import. No Electron.";
const OG_IMAGE_ALT: &str =
    "Velvet, the native API client, next to a screenshot of its request workbench";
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
    fs::create_dir_all(out.join("privacy"))?;
    fs::write(out.join("privacy").join("index.html"), render_privacy())?;
    fs::write(out.join("robots.txt"), robots_txt())?;
    fs::write(out.join("sitemap.xml"), sitemap_xml())?;
    assets::write_used(out)
}

/// The home page.
fn render_page() -> String {
    let body = dioxus::ssr::render_element(rsx! { Page {} });
    let hero = asset("screenshots/workbench.png");
    let json_ld = structured_data(&format!("{SITE_URL}{hero}"));
    let extra_head = format!(
        r#"<link rel="preload" as="image" href="{hero}" fetchpriority="high">
<script type="application/ld+json">{json_ld}</script>"#
    );
    render_document("/", TITLE, DESCRIPTION, &extra_head, &body)
}

/// The privacy policy, which the app stores link to.
fn render_privacy() -> String {
    let body = dioxus::ssr::render_element(rsx! { PrivacyPage {} });
    let description = format!(
        "How Velvet handles your data: no accounts, no telemetry, and requests go only where you send them. Last updated {PRIVACY_UPDATED}."
    );
    render_document(
        "/privacy/",
        "Privacy policy · Velvet",
        &description,
        "",
        &body,
    )
}

/// A whole document: a hand-written `<head>` around a rendered body. `path`
/// is the page's own path, for the canonical and Open Graph URLs.
fn render_document(
    path: &str,
    title: &str,
    description: &str,
    extra_head: &str,
    body: &str,
) -> String {
    let favicon = asset("favicon.png");
    let og_image = format!("{SITE_URL}{}", asset("og-image.png"));
    // Inlined so the first paint needs no second request for styles.
    let css = assets::read("tailwind.css");
    let url = format!("{SITE_URL}{path}");
    format!(
        r##"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title}</title>
<meta name="description" content="{description}">
<meta name="theme-color" content="#101922">
<meta name="robots" content="index, follow, max-image-preview:large">
<link rel="canonical" href="{url}">
<meta property="og:type" content="website">
<meta property="og:site_name" content="Velvet">
<meta property="og:locale" content="en_US">
<meta property="og:url" content="{url}">
<meta property="og:title" content="{title}">
<meta property="og:description" content="{description}">
<meta property="og:image" content="{og_image}">
<meta property="og:image:type" content="image/png">
<meta property="og:image:width" content="1200">
<meta property="og:image:height" content="630">
<meta property="og:image:alt" content="{og_image_alt}">
<meta name="twitter:card" content="summary_large_image">
<meta name="twitter:title" content="{title}">
<meta name="twitter:description" content="{description}">
<meta name="twitter:image" content="{og_image}">
<meta name="twitter:image:alt" content="{og_image_alt}">
<link rel="icon" type="image/png" href="{favicon}">
<link rel="apple-touch-icon" href="{favicon}">
<link rel="preconnect" href="https://fonts.googleapis.com">
<link rel="preconnect" href="https://fonts.gstatic.com" crossorigin>
<link rel="stylesheet" href="{fonts}">
<style>{css}</style>
{extra_head}
</head>
<body>
{body}
</body>
</html>
"##,
        og_image_alt = OG_IMAGE_ALT,
        fonts = FONTS.replace('&', "&amp;"),
    )
}

/// schema.org `SoftwareApplication` data, so search engines can show the app
/// with its price, platforms and version. The only `<script>` on the page,
/// and it is data, not code.
fn structured_data(screenshot: &str) -> String {
    let version = env!("CARGO_PKG_VERSION");
    let downloads = "https://downloads.velvetapp.dev/latest";
    let json = format!(
        r#"{{"@context":"https://schema.org","@type":"SoftwareApplication","name":"Velvet","url":"{SITE_URL}/","description":"{DESCRIPTION}","applicationCategory":"DeveloperApplication","operatingSystem":"macOS, Windows, Linux","softwareVersion":"{version}","isAccessibleForFree":true,"offers":{{"@type":"Offer","price":"0","priceCurrency":"USD"}},"screenshot":"{screenshot}","downloadUrl":["{downloads}/Velvet-macos-arm64.dmg","{downloads}/Velvet-windows-x86_64.exe","{downloads}/Velvet-linux-x86_64.AppImage"],"releaseNotes":"https://github.com/serbanbjd/velvet/blob/main/CHANGELOG.md","codeRepository":"https://github.com/serbanbjd/velvet"}}"#
    );
    // Inside <script>, "</" would end the element early.
    json.replace("</", "<\\/")
}

fn robots_txt() -> String {
    format!("User-agent: *\nAllow: /\n\nSitemap: {SITE_URL}/sitemap.xml\n")
}

fn sitemap_xml() -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
  <url><loc>{SITE_URL}/</loc></url>
  <url><loc>{SITE_URL}/privacy/</loc></url>
</urlset>
"#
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
                Learn {}
                Download {}
                Contact {}
                BottomCta {}
            }
            Footer {}
        }
    }
}

#[component]
fn PrivacyPage() -> Element {
    rsx! {
        div { class: "min-h-screen bg-canvas text-slate-100 font-sans overflow-x-hidden",
            Nav {}
            Privacy {}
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
            "id=\"learn\"",
            "id=\"download\"",
            "id=\"contact\"",
            "Velvet-macos-arm64.dmg",
        ] {
            assert!(html.contains(text), "missing {text}");
        }
        let scripts = html.matches("<script").count();
        let json_ld = html
            .matches("<script type=\"application/ld+json\">")
            .count();
        assert_eq!(
            scripts, json_ld,
            "the site should ship no executable scripts"
        );
        assert!(
            html.contains("/assets/workbench-"),
            "screenshots should be fingerprinted"
        );
    }

    #[test]
    fn head_has_seo_tags() {
        let html = render_page();
        for text in [
            "<link rel=\"canonical\" href=\"https://http-velvet.dev/\">",
            "property=\"og:image\" content=\"https://http-velvet.dev/assets/og-image-",
            "name=\"twitter:card\" content=\"summary_large_image\"",
            "\"@type\":\"SoftwareApplication\"",
        ] {
            assert!(html.contains(text), "missing {text}");
        }
        let description = DESCRIPTION.len();
        assert!(
            (120..=160).contains(&description),
            "description is {description} characters; search results cut it after ~160"
        );
    }

    #[test]
    fn writes_page_and_assets() {
        let out = env::temp_dir().join(format!("velvet-site-test-{}", process::id()));
        build(&out).unwrap();
        let html = fs::read_to_string(out.join("index.html")).unwrap();
        let robots = fs::read_to_string(out.join("robots.txt")).unwrap();
        assert!(robots.contains("Sitemap: https://http-velvet.dev/sitemap.xml"));
        let sitemap = fs::read_to_string(out.join("sitemap.xml")).unwrap();
        assert!(sitemap.contains("<loc>https://http-velvet.dev/</loc>"));
        for entry in fs::read_dir(out.join("assets")).unwrap() {
            let name = entry.unwrap().file_name().into_string().unwrap();
            assert!(
                html.contains(&format!("/assets/{name}")),
                "{name} is not linked"
            );
        }
        let privacy = fs::read_to_string(out.join("privacy/index.html")).unwrap();
        assert!(
            privacy.contains("<link rel=\"canonical\" href=\"https://http-velvet.dev/privacy/\">")
        );
        assert!(privacy.contains("Privacy policy"));
        assert!(sitemap.contains("<loc>https://http-velvet.dev/privacy/</loc>"));
        fs::remove_dir_all(out).ok();
    }
}
