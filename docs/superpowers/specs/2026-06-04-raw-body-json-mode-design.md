# Raw Body JSON Mode with Syntax Highlighting

**Date:** 2026-06-04  
**Status:** Approved

## Overview

Add a JSON/Text toggle to the Raw body editor in the request workbench. When JSON mode is active, the plain textarea is replaced with an overlay editor that renders syntax-highlighted JSON beneath a transparent, editable textarea. A Beautify button pretty-prints the JSON on demand.

## Goals

- Let users select JSON or Text mode for the raw request body
- Render live syntax-highlighted JSON as the user types (overlay/mirror technique)
- Auto-select JSON mode when the request's Content-Type header contains `application/json`
- Reset mode selection when switching tabs (transient UI state, not persisted)
- Provide a Beautify button to format/pretty-print the JSON content

## Non-Goals

- Persisting the JSON/Text selection to the model or save file
- JSON validation errors or inline linting
- Supporting other languages (XML, YAML, etc.) in this iteration

## Architecture

### Model changes

None. The raw content type is purely UI state.

### State

A single signal in `workbench.rs`, scoped to the Raw body arm:

```rust
let mut raw_format: Signal<(usize, bool)> = use_signal(|| (usize::MAX, false));
// fields: (tracked_tab_id, is_json_mode)
```

On each render of the Raw arm, compare `tracked_tab_id` to the current tab's ID. If they differ, re-derive `is_json_mode` from the request headers and update the signal. This handles both "reset on tab switch" and "auto-detect from Content-Type" in one place.

**Auto-detection rule:** any header where `key.to_lowercase() == "content-type"` and `value.to_lowercase().contains("application/json")` → `is_json_mode = true`.

### UI layout

A sub-toolbar appears between the body-type radio row and the editor, visible only when `BodyType::Raw` is active:

```
[ JSON  ●  Text ]                      [ Beautify ]
┌─────────────────────────────────────────────────┐
│  {                                              │
│    "key": "value"                               │
│  }                                              │
└─────────────────────────────────────────────────┘
```

- **Toggle:** two small pill buttons (`JSON` / `Text`), styled consistently with the response viewer's Pretty/Raw/Preview buttons (`bg-blue-600/30 text-blue-400` for active, `text-slate-400 hover:text-slate-200` for inactive)
- **Beautify:** right-aligned in the sub-toolbar, only rendered in JSON mode; calls `serde_json::from_str` + `to_string_pretty`, writes result back to `tab.request.body.raw_content`

### Overlay stack (JSON mode)

```
div [position: relative, h-64, rounded, border border-slate-700, bg-slate-800]
  pre  [position: absolute, inset-0, px-3 py-2, font-mono text-sm,
        white-space: pre-wrap, word-break: break-all,
        overflow: hidden, pointer-events: none,
        dangerous_inner_html: highlight_json(&raw_content)]
  textarea [position: absolute, inset-0, px-3 py-2, font-mono text-sm,
            bg-transparent, color: transparent, caret-color: white,
            z-index: 1, resize: none, overflow-y: auto, focus:outline-none,
            onscroll: eval() syncs pre scroll,
            oninput: writes to raw_content]
```

**Text mode:** the container renders only a plain textarea with `text-slate-200` — no `<pre>` layer.

### Scroll synchronisation

On the textarea's `onscroll` event:

```rust
onscroll: move |_| {
    let _ = eval(r"
        const ta = document.getElementById('raw-body-textarea');
        const pre = document.getElementById('raw-body-pre');
        if (ta && pre) { pre.scrollTop = ta.scrollTop; pre.scrollLeft = ta.scrollLeft; }
    ");
}
```

The IDs are safe (only one raw body editor is visible at a time).

### JSON highlighting

Reuses the existing `highlight_json()` function from `response_viewer.rs`, which is already `pub`. No changes to that module are required.

Colour scheme (inherited from existing function):
- Keys → `text-blue-400`
- String values → `text-green-400`
- Numeric values → `text-orange-400`
- Booleans / null → `text-purple-400`

## Files changed

| File | Change |
|------|--------|
| `velvet/src/components/workbench.rs` | Replace the `BodyType::Raw` arm with overlay editor + sub-toolbar |

## Pixel-perfect alignment requirements

Both the `<pre>` and `<textarea>` must share:
- `font-family`: `font-mono` (Tailwind)
- `font-size`: `text-sm`
- `line-height`: browser default for `text-sm` (1.25rem)
- `padding`: `px-3 py-2`
- `white-space`: `pre-wrap` (set explicitly on both)
- `box-sizing`: `border-box` (Tailwind default via preflight)

Any drift here causes text to visually misalign with its highlight spans.
