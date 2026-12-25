//! Inline SVG icons. Outline icons are Lucide; Apple and GitHub are brand marks.

use dioxus::prelude::*;

#[derive(Props, Clone, PartialEq)]
pub struct IconProps {
    #[props(default = 20)]
    pub size: u32,
    #[props(into)]
    pub class: Option<String>,
}

/// A 24×24 stroke icon in the Lucide style.
fn stroke(props: IconProps, paths: &[&'static str]) -> Element {
    rsx! {
        svg {
            xmlns: "http://www.w3.org/2000/svg",
            width: "{props.size}",
            height: "{props.size}",
            "viewBox": "0 0 24 24",
            fill: "none",
            stroke: "currentColor",
            "stroke-width": "2",
            "stroke-linecap": "round",
            "stroke-linejoin": "round",
            class: props.class.unwrap_or_default(),
            for d in paths.iter().copied() {
                path { d }
            }
        }
    }
}

/// A 24×24 filled icon.
fn filled(props: IconProps, paths: &[&'static str]) -> Element {
    rsx! {
        svg {
            xmlns: "http://www.w3.org/2000/svg",
            width: "{props.size}",
            height: "{props.size}",
            "viewBox": "0 0 24 24",
            fill: "currentColor",
            class: props.class.unwrap_or_default(),
            for d in paths.iter().copied() {
                path { d }
            }
        }
    }
}

#[component]
pub fn ArrowRight(props: IconProps) -> Element {
    stroke(props, &["M5 12h14", "m12 5 7 7-7 7"])
}

#[component]
pub fn Check(props: IconProps) -> Element {
    stroke(props, &["M20 6 9 17l-5-5"])
}

#[component]
pub fn DownloadIcon(props: IconProps) -> Element {
    stroke(
        props,
        &[
            "M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4",
            "m7 10 5 5 5-5",
            "M12 15V3",
        ],
    )
}

#[component]
pub fn Zap(props: IconProps) -> Element {
    stroke(props, &["M4 14a1 1 0 0 1-.78-1.63l9.9-10.2a.5.5 0 0 1 .86.46l-1.92 6.02A1 1 0 0 0 13 10h7a1 1 0 0 1 .78 1.63l-9.9 10.2a.5.5 0 0 1-.86-.46l1.92-6.02A1 1 0 0 0 11 14z"])
}

#[component]
pub fn FolderTree(props: IconProps) -> Element {
    stroke(props, &[
        "M20 10a1 1 0 0 0 1-1V6a1 1 0 0 0-1-1h-2.5a1 1 0 0 1-.8-.4l-.9-1.2A1 1 0 0 0 15 3h-2a1 1 0 0 0-1 1v5a1 1 0 0 0 1 1Z",
        "M20 21a1 1 0 0 0 1-1v-3a1 1 0 0 0-1-1h-2.9a1 1 0 0 1-.88-.55l-.42-.85a1 1 0 0 0-.92-.6H13a1 1 0 0 0-1 1v5a1 1 0 0 0 1 1Z",
        "M3 5a2 2 0 0 0 2 2h3",
        "M3 3v13a2 2 0 0 0 2 2h3",
    ])
}

#[component]
pub fn Braces(props: IconProps) -> Element {
    stroke(
        props,
        &[
            "M8 3H7a2 2 0 0 0-2 2v5a2 2 0 0 1-2 2 2 2 0 0 1 2 2v5c0 1.1.9 2 2 2h1",
            "M16 21h1a2 2 0 0 0 2-2v-5c0-1.1.9-2 2-2a2 2 0 0 1-2-2V5a2 2 0 0 0-2-2h-1",
        ],
    )
}

#[component]
pub fn Import(props: IconProps) -> Element {
    stroke(
        props,
        &[
            "M12 3v12",
            "m8 11 4 4 4-4",
            "M8 5H4a2 2 0 0 0-2 2v10a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2V7a2 2 0 0 0-2-2h-4",
        ],
    )
}

#[component]
pub fn HardDrive(props: IconProps) -> Element {
    stroke(props, &[
        "M22 12H2",
        "M5.45 5.11 2 12v6a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2v-6l-3.45-6.89A2 2 0 0 0 16.76 4H7.24a2 2 0 0 0-1.79 1.11z",
        "M6 16h.01",
        "M10 16h.01",
    ])
}

#[component]
pub fn Palette(props: IconProps) -> Element {
    stroke(props, &[
        "M12 2C6.5 2 2 6.5 2 12s4.5 10 10 10c.926 0 1.648-.746 1.648-1.688 0-.437-.18-.835-.437-1.125-.29-.289-.438-.652-.438-1.125a1.64 1.64 0 0 1 1.668-1.668h1.996c3.051 0 5.555-2.503 5.555-5.554C21.965 6.012 17.461 2 12 2z",
        "M13.5 6.5h.01",
        "M17.5 10.5h.01",
        "M8.5 7.5h.01",
        "M6.5 12.5h.01",
    ])
}

#[component]
pub fn Terminal(props: IconProps) -> Element {
    stroke(props, &["m4 17 6-6-6-6", "M12 19h8"])
}

#[component]
pub fn Windows(props: IconProps) -> Element {
    filled(
        props,
        &[
            "M3 3h8.5v8.5H3z",
            "M12.5 3H21v8.5h-8.5z",
            "M3 12.5h8.5V21H3z",
            "M12.5 12.5H21V21h-8.5z",
        ],
    )
}

#[component]
pub fn Apple(props: IconProps) -> Element {
    filled(props, &[
        "M12.152 6.896c-.948 0-2.415-1.078-3.96-1.04-2.04.027-3.91 1.183-4.961 3.014-2.117 3.675-.546 9.103 1.519 12.09 1.013 1.454 2.208 3.09 3.792 3.039 1.52-.065 2.09-.987 3.935-.987 1.831 0 2.35.987 3.96.948 1.637-.026 2.676-1.48 3.676-2.948 1.156-1.688 1.636-3.325 1.662-3.415-.039-.013-3.182-1.221-3.22-4.857-.026-3.04 2.48-4.494 2.597-4.559-1.429-2.09-3.623-2.324-4.39-2.376-2-.156-3.675 1.09-4.61 1.09zM15.53 3.83c.843-1.012 1.4-2.427 1.245-3.83-1.207.052-2.662.805-3.532 1.818-.78.896-1.454 2.338-1.273 3.714 1.338.104 2.715-.688 3.559-1.701",
    ])
}

#[component]
pub fn GitHub(props: IconProps) -> Element {
    filled(props, &[
        "M12 .297c-6.63 0-12 5.373-12 12 0 5.303 3.438 9.8 8.205 11.385.6.113.82-.258.82-.577 0-.285-.01-1.04-.015-2.04-3.338.724-4.042-1.61-4.042-1.61C4.422 18.07 3.633 17.7 3.633 17.7c-1.087-.744.084-.729.084-.729 1.205.084 1.838 1.236 1.838 1.236 1.07 1.835 2.809 1.305 3.495.998.108-.776.417-1.305.76-1.605-2.665-.3-5.466-1.332-5.466-5.93 0-1.31.465-2.38 1.235-3.22-.135-.303-.54-1.523.105-3.176 0 0 1.005-.322 3.3 1.23.96-.267 1.98-.399 3-.405 1.02.006 2.04.138 3 .405 2.28-1.552 3.285-1.23 3.285-1.23.645 1.653.24 2.873.12 3.176.765.84 1.23 1.91 1.23 3.22 0 4.61-2.805 5.625-5.475 5.92.42.36.81 1.096.81 2.22 0 1.606-.015 2.896-.015 3.286 0 .315.21.69.825.57C20.565 22.092 24 17.592 24 12.297c0-6.627-5.373-12-12-12",
    ])
}

#[component]
pub fn Mail(props: IconProps) -> Element {
    stroke(
        props,
        &[
            "M4 4h16a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2z",
            "m22 7-8.97 5.7a1.94 1.94 0 0 1-2.06 0L2 7",
        ],
    )
}

#[component]
pub fn Bug(props: IconProps) -> Element {
    stroke(
        props,
        &[
            "m8 2 1.88 1.88",
            "M14.12 3.88 16 2",
            "M9 7.13v-1a3.003 3.003 0 1 1 6 0v1",
            "M12 20c-3.3 0-6-2.7-6-6v-3a4 4 0 0 1 4-4h4a4 4 0 0 1 4 4v3c0 3.3-2.7 6-6 6",
            "M12 20v-9",
            "M6.53 9C4.6 8.8 3 7.1 3 5",
            "M6 13H2",
            "M3 21c0-2.1 1.7-3.9 3.8-4",
            "M20.97 5c0 2.1-1.6 3.8-3.5 4",
            "M22 13h-4",
            "M17.2 17c2.1.1 3.8 1.9 3.8 4",
        ],
    )
}

#[component]
pub fn Play(props: IconProps) -> Element {
    stroke(props, &["M6 4v16l14-8z"])
}
