//! Markdown docs for a request, folder or collection: shown rendered, and
//! edited as plain Markdown.

use crate::icons::*;
use crate::links::open_external;
use dioxus::document::eval;
use dioxus::prelude::*;
use pulldown_cmark::{html, CowStr, Event, LinkType, Options, Parser, Tag};

/// Markdown as HTML for the docs view. Raw HTML in the Markdown is shown as
/// text rather than run, and links other than http(s) and mailto are
/// dropped, since the docs come from imported files.
pub fn markdown_html(markdown: &str) -> String {
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_FOOTNOTES;
    let events = Parser::new_ext(markdown, options).map(|event| match event {
        Event::Html(text) | Event::InlineHtml(text) => Event::Text(text),
        Event::Start(Tag::Link {
            link_type,
            dest_url,
            title,
            id,
        }) => Event::Start(Tag::Link {
            link_type,
            // An email autolink (`<a@b.c>`) holds just the address; the
            // writer adds `mailto:`.
            dest_url: if link_type == LinkType::Email || is_openable(&dest_url) {
                dest_url
            } else {
                CowStr::Borrowed("")
            },
            title,
            id,
        }),
        Event::Start(Tag::Image {
            link_type,
            dest_url,
            title,
            id,
        }) => Event::Start(Tag::Image {
            link_type,
            dest_url: if is_web(&dest_url) {
                dest_url
            } else {
                CowStr::Borrowed("")
            },
            title,
            id,
        }),
        other => other,
    });
    let mut out = String::new();
    html::push_html(&mut out, events);
    out
}

fn is_web(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    lower.starts_with("https://") || lower.starts_with("http://")
}

/// Whether a docs link may be opened with the system's default handler.
fn is_openable(url: &str) -> bool {
    is_web(url) || url.trim().to_ascii_lowercase().starts_with("mailto:")
}

/// Clicks on links in rendered docs are handed to the Rust side (the
/// webview mustn't navigate away from the app). One document listener
/// serves every docs view; each view registers its channel by id.
const LINK_LISTENER: &str = r#"
if (!window.__velvetDocs) {
    window.__velvetDocs = {};
    document.addEventListener('click', (e) => {
        const a = e.target.closest && e.target.closest('[data-docs] a');
        if (!a) return;
        // Dioxus would open the link itself too; only Velvet's check does.
        e.preventDefault();
        e.stopPropagation();
        const view = a.closest('[data-docs]').dataset.docs;
        const send = window.__velvetDocs[view];
        if (send) send(a.getAttribute('href') || '');
    }, true);
}
"#;

/// Rendered docs with an Edit button; editing shows a Markdown text area
/// and Done goes back to the rendered view. Empty docs open for editing.
#[component]
pub fn DocsEditor(
    id: String,
    text: String,
    placeholder: String,
    on_change: EventHandler<String>,
) -> Element {
    // Decided once when the view opens, so typing the first character
    // doesn't switch to the rendered view.
    let starts_empty = text.trim().is_empty();
    let mut editing = use_signal(move || starts_empty);
    let is_editing = *editing.read();

    // Each view listens for its own link clicks.
    let view_id = id.clone();
    use_hook(move || {
        let mut channel = eval(&format!(
            "{LINK_LISTENER}\nwindow.__velvetDocs[{view:?}] = (href) => dioxus.send(href);\nawait new Promise(() => {{}});",
            view = view_id
        ));
        spawn(async move {
            while let Ok(href) = channel.recv::<String>().await {
                if is_openable(&href) {
                    open_external(&href);
                }
            }
        });
    });

    let html = if is_editing {
        String::new()
    } else {
        markdown_html(&text)
    };

    rsx! {
        div { class: "flex flex-col gap-3",
            div { class: "flex items-center justify-between",
                span { class: "text-xs text-slate-500",
                    if is_editing { "Markdown" } else { "" }
                }
                button {
                    class: "flex items-center gap-1.5 px-2.5 py-1 rounded-md border border-edge bg-raised text-xs text-slate-300 hover:text-slate-100 hover:bg-hover transition-colors",
                    onclick: move |_| editing.set(!is_editing),
                    if is_editing {
                        Eye { size: 13 }
                        "Preview"
                    } else {
                        Pencil { size: 13 }
                        "Edit"
                    }
                }
            }
            if is_editing {
                textarea {
                    class: "w-full min-h-64 resize-y rounded-lg border border-edge bg-canvas px-4 py-3 font-mono text-sm text-slate-200 placeholder:text-slate-500 outline-none transition-colors focus:border-accent focus:ring-2 focus:ring-accent/20",
                    spellcheck: false,
                    placeholder: "{placeholder}",
                    value: "{text}",
                    oninput: move |evt| on_change.call(evt.value()),
                }
            } else {
                div {
                    class: "velvet-docs",
                    "data-docs": "{id}",
                    dangerous_inner_html: "{html}",
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn email_autolinks_keep_their_address() {
        let html = markdown_html("Contact <support@example.com>");
        assert!(
            html.contains("href=\"mailto:support@example.com\""),
            "{html}"
        );
    }

    #[test]
    fn renders_markdown() {
        let html = markdown_html("# Users\n\nGet **one** user.\n\n| a | b |\n|---|---|\n| 1 | 2 |");
        assert!(html.contains("<h1>Users</h1>"));
        assert!(html.contains("<strong>one</strong>"));
        assert!(html.contains("<table>"));
    }

    #[test]
    fn raw_html_is_shown_as_text() {
        let html = markdown_html("<script>alert(1)</script>\n\nHi <img src=x onerror=alert(1)>");
        assert!(!html.contains("<script"));
        assert!(!html.contains("<img"));
        assert!(html.contains("&lt;script&gt;"));
    }

    #[test]
    fn only_web_and_mail_links_are_kept() {
        let html = markdown_html("[a](https://velvetapp.dev) [b](mailto:x@y.z) [c](javascript:alert(1)) [d](file:///etc/passwd)");
        assert!(html.contains("href=\"https://velvetapp.dev\""));
        assert!(html.contains("href=\"mailto:x@y.z\""));
        assert!(!html.contains("javascript"));
        assert!(!html.contains("file:"));
        let img = markdown_html("![x](file:///etc/passwd)");
        assert!(!img.contains("file:"));
    }
}
