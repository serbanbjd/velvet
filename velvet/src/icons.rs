use dioxus::prelude::*;

// Shared SVG wrapper props
#[derive(Props, Clone, PartialEq)]
pub struct IconProps {
    #[props(default = 24)]
    pub size: u32,
    pub class: Option<String>,
}

fn svg_wrap(size: u32, class: Option<String>, children: Element) -> Element {
    rsx! {
        svg {
            xmlns: "http://www.w3.org/2000/svg",
            width: "{size}",
            height: "{size}",
            "viewBox": "0 0 24 24",
            fill: "none",
            stroke: "currentColor",
            "stroke-width": "2",
            "stroke-linecap": "round",
            "stroke-linejoin": "round",
            class: if let Some(c) = class { "{c}" },
            {children}
        }
    }
}

#[component]
pub fn Zap(props: IconProps) -> Element {
    svg_wrap(
        props.size,
        props.class,
        rsx! {
            path { d: "M4 14a1 1 0 0 1-.78-1.63l9.9-10.2a.5.5 0 0 1 .86.46l-1.92 6.02A1 1 0 0 0 13 10h7a1 1 0 0 1 .78 1.63l-9.9 10.2a.5.5 0 0 1-.86-.46l1.92-6.02A1 1 0 0 0 11 14z" }
        },
    )
}

#[component]
pub fn FolderOpen(props: IconProps) -> Element {
    svg_wrap(
        props.size,
        props.class,
        rsx! {
            path { d: "m6 14 1.5-2.9A2 2 0 0 1 9.24 10H20a2 2 0 0 1 1.94 2.5l-1.54 6a2 2 0 0 1-1.95 1.5H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h3.9a2 2 0 0 1 1.69.9l.81 1.2a2 2 0 0 0 1.67.9H18a2 2 0 0 1 2 2v2" }
        },
    )
}

#[component]
pub fn Layers(props: IconProps) -> Element {
    svg_wrap(
        props.size,
        props.class,
        rsx! {
            path { d: "m12.83 2.18a2 2 0 0 0-1.66 0L2.6 6.08a1 1 0 0 0 0 1.83l8.58 3.91a2 2 0 0 0 1.66 0l8.58-3.9a1 1 0 0 0 0-1.83Z" }
            path { d: "m6.08 9.5-3.5 1.6a1 1 0 0 0 0 1.81l8.6 3.91a2 2 0 0 0 1.65 0l8.58-3.9a1 1 0 0 0 0-1.83l-3.5-1.59" }
            path { d: "m6.08 14.5-3.5 1.6a1 1 0 0 0 0 1.81l8.6 3.91a2 2 0 0 0 1.65 0l8.58-3.9a1 1 0 0 0 0-1.83l-3.5-1.59" }
        },
    )
}

#[component]
pub fn CircleCheck(props: IconProps) -> Element {
    svg_wrap(
        props.size,
        props.class,
        rsx! {
            circle { cx: "12", cy: "12", r: "10" }
            path { d: "m9 12 2 2 4-4" }
        },
    )
}

#[component]
pub fn HistoryIcon(props: IconProps) -> Element {
    svg_wrap(
        props.size,
        props.class,
        rsx! {
            path { d: "M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8" }
            path { d: "M3 3v5h5" }
            path { d: "M12 7v5l4 2" }
        },
    )
}

#[component]
pub fn Plus(props: IconProps) -> Element {
    svg_wrap(
        props.size,
        props.class,
        rsx! {
            path { d: "M5 12h14" }
            path { d: "M12 5v14" }
        },
    )
}

#[component]
pub fn ChevronRight(props: IconProps) -> Element {
    svg_wrap(
        props.size,
        props.class,
        rsx! {
            path { d: "m9 18 6-6-6-6" }
        },
    )
}

#[component]
pub fn ChevronDown(props: IconProps) -> Element {
    svg_wrap(
        props.size,
        props.class,
        rsx! {
            path { d: "m6 9 6 6 6-6" }
        },
    )
}

#[component]
pub fn Circle(props: IconProps) -> Element {
    svg_wrap(
        props.size,
        props.class,
        rsx! {
            circle { cx: "12", cy: "12", r: "10" }
        },
    )
}

#[component]
pub fn Trash2(props: IconProps) -> Element {
    svg_wrap(
        props.size,
        props.class,
        rsx! {
            path { d: "M3 6h18" }
            path { d: "M19 6v14c0 1-1 2-2 2H7c-1 0-2-1-2-2V6" }
            path { d: "M8 6V4c0-1 1-2 2-2h4c1 0 2 1 2 2v2" }
            path { d: "M10 11v6" }
            path { d: "M14 11v6" }
        },
    )
}

#[component]
pub fn Pencil(props: IconProps) -> Element {
    svg_wrap(
        props.size,
        props.class,
        rsx! {
            path { d: "M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497z" }
            path { d: "m15 5 4 4" }
        },
    )
}

#[component]
pub fn X(props: IconProps) -> Element {
    svg_wrap(
        props.size,
        props.class,
        rsx! {
            path { d: "M18 6 6 18" }
            path { d: "m6 6 12 12" }
        },
    )
}

#[component]
pub fn Check(props: IconProps) -> Element {
    svg_wrap(
        props.size,
        props.class,
        rsx! {
            path { d: "M20 6 9 17l-5-5" }
        },
    )
}

#[component]
pub fn Upload(props: IconProps) -> Element {
    svg_wrap(
        props.size,
        props.class,
        rsx! {
            path { d: "M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4" }
            polyline { points: "17 8 12 3 7 8" }
            line { x1: "12", y1: "3", x2: "12", y2: "15" }
        },
    )
}

#[component]
pub fn File(props: IconProps) -> Element {
    svg_wrap(
        props.size,
        props.class,
        rsx! {
            path { d: "M14.5 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7.5L14.5 2z" }
            polyline { points: "14 2 14 8 20 8" }
        },
    )
}

#[component]
pub fn Link(props: IconProps) -> Element {
    svg_wrap(
        props.size,
        props.class,
        rsx! {
            path { d: "M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71" }
            path { d: "M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71" }
        },
    )
}

#[component]
pub fn MoreVertical(props: IconProps) -> Element {
    svg_wrap(
        props.size,
        props.class,
        rsx! {
            circle { cx: "12", cy: "12", r: "1" }
            circle { cx: "12", cy: "5", r: "1" }
            circle { cx: "12", cy: "19", r: "1" }
        },
    )
}

#[component]
pub fn RotateCw(props: IconProps) -> Element {
    svg_wrap(
        props.size,
        props.class,
        rsx! {
            path { d: "M21 12a9 9 0 1 1-9-9c2.52 0 4.93 1 6.74 2.74L21 8" }
            path { d: "M21 3v5h-5" }
        },
    )
}

#[component]
pub fn FolderPlus(props: IconProps) -> Element {
    svg_wrap(
        props.size,
        props.class,
        rsx! {
            path { d: "M12 10v6" }
            path { d: "M9 13h6" }
            path { d: "M20 20a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2h3.9a2 2 0 0 1 1.69.9l.81 1.2a2 2 0 0 0 1.67.9H20a2 2 0 0 1 2 2v2.5" }
            path { d: "M20 10v10" }
        },
    )
}

#[component]
pub fn AlertCircle(props: IconProps) -> Element {
    svg_wrap(
        props.size,
        props.class,
        rsx! {
            circle { cx: "12", cy: "12", r: "10" }
            line { x1: "12", y1: "8", x2: "12", y2: "12" }
            line { x1: "12", y1: "16", x2: "12.01", y2: "16" }
        },
    )
}

#[component]
pub fn SendIcon(props: IconProps) -> Element {
    svg_wrap(
        props.size,
        props.class,
        rsx! {
            path { d: "M14.536 21.686a.5.5 0 0 0 .937-.024l6.5-19a.496.496 0 0 0-.635-.635l-19 6.5a.5.5 0 0 0-.024.937l7.93 3.18a2 2 0 0 1 1.112 1.11z" }
            path { d: "m21.854 2.147-10.94 10.939" }
        },
    )
}

#[component]
pub fn SaveIcon(props: IconProps) -> Element {
    svg_wrap(
        props.size,
        props.class,
        rsx! {
            path { d: "M15.2 3a2 2 0 0 1 1.4.6l3.8 3.8a2 2 0 0 1 .6 1.4V19a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z" }
            path { d: "M17 21v-7a1 1 0 0 0-1-1H8a1 1 0 0 0-1 1v7" }
            path { d: "M7 3v4a1 1 0 0 0 1 1h7" }
        },
    )
}

#[component]
pub fn SettingsIcon(props: IconProps) -> Element {
    svg_wrap(
        props.size,
        props.class,
        rsx! {
            path { d: "M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z" }
            circle { cx: "12", cy: "12", r: "3" }
        },
    )
}

#[component]
pub fn CopyIcon(props: IconProps) -> Element {
    svg_wrap(
        props.size,
        props.class,
        rsx! {
            rect { width: "14", height: "14", x: "8", y: "8", rx: "2", ry: "2" }
            path { d: "M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2" }
        },
    )
}

#[component]
pub fn SearchIcon(props: IconProps) -> Element {
    svg_wrap(
        props.size,
        props.class,
        rsx! {
            circle { cx: "11", cy: "11", r: "8" }
            path { d: "m21 21-4.3-4.3" }
        },
    )
}

#[component]
pub fn Folder(props: IconProps) -> Element {
    svg_wrap(
        props.size,
        props.class,
        rsx! {
            path { d: "M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z" }
        },
    )
}

#[component]
pub fn Info(props: IconProps) -> Element {
    svg_wrap(
        props.size,
        props.class,
        rsx! {
            circle { cx: "12", cy: "12", r: "10" }
            path { d: "M12 16v-4" }
            path { d: "M12 8h.01" }
        },
    )
}

#[component]
pub fn CloudUpload(props: IconProps) -> Element {
    svg_wrap(
        props.size,
        props.class,
        rsx! {
            path { d: "M12 13v8" }
            path { d: "M4 14.899A7 7 0 1 1 15.71 8h1.79a4.5 4.5 0 0 1 2.5 8.242" }
            path { d: "m8 17 4-4 4 4" }
        },
    )
}

#[component]
pub fn CodeIcon(props: IconProps) -> Element {
    svg_wrap(
        props.size,
        props.class,
        rsx! {
            path { d: "m16 18 6-6-6-6" }
            path { d: "m8 6-6 6 6 6" }
        },
    )
}

#[component]
pub fn Inbox(props: IconProps) -> Element {
    svg_wrap(
        props.size,
        props.class,
        rsx! {
            path { d: "M22 12h-6l-2 3h-4l-2-3H2" }
            path { d: "M5.45 5.11 2 12v6a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2v-6l-3.45-6.89A2 2 0 0 0 16.76 4H7.24a2 2 0 0 0-1.79 1.11z" }
        },
    )
}

/// The Velvet brand mark: a "V" built from two facets.
#[component]
pub fn VelvetLogo(props: IconProps) -> Element {
    rsx! {
        svg {
            xmlns: "http://www.w3.org/2000/svg",
            width: "{props.size}",
            height: "{props.size}",
            "viewBox": "0 0 24 24",
            fill: "none",
            class: if let Some(c) = props.class { "{c}" },
            path { d: "M4 4L12 20L20 4H15L12 10L9 4H4Z", fill: "currentColor", "fill-opacity": "0.9" }
            path { d: "M12 20L15 14L12 10L9 14L12 20Z", fill: "currentColor", "fill-opacity": "0.5" }
        }
    }
}

#[component]
pub fn Eye(props: IconProps) -> Element {
    svg_wrap(
        props.size,
        props.class,
        rsx! {
            path { d: "M2.062 12.348a1 1 0 0 1 0-.696 10.75 10.75 0 0 1 19.876 0 1 1 0 0 1 0 .696 10.75 10.75 0 0 1-19.876 0" }
            circle { cx: "12", cy: "12", r: "3" }
        },
    )
}

#[component]
pub fn EyeOff(props: IconProps) -> Element {
    svg_wrap(
        props.size,
        props.class,
        rsx! {
            path { d: "M10.733 5.076a10.744 10.744 0 0 1 11.205 6.575 1 1 0 0 1 0 .696 10.747 10.747 0 0 1-1.444 2.49" }
            path { d: "M14.084 14.158a3 3 0 0 1-4.242-4.242" }
            path { d: "M17.479 17.499a10.75 10.75 0 0 1-15.417-5.151 1 1 0 0 1 0-.696 10.75 10.75 0 0 1 4.446-5.143" }
            path { d: "m2 2 20 20" }
        },
    )
}

#[component]
pub fn Lock(props: IconProps) -> Element {
    svg_wrap(
        props.size,
        props.class,
        rsx! {
            rect { width: "18", height: "11", x: "3", y: "11", rx: "2", ry: "2" }
            path { d: "M7 11V7a5 5 0 0 1 10 0v4" }
        },
    )
}

#[component]
pub fn Download(props: IconProps) -> Element {
    svg_wrap(
        props.size,
        props.class,
        rsx! {
            path { d: "M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4" }
            polyline { points: "7 10 12 15 17 10" }
            line { x1: "12", x2: "12", y1: "15", y2: "3" }
        },
    )
}

#[component]
pub fn FolderInput(props: IconProps) -> Element {
    svg_wrap(
        props.size,
        props.class,
        rsx! {
            path { d: "M2 9V5a2 2 0 0 1 2-2h3.9a2 2 0 0 1 1.69.9l.81 1.2a2 2 0 0 0 1.67.9H20a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H4a2 2 0 0 1-2-1" }
            path { d: "M2 13h10" }
            path { d: "m9 16 3-3-3-3" }
        },
    )
}

#[component]
pub fn Mail(props: IconProps) -> Element {
    svg_wrap(
        props.size,
        props.class,
        rsx! {
            rect { x: "2", y: "4", width: "20", height: "16", rx: "2" }
            path { d: "m22 7-8.97 5.7a1.94 1.94 0 0 1-2.06 0L2 7" }
        },
    )
}

#[component]
pub fn Bug(props: IconProps) -> Element {
    svg_wrap(
        props.size,
        props.class,
        rsx! {
            path { d: "m8 2 1.88 1.88" }
            path { d: "M14.12 3.88 16 2" }
            path { d: "M9 7.13v-1a3.003 3.003 0 1 1 6 0v1" }
            path { d: "M12 20c-3.3 0-6-2.7-6-6v-3a4 4 0 0 1 4-4h4a4 4 0 0 1 4 4v3c0 3.3-2.7 6-6 6" }
            path { d: "M12 20v-9" }
            path { d: "M6.53 9C4.6 8.8 3 7.1 3 5" }
            path { d: "M6 13H2" }
            path { d: "M3 21c0-2.1 1.7-3.9 3.8-4" }
            path { d: "M20.97 5c0 2.1-1.6 3.8-3.5 4" }
            path { d: "M22 13h-4" }
            path { d: "M17.2 17c2.1.1 3.8 1.9 3.8 4" }
        },
    )
}

#[component]
pub fn CookieIcon(props: IconProps) -> Element {
    svg_wrap(
        props.size,
        props.class,
        rsx! {
            path { d: "M12 2a10 10 0 1 0 10 10 4 4 0 0 1-5-5 4 4 0 0 1-5-5" }
            path { d: "M8.5 8.5v.01" }
            path { d: "M16 15.5v.01" }
            path { d: "M12 12v.01" }
            path { d: "M11 17v.01" }
            path { d: "M7 14v.01" }
        },
    )
}

#[component]
pub fn ExternalLink(props: IconProps) -> Element {
    svg_wrap(
        props.size,
        props.class,
        rsx! {
            path { d: "M15 3h6v6" }
            path { d: "M10 14 21 3" }
            path { d: "M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6" }
        },
    )
}

#[component]
pub fn Globe(props: IconProps) -> Element {
    svg_wrap(
        props.size,
        props.class,
        rsx! {
            circle { cx: "12", cy: "12", r: "10" }
            path { d: "M12 2a14.5 14.5 0 0 0 0 20 14.5 14.5 0 0 0 0-20" }
            path { d: "M2 12h20" }
        },
    )
}

#[component]
pub fn FolderSync(props: IconProps) -> Element {
    svg_wrap(
        props.size,
        props.class,
        rsx! {
            path { d: "M9 20H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h3.9a2 2 0 0 1 1.69.9l.81 1.2a2 2 0 0 0 1.67.9H20a2 2 0 0 1 2 2v.5" }
            path { d: "M12 10v4h4" }
            path { d: "m12 14 1.535-1.605a5 5 0 0 1 8 1.5" }
            path { d: "M22 22v-4h-4" }
            path { d: "m22 18-1.535 1.605a5 5 0 0 1-8-1.5" }
        },
    )
}

#[component]
pub fn BookOpen(props: IconProps) -> Element {
    svg_wrap(
        props.size,
        props.class,
        rsx! {
            path { d: "M12 7v14" }
            path { d: "M3 18a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1h5a4 4 0 0 1 4 4 4 4 0 0 1 4-4h5a1 1 0 0 1 1 1v13a1 1 0 0 1-1 1h-6a3 3 0 0 0-3 3 3 3 0 0 0-3-3z" }
        },
    )
}

/// A message Velvet sent over a WebSocket.
#[component]
pub fn ArrowUpRight(props: IconProps) -> Element {
    svg_wrap(
        props.size,
        props.class,
        rsx! {
            path { d: "M7 7h10v10" }
            path { d: "M7 17 17 7" }
        },
    )
}

/// A message received over a WebSocket.
#[component]
pub fn ArrowDownLeft(props: IconProps) -> Element {
    svg_wrap(
        props.size,
        props.class,
        rsx! {
            path { d: "M17 7 7 17" }
            path { d: "M17 17H7V7" }
        },
    )
}

/// WebSocket connections: Connect and new WebSocket requests.
#[component]
pub fn Plug(props: IconProps) -> Element {
    svg_wrap(
        props.size,
        props.class,
        rsx! {
            path { d: "M12 22v-5" }
            path { d: "M9 8V2" }
            path { d: "M15 8V2" }
            path { d: "M18 8v5a4 4 0 0 1-4 4h-4a4 4 0 0 1-4-4V8Z" }
        },
    )
}

/// Disconnect a WebSocket.
#[component]
pub fn Unplug(props: IconProps) -> Element {
    svg_wrap(
        props.size,
        props.class,
        rsx! {
            path { d: "m19 5 3-3" }
            path { d: "m2 22 3-3" }
            path { d: "M6.3 20.3a2.4 2.4 0 0 0 3.4 0L12 18l-6-6-2.3 2.3a2.4 2.4 0 0 0 0 3.4Z" }
            path { d: "M7.5 13.5 10 11" }
            path { d: "M10.5 16.5 13 14" }
            path { d: "m12 6 6 6 2.3-2.3a2.4 2.4 0 0 0 0-3.4l-2.6-2.6a2.4 2.4 0 0 0-3.4 0Z" }
        },
    )
}

/// Saved WebSocket messages.
#[component]
pub fn Bookmark(props: IconProps) -> Element {
    svg_wrap(
        props.size,
        props.class,
        rsx! {
            path { d: "m19 21-7-4-7 4V5a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2v16z" }
        },
    )
}
