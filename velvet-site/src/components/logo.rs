use dioxus::prelude::*;

/// The Velvet "V" mark on its violet tile, same paths as `VelvetLogo` in the app.
#[component]
pub fn Logo(#[props(default = 32)] size: u32) -> Element {
    let glyph = size * 5 / 8;
    rsx! {
        span {
            class: "inline-flex items-center justify-center rounded-lg bg-accent/15 ring-1 ring-accent/40 text-accent-ink shrink-0",
            style: "width: {size}px; height: {size}px;",
            svg {
                xmlns: "http://www.w3.org/2000/svg",
                width: "{glyph}",
                height: "{glyph}",
                "viewBox": "0 0 24 24",
                fill: "none",
                path { d: "M4 4L12 20L20 4H15L12 10L9 4H4Z", fill: "currentColor", "fill-opacity": "0.9" }
                path { d: "M12 20L15 14L12 10L9 14L12 20Z", fill: "currentColor", "fill-opacity": "0.5" }
            }
        }
    }
}
