mod app_window;
mod bottom_cta;
mod download;
mod features;
mod footer;
mod hero;
mod logo;
mod nav;
mod showcase;

pub use app_window::AppWindow;
pub use bottom_cta::BottomCta;
pub use download::Download;
pub use features::Features;
pub use footer::Footer;
pub use hero::Hero;
pub use logo::Logo;
pub use nav::Nav;
pub use showcase::Showcase;

/// Where the "View on GitHub" links point.
pub const REPO_URL: &str = "https://github.com/serbanbjd/velvet";
