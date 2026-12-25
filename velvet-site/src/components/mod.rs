mod app_window;
mod bottom_cta;
mod contact;
mod download;
mod features;
mod footer;
mod hero;
mod learn;
mod logo;
mod nav;
mod privacy;
mod showcase;

pub use app_window::AppWindow;
pub use bottom_cta::BottomCta;
pub use contact::Contact;
pub use download::Download;
pub use features::Features;
pub use footer::Footer;
pub use hero::Hero;
pub use learn::Learn;
pub use logo::Logo;
pub use nav::Nav;
pub use privacy::{Privacy, PRIVACY_UPDATED};
pub use showcase::Showcase;

/// Where the "View on GitHub" links point.
pub const REPO_URL: &str = "https://github.com/serbanbjd/velvet";

/// Where "Contact us" emails go. Forwarded by Cloudflare Email Routing.
pub const CONTACT_EMAIL: &str = "contact@velvetapp.dev";
