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
pub fn UploadCloud(props: IconProps) -> Element {
    svg_wrap(props.size, props.class.clone(), rsx! {
        path { d: "M4 14.899A7 7 0 1 1 15.71 8h1.79a4.5 4.5 0 0 1 2.5 8.242" }
        path { d: "M12 12v9" }
        path { d: "m16 16-4-4-4 4" }
    })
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
