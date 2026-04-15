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
    svg_wrap(props.size, props.class, rsx! {
        path { d: "M4 14a1 1 0 0 1-.78-1.63l9.9-10.2a.5.5 0 0 1 .86.46l-1.92 6.02A1 1 0 0 0 13 10h7a1 1 0 0 1 .78 1.63l-9.9 10.2a.5.5 0 0 1-.86-.46l1.92-6.02A1 1 0 0 0 11 14z" }
    })
}

#[component]
pub fn FolderOpen(props: IconProps) -> Element {
    svg_wrap(props.size, props.class, rsx! {
        path { d: "m6 14 1.5-2.9A2 2 0 0 1 9.24 10H20a2 2 0 0 1 1.94 2.5l-1.54 6a2 2 0 0 1-1.95 1.5H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h3.9a2 2 0 0 1 1.69.9l.81 1.2a2 2 0 0 0 1.67.9H18a2 2 0 0 1 2 2v2" }
    })
}

#[component]
pub fn Layers(props: IconProps) -> Element {
    svg_wrap(props.size, props.class, rsx! {
        path { d: "m12.83 2.18a2 2 0 0 0-1.66 0L2.6 6.08a1 1 0 0 0 0 1.83l8.58 3.91a2 2 0 0 0 1.66 0l8.58-3.9a1 1 0 0 0 0-1.83Z" }
        path { d: "m6.08 9.5-3.5 1.6a1 1 0 0 0 0 1.81l8.6 3.91a2 2 0 0 0 1.65 0l8.58-3.9a1 1 0 0 0 0-1.83l-3.5-1.59" }
        path { d: "m6.08 14.5-3.5 1.6a1 1 0 0 0 0 1.81l8.6 3.91a2 2 0 0 0 1.65 0l8.58-3.9a1 1 0 0 0 0-1.83l-3.5-1.59" }
    })
}

#[component]
pub fn CircleCheck(props: IconProps) -> Element {
    svg_wrap(props.size, props.class, rsx! {
        circle { cx: "12", cy: "12", r: "10" }
        path { d: "m9 12 2 2 4-4" }
    })
}

#[component]
pub fn HistoryIcon(props: IconProps) -> Element {
    svg_wrap(props.size, props.class, rsx! {
        path { d: "M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8" }
        path { d: "M3 3v5h5" }
        path { d: "M12 7v5l4 2" }
    })
}

#[component]
pub fn Plus(props: IconProps) -> Element {
    svg_wrap(props.size, props.class, rsx! {
        path { d: "M5 12h14" }
        path { d: "M12 5v14" }
    })
}

#[component]
pub fn ChevronRight(props: IconProps) -> Element {
    svg_wrap(props.size, props.class, rsx! {
        path { d: "m9 18 6-6-6-6" }
    })
}

#[component]
pub fn ChevronDown(props: IconProps) -> Element {
    svg_wrap(props.size, props.class, rsx! {
        path { d: "m6 9 6 6 6-6" }
    })
}

#[component]
pub fn Circle(props: IconProps) -> Element {
    svg_wrap(props.size, props.class, rsx! {
        circle { cx: "12", cy: "12", r: "10" }
    })
}

#[component]
pub fn Trash2(props: IconProps) -> Element {
    svg_wrap(props.size, props.class, rsx! {
        path { d: "M3 6h18" }
        path { d: "M19 6v14c0 1-1 2-2 2H7c-1 0-2-1-2-2V6" }
        path { d: "M8 6V4c0-1 1-2 2-2h4c1 0 2 1 2 2v2" }
        path { d: "M10 11v6" }
        path { d: "M14 11v6" }
    })
}

#[component]
pub fn Pencil(props: IconProps) -> Element {
    svg_wrap(props.size, props.class, rsx! {
        path { d: "M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497z" }
        path { d: "m15 5 4 4" }
    })
}

#[component]
pub fn X(props: IconProps) -> Element {
    svg_wrap(props.size, props.class, rsx! {
        path { d: "M18 6 6 18" }
        path { d: "m6 6 12 12" }
    })
}

#[component]
pub fn Check(props: IconProps) -> Element {
    svg_wrap(props.size, props.class, rsx! {
        path { d: "M20 6 9 17l-5-5" }
    })
}

#[component]
pub fn Upload(props: IconProps) -> Element {
    svg_wrap(props.size, props.class, rsx! {
        path { d: "M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4" }
        polyline { points: "17 8 12 3 7 8" }
        line { x1: "12", y1: "3", x2: "12", y2: "15" }
    })
}

#[component]
pub fn File(props: IconProps) -> Element {
    svg_wrap(props.size, props.class, rsx! {
        path { d: "M14.5 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7.5L14.5 2z" }
        polyline { points: "14 2 14 8 20 8" }
    })
}

#[component]
pub fn Link(props: IconProps) -> Element {
    svg_wrap(props.size, props.class, rsx! {
        path { d: "M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71" }
        path { d: "M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71" }
    })
}

#[component]
pub fn MoreVertical(props: IconProps) -> Element {
    svg_wrap(props.size, props.class, rsx! {
        circle { cx: "12", cy: "12", r: "1" }
        circle { cx: "12", cy: "5", r: "1" }
        circle { cx: "12", cy: "19", r: "1" }
    })
}

#[component]
pub fn RotateCw(props: IconProps) -> Element {
    svg_wrap(props.size, props.class, rsx! {
        path { d: "M21 12a9 9 0 1 1-9-9c2.52 0 4.93 1 6.74 2.74L21 8" }
        path { d: "M21 3v5h-5" }
    })
}

#[component]
pub fn FolderPlus(props: IconProps) -> Element {
    svg_wrap(props.size, props.class, rsx! {
        path { d: "M12 10v6" }
        path { d: "M9 13h6" }
        path { d: "M20 20a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2h3.9a2 2 0 0 1 1.69.9l.81 1.2a2 2 0 0 0 1.67.9H20a2 2 0 0 1 2 2v2.5" }
        path { d: "M20 10v10" }
    })
}

#[component]
pub fn AlertCircle(props: IconProps) -> Element {
    svg_wrap(props.size, props.class, rsx! {
        circle { cx: "12", cy: "12", r: "10" }
        line { x1: "12", y1: "8", x2: "12", y2: "12" }
        line { x1: "12", y1: "16", x2: "12.01", y2: "16" }
    })
}
