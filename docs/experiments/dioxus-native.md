# Experiment: Velvet on the Dioxus native renderer (Blitz)

Not for merging. This branch builds Velvet with `dioxus-native` 0.7.9 instead of the webview.

    cargo run -p velvet --no-default-features --features native

The default build (`desktop` feature) is unchanged.

## What the branch changes

- `velvet/Cargo.toml`: `desktop` (default) and `native` features.
- `Cargo.lock`: `image` pinned down to 0.25.6, which `blitz-dom` 0.2.4 requires exactly.
- `velvet/src/main.rs`: window, menu bar and window-state code only under `desktop`; a native `main`;
  the Tailwind sheet is inlined (no dx asset server under plain cargo) with two workarounds:
  - drop `::file-selector-button` from selector lists (Blitz drops the whole rule otherwise,
    which loses Tailwind's border and button resets);
  - rewrite `oklch()` colors as `rgb()` (SVG icons with `currentColor` are not painted otherwise).

## Known gaps on Blitz

- `document::eval` is a no-op: clipboard copy, `{{variable}}` hover popover and Ctrl/Cmd-click jump,
  URL overlay scroll sync, scroll-into-view and focus after a jump all do nothing.
- `<select>` renders all options inline (HTTP method picker and other selects).
- `z-index` is ignored for painting and hit testing: popovers (settings menu, dropdowns) draw and
  click under later siblings; `fixed inset-0` click-away backdrops don't work.
- `type="password"` inputs are not masked (secret variables and auth fields show in clear).
- No native menu bar (Cmd/Ctrl+W, Cmd/Ctrl+S accelerators), window icon, or saved window size/position.
