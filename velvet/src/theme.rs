//! Shared styling helpers: class strings and small formatters used by several
//! components, so the look stays consistent across the app.

use crate::engine::models::{HttpMethod, RequestState};

/// Standard text input on a dark surface.
pub const INPUT: &str = "bg-canvas border border-edge text-slate-200 placeholder:text-slate-500 rounded-md px-3 py-2 text-sm outline-none transition-colors focus:border-accent focus:ring-2 focus:ring-accent/20";

/// Monospace variant of [`INPUT`] for keys, values and URLs.
pub const INPUT_MONO: &str = "bg-canvas border border-edge text-slate-200 placeholder:text-slate-500 rounded-md px-3 py-2 text-sm font-mono outline-none transition-colors focus:border-accent focus:ring-2 focus:ring-accent/20";

/// Native `<select>`; pair with a `ChevronDown` positioned over its right edge.
pub const SELECT: &str = "w-full appearance-none bg-canvas border border-edge text-slate-200 rounded-md pl-3 pr-9 py-2 text-sm outline-none transition-colors focus:border-accent focus:ring-2 focus:ring-accent/20 cursor-pointer";

/// Borderless cell input used inside key/value tables.
pub const CELL_INPUT: &str = "w-full bg-transparent text-slate-200 placeholder:text-slate-600 px-3 py-2.5 text-sm font-mono outline-none rounded focus:bg-canvas focus:ring-1 focus:ring-accent/40";

pub const BUTTON_PRIMARY: &str = "inline-flex items-center justify-center gap-2 bg-accent hover:bg-accent-hover text-white px-4 py-2 rounded-md text-sm font-semibold shadow-sm shadow-black/20 transition-colors disabled:opacity-60";

pub const BUTTON_SECONDARY: &str = "inline-flex items-center justify-center gap-2 bg-raised hover:bg-hover border border-edge text-slate-200 px-4 py-2 rounded-md text-sm font-semibold transition-colors";

pub const BUTTON_GHOST: &str = "inline-flex items-center justify-center gap-2 text-slate-400 hover:text-slate-100 px-3 py-2 rounded-md text-sm font-medium transition-colors";

pub const ICON_BUTTON: &str = "inline-flex items-center justify-center size-8 rounded-md text-slate-400 hover:text-slate-100 hover:bg-hover transition-colors";

/// Track of a segmented control (Pretty/Raw/Preview, body types): pair
/// with [`segment`] for each option.
pub const SEGMENTED: &str =
    "inline-flex items-center gap-0.5 p-0.5 rounded-lg bg-canvas border border-edge";

/// One option of a [`SEGMENTED`] control. The selected one is raised rather
/// than filled with the accent, so the accent stays for primary actions.
pub fn segment(active: bool) -> &'static str {
    if active {
        "px-3 py-1 rounded-md text-xs font-semibold bg-hover text-slate-100 shadow-sm shadow-black/30 ring-1 ring-inset ring-white/5"
    } else {
        "px-3 py-1 rounded-md text-xs font-medium text-slate-400 hover:text-slate-100 transition-colors"
    }
}

/// Small uppercase section label ("QUERY PARAMETERS").
pub const SECTION_LABEL: &str = "text-[11px] font-semibold uppercase tracking-wider text-slate-500";

/// Dropdown / popover surface.
pub const MENU: &str = "bg-raised border border-edge rounded-lg shadow-2xl shadow-black/40 py-1";

pub const MENU_ITEM: &str = "w-full text-left px-3 py-2 text-sm text-slate-300 hover:bg-hover hover:text-slate-100 flex items-center gap-2.5 transition-colors";

/// Full-screen dimmed backdrop behind a modal.
pub const MODAL_BACKDROP: &str =
    "fixed inset-0 bg-black/60 backdrop-blur-sm z-[60] flex items-center justify-center p-4";

pub const MODAL_PANEL: &str = "bg-raised border border-edge w-full rounded-xl shadow-2xl shadow-black/50 overflow-hidden flex flex-col";

pub fn method_label(method: &HttpMethod) -> &'static str {
    match method {
        HttpMethod::GET => "GET",
        HttpMethod::POST => "POST",
        HttpMethod::PUT => "PUT",
        HttpMethod::DELETE => "DELETE",
        HttpMethod::PATCH => "PATCH",
        HttpMethod::HEAD => "HEAD",
        HttpMethod::OPTIONS => "OPTIONS",
    }
}

/// Compact label for narrow places such as tabs and the sidebar tree.
pub fn method_short(method: &HttpMethod) -> &'static str {
    match method {
        HttpMethod::GET => "GET",
        HttpMethod::POST => "POST",
        HttpMethod::PUT => "PUT",
        HttpMethod::DELETE => "DEL",
        HttpMethod::PATCH => "PATCH",
        HttpMethod::HEAD => "HEAD",
        HttpMethod::OPTIONS => "OPT",
    }
}

/// The usual API-client colors (GET green, POST amber, PUT blue, PATCH
/// purple, DELETE red, HEAD teal, OPTIONS grey). They don't follow the accent, so methods stay
/// distinct in every color scheme.
pub fn method_text_class(method: &HttpMethod) -> &'static str {
    match method {
        HttpMethod::GET => "text-emerald-400",
        HttpMethod::POST => "text-amber-400",
        HttpMethod::PUT => "text-sky-400",
        HttpMethod::DELETE => "text-rose-400",
        HttpMethod::PATCH => "text-violet-400",
        HttpMethod::HEAD => "text-teal-400",
        HttpMethod::OPTIONS => "text-slate-300",
    }
}

/// Background tint matching [`method_text_class`], for the method selector.
pub fn method_bg_class(method: &HttpMethod) -> &'static str {
    match method {
        HttpMethod::GET => "bg-emerald-500/10",
        HttpMethod::POST => "bg-amber-500/10",
        HttpMethod::PUT => "bg-sky-500/10",
        HttpMethod::DELETE => "bg-rose-500/10",
        HttpMethod::PATCH => "bg-violet-500/10",
        HttpMethod::HEAD => "bg-teal-500/10",
        HttpMethod::OPTIONS => "bg-slate-500/10",
    }
}

/// The short label and text color of a request's badge in tabs, the tree
/// and the history: its method, or `WS` for a WebSocket request.
pub fn request_badge(request: &RequestState) -> (&'static str, &'static str) {
    if request.is_websocket() {
        ("WS", WEBSOCKET_TEXT)
    } else {
        (
            method_short(&request.method),
            method_text_class(&request.method),
        )
    }
}

/// The WebSocket badge color, apart from every method's.
pub const WEBSOCKET_TEXT: &str = "text-pink-400";
/// Background tint matching [`WEBSOCKET_TEXT`].
pub const WEBSOCKET_BG: &str = "bg-pink-500/10";

/// Stable color dot for an environment, derived from its name.
pub fn env_dot_class(name: &str) -> &'static str {
    const COLORS: [&str; 6] = [
        "bg-emerald-400",
        "bg-amber-400",
        "bg-sky-400",
        "bg-slate-400",
        "bg-violet-400",
        "bg-pink-400",
    ];
    let hash = name.chars().fold(0usize, |acc, c| acc + c as usize);
    COLORS[hash % COLORS.len()]
}

/// Pill classes for an HTTP status code.
pub fn status_pill_class(status: u16) -> &'static str {
    match status {
        200..=299 => "bg-emerald-500/15 text-emerald-400 border-emerald-500/30",
        300..=399 => "bg-sky-500/15 text-sky-400 border-sky-500/30",
        400..=499 => "bg-amber-500/15 text-amber-400 border-amber-500/30",
        _ => "bg-rose-500/15 text-rose-400 border-rose-500/30",
    }
}

/// Human readable byte size ("512 B", "1.2 KB", "3.4 MB").
pub fn format_size(bytes: usize) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    let b = bytes as f64;
    if b < KB {
        format!("{} B", bytes)
    } else if b < MB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{:.1} MB", b / MB)
    }
}

/// Human readable duration ("124 ms", "1.32 s").
pub fn format_duration(ms: u64) -> String {
    if ms < 1000 {
        format!("{} ms", ms)
    } else {
        format!("{:.2} s", ms as f64 / 1000.0)
    }
}

/// Whether a `{{variable}}` will resolve when the request is sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VarState {
    Defined,
    /// Defined, but its value is empty.
    Empty,
    /// Not defined anywhere the request can see (or disabled).
    Missing,
}

/// Matches `{{name}}` blocks; group 1 is the name.
pub static VARIABLE_RE: once_cell::sync::Lazy<regex::Regex> =
    once_cell::sync::Lazy::new(|| regex::Regex::new(r"\{\{([^{}]*)\}\}").unwrap());

/// HTML-escapes `text` and wraps every `{{variable}}` in a chip colored by
/// its [`VarState`], for the overlay behind the URL input. The
/// `hovered`-th variable (0-based) is underlined.
pub fn highlight_variables(
    text: &str,
    state_of: impl Fn(&str) -> VarState,
    hovered: Option<usize>,
) -> String {
    let mut html = String::with_capacity(text.len() + 64);
    let mut last = 0;
    for (n, caps) in VARIABLE_RE.captures_iter(text).enumerate() {
        let whole = caps.get(0).expect("match");
        html.push_str(&html_escape::encode_text(&text[last..whole.start()]));
        let color = match state_of(caps[1].trim()) {
            VarState::Defined => "text-accent-ink bg-accent/15",
            VarState::Empty => "text-amber-300 bg-amber-500/15",
            VarState::Missing => "text-rose-300 bg-rose-500/20",
        };
        let underline = if hovered == Some(n) {
            " underline decoration-2 underline-offset-4"
        } else {
            ""
        };
        html.push_str(&format!(
            r#"<span class="{color} rounded-sm{underline}">{}</span>"#,
            html_escape::encode_text(whole.as_str())
        ));
        last = whole.end();
    }
    html.push_str(&html_escape::encode_text(&text[last..]));
    html
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_size_picks_unit() {
        assert_eq!(format_size(512), "512 B");
        assert_eq!(format_size(1229), "1.2 KB");
        assert_eq!(format_size(3 * 1024 * 1024 + 400 * 1024), "3.4 MB");
    }

    #[test]
    fn format_duration_switches_to_seconds() {
        assert_eq!(format_duration(124), "124 ms");
        assert_eq!(format_duration(1320), "1.32 s");
    }

    #[test]
    fn highlight_variables_wraps_and_escapes() {
        let html = highlight_variables("{{base_url}}/a?x=<b>", |_| VarState::Defined, None);
        assert!(html.starts_with(
            "<span class=\"text-accent-ink bg-accent/15 rounded-sm\">{{base_url}}</span>"
        ));
        assert!(html.ends_with("/a?x=&lt;b&gt;"));
    }

    #[test]
    fn highlight_variables_colors_by_state_and_underlines_hovered() {
        let html = highlight_variables(
            "{{a}}/{{ b }}",
            |name| {
                if name == "a" {
                    VarState::Defined
                } else {
                    VarState::Missing
                }
            },
            Some(1),
        );
        assert!(html.contains("text-rose-300 bg-rose-500/20 rounded-sm underline"));
        assert!(
            !html.starts_with("<span class=\"text-accent-ink bg-accent/15 rounded-sm underline")
        );
    }

    #[test]
    fn highlight_variables_leaves_plain_text() {
        assert_eq!(
            highlight_variables("https://example.com", |_| VarState::Defined, None),
            "https://example.com"
        );
    }
}
