# Changelog

What changed in each Velvet release. Downloads for every version are on the
[releases page](https://github.com/serbanbjd/velvet/releases).

## 0.9.0

### Before you update

- **Your data moves to a new layout, which older versions can't read.** Each
  workspace now lives in its own file (`workspaces/<id>.json`), and
  `app_data.json` keeps only the app's own settings and the list of
  workspaces. Velvet 0.9.0 converts your existing data the first time it
  saves. If you go back to 0.8.0 or earlier afterwards, it won't find your
  collections. To downgrade, restore a launch backup from the `backups`
  folder in the data folder: backups are still single files that older
  versions can load, though secret values in them are keychain references.
- **Secrets now live in the system keychain.** Bearer tokens, passwords,
  client secrets, API keys and variables marked secret are stored in the
  macOS Keychain, Windows Credential Manager or the Linux Secret Service,
  and the data file only holds references to them. Older versions would
  show those references instead of the values. Without a usable keychain
  (or with `VELVET_KEYCHAIN=off`), values stay in the file as before.

### New

- **Collections as folders of YAML files.** Open a collection folder, or
  save a collection as one, so it can live in git next to your code: one
  file per request, one folder per folder. Velvet picks up changes made on
  disk, never overwrites a folder that changed under it, and lets you pick
  "Keep Velvet's Version" or "Use the Folder's Version" when both sides
  changed. velvet-cli gains `collection open`, `collection link` and
  `collection unlink`.
- **OAuth 2.0 Authorization Code with PKCE.** Get token opens the
  provider's login page in your browser and refreshes the token when it
  expires. Postman PKCE auth imports as this type.
- **API key auth**, sent as a header or a query parameter. Imported from
  Postman and from OpenAPI `apiKey` schemes; velvet-cli has `--api-key`
  and `--api-key-in-query`.
- **Built-in variables** `{{$guid}}`, `{{$uuid}}`, `{{$timestamp}}`,
  `{{$timestampMs}}`, `{{$isoTimestamp}}` and `{{$randomInt}}`, with a fresh
  value on every send.
- **Capture tab:** copy a JSON path from the response body, or a header,
  into a variable after each response, so one request's token or id feeds
  the next.
- **Cookies:** cookies from responses are sent back on later requests, one
  jar per workspace, with a cookie manager in settings. They stay in memory
  until Velvet quits.
- **Network settings:** a proxy with a no-proxy list, extra certificate
  authorities to trust, and per-host client certificates for mutual TLS.
  The CLI uses them too, and send errors now explain TLS and proxy failures.
- **Binary responses** are shown as bytes, with a preview for images.
- **Settings shows where your secrets are kept**, and warns when some came
  from another computer and are empty here.
- **velvet-cli live mode on Windows**, so the CLI can change the open app
  there as it already could on macOS and Linux.
- **velvet-cli ships inside the macOS app.** Velvet > Install Command Line
  Tool… links it into `/usr/local/bin`, so the CLI always matches the app.

### Improved

- Open tabs stay attached to their saved request when you rename or move
  the request or its folder.
- Typing no longer saves the data file on every keystroke, and very large
  history responses are cut when saved, so saving stays fast.
- The window keeps its size on HiDPI screens instead of growing on each
  launch.
- Starting Velvet a second time focuses the running window instead of
  opening a copy that could overwrite its data.

### Fixed

- velvet-cli requests to the open app no longer time out when its window is
  in the background on macOS, and accepted changes are saved.
- Several velvet-cli commands run at the same time while Velvet is closed
  no longer lose each other's changes.
