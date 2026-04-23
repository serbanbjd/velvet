# velvet
A Dioxus app that helps you make HTTP requests.

## Desktop App

The main application runs as a native desktop app.

**Run in development:**
```bash
cd velvet
dx serve
```

**Build for release:**
```bash
cd velvet
dx bundle --release
```

## Website (`velvet-site`)

The landing page / marketing site, built as a Dioxus web app.

**Run in development:**
```bash
cd velvet-site
dx serve
```

**Build for release:**
```bash
cd velvet-site
dx bundle --web --release
```