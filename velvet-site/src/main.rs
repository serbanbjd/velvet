use dioxus::prelude::*;

fn main() {
    dioxus::launch(App);
}

#[component]
fn App() -> Element {
    rsx! {
        Stylesheet { href: asset!("/assets/tailwind.css") }
        div { class: "min-h-screen bg-slate-900 text-slate-100 flex items-center justify-center",
            h1 { class: "text-4xl font-bold", "Velvet" }
        }
    }
}
