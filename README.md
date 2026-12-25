# Velvet

A fast, open-source API client (in the spirit of Postman, Insomnia and Bruno),
written in Rust with [Dioxus](https://dioxuslabs.com). Download it from
[http-velvet.dev](https://http-velvet.dev).

New to Velvet? [Learn Velvet](https://shtenko.com/series/learn-velvet-a-tour-of-the-api-client-9c1c88e8) is a series of short, narrated
explainers about its features.

Found a bug or have an idea? [Open an issue](https://github.com/serbanbjd/velvet/issues/new/choose).
Want to help? See [CONTRIBUTING.md](CONTRIBUTING.md).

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

The CLI works while the app is open: the app listens on a local socket
(a loopback port with a private token on Windows) and applies the CLI's
changes to what it has in memory, so they appear right away.
[`skills/velvet/SKILL.md`](skills/velvet/SKILL.md) is
a skill you can give coding agents (copy it into `.claude/skills/` or your
agent's skills folder) that teaches them this workflow.

## Website (`velvet-site`)

The landing page / marketing site. It is written with Dioxus components but
pre-rendered to plain HTML at build time (Dioxus SSR), so it ships no WASM or
JavaScript: the content is in the page the browser and search engines receive.

**Build and preview:**
```bash
cargo run -p velvet-site -- velvet-site/dist
python3 -m http.server -d velvet-site/dist 8080
```

After changing classes in `velvet-site/src`, regenerate the stylesheet
(`npm ci` once first):
```bash
cd velvet-site
./node_modules/.bin/tailwindcss -i tailwind.css -o assets/tailwind.css
```

Railway deploys it from `main` with the root `Dockerfile` (which regenerates the
stylesheet, renders the page and serves it with nginx).


## Release Builds

To create release builds for both the desktop app and the website, run the following commands from the root of the project:

```bash
git tag vx.y.z && git push origin vx.y.z
```

for example 
```bash
git tag v0.4.12 && git push origin v0.4.12
```

## License

Velvet is licensed under either of [Apache License 2.0](LICENSE-APACHE) or
[MIT license](LICENSE-MIT), at your option.
