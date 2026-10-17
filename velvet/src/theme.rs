//! Shared styling helpers: class strings and small formatters used by several
//! components, so the look stays consistent across the app.

use crate::engine::models::HttpMethod;

/// Standard text input on a dark surface.
pub const INPUT: &str = "bg-canvas border border-edge text-slate-200 placeholder:text-slate-500 rounded-md px-3 py-2 text-sm outline-none transition-colors focus:border-accent focus:ring-2 focus:ring-accent/20";

/// Monospace variant of [`INPUT`] for keys, values and URLs.
pub const INPUT_MONO: &str = "bg-canvas border border-edge text-slate-200 placeholder:text-slate-500 rounded-md px-3 py-2 text-sm font-mono outline-none transition-colors focus:border-accent focus:ring-2 focus:ring-accent/20";

/// Borderless cell input used inside key/value tables.
pub const CELL_INPUT: &str = "w-full bg-transparent text-slate-200 placeholder:text-slate-600 px-3 py-2.5 text-sm font-mono outline-none rounded focus:bg-canvas focus:ring-1 focus:ring-accent/40";

pub const BUTTON_PRIMARY: &str = "inline-flex items-center justify-center gap-2 bg-accent hover:bg-accent-hover text-white px-4 py-2 rounded-md text-sm font-semibold shadow-lg shadow-accent/20 transition-colors disabled:opacity-60";

pub const BUTTON_SECONDARY: &str = "inline-flex items-center justify-center gap-2 bg-raised hover:bg-hover border border-edge text-slate-200 px-4 py-2 rounded-md text-sm font-semibold transition-colors";

pub const BUTTON_GHOST: &str = "inline-flex items-center justify-center gap-2 text-slate-400 hover:text-slate-100 px-3 py-2 rounded-md text-sm font-medium transition-colors";

pub const ICON_BUTTON: &str = "inline-flex items-center justify-center size-8 rounded-md text-slate-400 hover:text-slate-100 hover:bg-hover transition-colors";

/// Small uppercase section label ("QUERY PARAMETERS").
pub const SECTION_LABEL: &str = "text-[11px] font-semibold uppercase tracking-wider text-slate-500";

/// Dropdown / popover surface.
pub const MENU: &str = "bg-raised border border-edge rounded-lg shadow-2xl shadow-black/40 py-1";

pub const MENU_ITEM: &str = "w-full text-left px-3 py-2 text-sm text-slate-300 hover:bg-hover hover:text-slate-100 flex items-center gap-2.5 transition-colors";

/// Full-screen dimmed backdrop behind a modal.
pub const MODAL_BACKDROP: &str = "fixed inset-0 bg-black/60 backdrop-blur-sm z-[60] flex items-center justify-center p-4";

pub const MODAL_PANEL: &str = "bg-raised border border-edge w-full rounded-xl shadow-2xl shadow-black/50 overflow-hidden flex flex-col";

pub fn method_label(method: &HttpMethod) -> &'static str {
    match method {
        HttpMethod::GET => "GET",
        HttpMethod::POST => "POST",
        HttpMethod::PUT => "PUT",
        HttpMethod::DELETE => "DELETE",
        HttpMethod::PATCH => "PATCH",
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
    }
}

pub fn method_text_class(method: &HttpMethod) -> &'static str {
    match method {
        HttpMethod::GET => "text-emerald-400",
        HttpMethod::POST => "text-accent-ink",
        HttpMethod::PUT => "text-amber-400",
        HttpMethod::DELETE => "text-rose-400",
        HttpMethod::PATCH => "text-sky-400",
    }
}

/// Background tint matching [`method_text_class`], for the method selector.
pub fn method_bg_class(method: &HttpMethod) -> &'static str {
    match method {
        HttpMethod::GET => "bg-emerald-500/10",
        HttpMethod::POST => "bg-accent/15",
        HttpMethod::PUT => "bg-amber-500/10",
        HttpMethod::DELETE => "bg-rose-500/10",
        HttpMethod::PATCH => "bg-sky-500/10",
    }
}

/// Stable color dot for an environment, derived from its name.
pub fn env_dot_class(name: &str) -> &'static str {
    const COLORS: [&str; 6] = ["bg-emerald-400", "bg-amber-400", "bg-sky-400", "bg-slate-400", "bg-violet-400", "bg-pink-400"];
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

/// HTML-escapes `text` and wraps every `{{variable}}` in an accent chip, for
/// the overlay behind the URL input.
pub fn highlight_variables(text: &str) -> String {
    static RE_VAR: once_cell::sync::Lazy<regex::Regex> =
        once_cell::sync::Lazy::new(|| regex::Regex::new(r"\{\{[^{}]*\}\}").unwrap());
    let escaped = html_escape::encode_text(text).into_owned();
    RE_VAR
        .replace_all(&escaped, r#"<span class="text-accent-ink bg-accent/15 rounded-sm">$0</span>"#)
        .into_owned()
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
        let html = highlight_variables("{{base_url}}/a?x=<b>");
        assert!(html.starts_with("<span class=\"text-accent-ink bg-accent/15 rounded-sm\">{{base_url}}</span>"));
        assert!(html.ends_with("/a?x=&lt;b&gt;"));
    }

    #[test]
    fn highlight_variables_leaves_plain_text() {
        assert_eq!(highlight_variables("https://example.com"), "https://example.com");
    }
}
