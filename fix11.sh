#!/bin/bash
python3 -c '
import re
with open("src/main.rs", "r") as f:
    text = f.read()

# I will define simple inline SVG helper functions or just manually use HTML elements as strings for now,
# but since the reference used Material Symbols Outlined from Google Fonts, I will just use those <span> tags.
# They are included in the HTML.

# Let us find all occurrences of lucide_rust::dioxus::... and replace them with span material-symbols-outlined
replacements = {
    "lucide_rust::dioxus::boxes_icon::Boxes { size: 20  }": "span { class: \"material-symbols-outlined\", \"api\" }",
    "lucide_rust::dioxus::folder_open_icon::FolderOpen { size: 18  }": "span { class: \"material-symbols-outlined text-[18px]\", \"folder_open\" }",
    "lucide_rust::dioxus::layers_icon::Layers { size: 18  }": "span { class: \"material-symbols-outlined text-[18px]\", \"layers\" }",
    "lucide_rust::dioxus::history_icon::History { size: 18  }": "span { class: \"material-symbols-outlined text-[18px]\", \"history\" }",
    "lucide_rust::dioxus::check_circle_icon::CheckCircle { size: 14 , class: \"text-blue-500\" }": "span { class: \"material-symbols-outlined text-[14px] text-blue-500\", \"check_circle\" }",
    "lucide_rust::dioxus::plus_icon::Plus { size: 16  }": "span { class: \"material-symbols-outlined text-[16px]\", \"add\" }",
    "lucide_rust::dioxus::chevron_right_icon::ChevronRight { size: 16 , class: \"text-slate-600\" }": "span { class: \"material-symbols-outlined text-[16px] text-slate-600\", \"chevron_right\" }",
    "lucide_rust::dioxus::check_circle_icon::CheckCircle { size: 16  }": "span { class: \"material-symbols-outlined text-[16px]\", \"check_circle\" }",
    "lucide_rust::dioxus::circle_icon::Circle { size: 16  }": "span { class: \"material-symbols-outlined text-[16px]\", \"circle\" }",
    "lucide_rust::dioxus::trash_2_icon::Trash2 { size: 18  }": "span { class: \"material-symbols-outlined text-[18px]\", \"delete\" }",
}

for k, v in replacements.items():
    text = text.replace(k, v)
text = text.replace("evt.data().value()", "evt.value()")

with open("src/main.rs", "w") as f:
    f.write(text)
'
