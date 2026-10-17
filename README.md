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


## Release Builds

To create release builds for both the desktop app and the website, run the following commands from the root of the project:

```bash
git tag vx.y.z && git push origin vx.y.z
```

for example 
```bash
git tag v0.4.12 && git push origin v0.4.12
```