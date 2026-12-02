---
name: release
description: Use when asked to cut, make, or publish a new Velvet release (e.g. "release 0.7.0", "new version", "publish to website"). Covers version bumps, the pre-commit bundle check, tagging, the GitHub Actions release pipeline, and how the website download links update.
---

# Releasing Velvet

## How the pipeline works

- Pushing a `v*` tag triggers `.github/workflows/release.yml`:
  1. `prepare` creates a **draft** GitHub release with generated notes.
  2. `build` (reusable `build.yml`) builds macOS / Windows / Linux bundles from the tag and attaches them to the draft.
  3. `publish` uploads every `Velvet-*` asset to Cloudflare R2 (`velvet-downloads/<tag>/` and `velvet-downloads/latest/`) and purges the Cloudflare cache for `latest/`.
  4. `app-store` (`app-store.yml`) builds the sandboxed Mac App Store version and uploads it to App Store Connect (TestFlight). Windows tag builds also attach `msstore-Velvet-x86_64.msix` for the Microsoft Store. Signing, notarization and both stores skip with a warning until their secrets exist; see `docs/distribution.md`. Submitting a store version for review is done by hand.
- The app version shown in the settings menu comes from the tag (`velvet/build.rs`), falling back to `velvet/Cargo.toml`.
- The website (`velvet-site`, deployed by Railway from `main` via `Dockerfile`) links to
  `https://downloads.velvetapp.dev/latest/Velvet-*?v={VERSION}`, where `VERSION` is
  `velvet-site/Cargo.toml`'s version. Bumping that version is what changes the download links
  (busting browser/CDN caches). No other site edits are needed.

## Steps

Replace `X.Y.Z` with the new version.

1. Make sure you are on `main`, up to date with `origin/main`, and `git tag` has no `vX.Y.Z` yet.
2. Bump `version` (line 3) to `X.Y.Z` in **both**:
   - `velvet/Cargo.toml`
   - `velvet-site/Cargo.toml`
3. Pre-commit check (required by AGENTS.md), from `velvet/`:
   ```bash
   dx bundle
   ```
   It must finish with `Bundled ... Velvet_X.Y.Z_aarch64.dmg`. This also refreshes `Cargo.lock`.
4. Commit only the version files and lockfile (the tree usually has unrelated untracked files; do not add them):
   ```bash
   git add velvet/Cargo.toml velvet-site/Cargo.toml Cargo.lock
   git commit -m "chore: release vX.Y.Z"
   ```
5. Tag and push:
   ```bash
   git tag vX.Y.Z
   git push origin main vX.Y.Z
   ```
6. Watch the workflow: `gh run list --workflow=release.yml -L 1`, then `gh run watch <id>`.
7. When it succeeds, publish the draft (it stays a draft otherwise):
   ```bash
   gh release edit vX.Y.Z --draft=false --latest
   ```
8. Verify the downloads:
   ```bash
   curl -sI https://downloads.velvetapp.dev/latest/Velvet-macos-arm64.dmg | head -1
   ```
   Also confirm the Railway deploy of `main` finished, and that the site's download hrefs show `?v=X.Y.Z`.

## If something fails

- Build failed after tagging: fix it on `main`, then re-run via **Actions → Release Desktop App → Run workflow**
  with `tag: vX.Y.Z` (this reuses the existing draft release). Don't move a tag that has already been pushed.
