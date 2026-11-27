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

## Command line (`velvet-cli`)

`velvet-cli` records and re-runs requests in the same collections the
desktop app uses, so LLM agents and scripts can save the APIs they explore
and anyone can open them in Velvet later. Every command takes `--json`.

```bash
# macOS: the app ships it; pick Velvet > Install Command Line Tool… once.
# Elsewhere, or to build from source:
cargo install --path velvet-cli
velvet-cli env create Local && velvet-cli env set Local base_url https://httpbin.org && velvet-cli env use Local
velvet-cli send --url '{{base_url}}/get' --save-as 'httpbin/Get' --save-response
velvet-cli run 'httpbin/Get'
velvet-cli list
```

The CLI works while the app is open: the app listens on a local socket and
applies the CLI's changes to what it has in memory, so they appear right
away (macOS and Linux; on Windows, quit the app before writing).
[`skills/velvet/SKILL.md`](skills/velvet/SKILL.md) is
a skill you can give coding agents (copy it into `.claude/skills/` or your
agent's skills folder) that teaches them this workflow.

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