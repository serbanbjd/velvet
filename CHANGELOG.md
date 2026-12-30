# Changelog

What changed in each Velvet release. Downloads for every version are on the
[releases page](https://github.com/serbanbjd/velvet/releases).

## 0.12.5

### Security

- In 0.12.4, opening a saved request that has its own token, password, client
  secret or API key also wrote that value in plain text to Velvet's data
  folder, even with "Secrets in your keychain" on. It is now kept in the
  keychain like the rest, and 0.12.5 cleans the workspace files when it saves.
  The copies in the `backups` folder are not cleaned, and the first launch of
  0.12.5 can add one more. After opening 0.12.5 once, delete the files in
  `backups` (settings menu, Data folder, Open), or replace the tokens. If
  your data folder is synced or shared, replace the tokens.
- Opening another data folder ("Use the data there") whose network settings
  can't be applied, such as a certificate file that isn't on this computer,
  no longer sends requests with the previous folder's settings, which could
  go around the proxy. Nothing is sent, and a banner says why, until the
  settings are fixed.

## 0.12.4

### Fixed

- A URL typed or pasted with percent-escapes in its query, such as
  `?q=a%20b` or `?filter%5Bstatus%5D=active`, is sent as written instead of
  encoded a second time (`a%2520b`). The Params table now always shows the
  decoded text (`a b`), and a `%` or `+` typed there is sent as that
  character. Saved requests that hold the old form are repaired when sent or
  opened. `velvet-cli request add --url` and `send --url` follow the same
  rule.
- On the Environments page, clicking another environment now shows that
  environment's variables. Before, the table stayed on the previous
  environment while the header changed, so edits went to the wrong one. A
  secret you revealed is hidden again when the page moves to another
  environment or folder, including after Delete and Duplicate.
- If the Network settings can't be applied when Velvet starts (a certificate
  file that was moved or isn't on this computer, a proxy URL that doesn't
  parse), Velvet no longer falls back to sending everything directly,
  around the proxy you configured. Requests, OAuth token requests, the
  runner, WebSockets and the update check are refused with the reason, and
  a banner with a shortcut to Network settings says so until it is fixed.
- Quitting or closing Velvet right after an edit no longer loses that edit.
  Changes used to be written half a second after the last one, and nothing
  was written on the way out; now anything not yet saved, the window's
  position included, is saved before Velvet exits.
- A collection's or folder's Variables, Auth & headers, Scripts or Docs
  page, and the Runner, stay on the folder they were opened for when
  another collection is deleted, duplicated or moved in the sidebar, or
  changed by velvet-cli. Before, the page could jump to a neighbouring
  collection and save your edits (tokens included) there. If the folder
  itself is deleted, the page closes.
- An open tab no longer keeps an old copy of a request that was changed by
  velvet-cli or in its collection folder (a `git pull`, for example). A tab
  you haven't edited shows the new version right away. A tab you have
  edited keeps your text and asks whether to load the new version or keep
  yours; until you choose, Save doesn't overwrite the newer one.

### Changed

- Velvet is open source, under MIT or Apache-2.0. The **Report a bug** item
  in the gear menu now opens the public issue tracker, with bug report and
  feature request forms.
- **Report a bug** now opens the issue form with your Velvet version, your
  system and the last lines of Velvet's new local error log filled in, for
  you to check and edit before submitting. Crashes, failed saves and
  collection folders that can't be read or written are written to
  `velvet.log` in Velvet's data folder (**Show error log** in the gear
  menu). Nothing is sent anywhere automatically.

## 0.12.3

### Fixed

- Velvet no longer opens off screen, showing only a taskbar button, after it
  was closed while minimized on Windows. A saved window position that isn't
  on a connected monitor is ignored, which also repairs installs that already
  have one.

## 0.12.2

### Fixed

- A query parameter value with `&` or `#` in it (typed in the params table,
  set by a script or passed to `velvet-cli --query`) no longer sends an
  extra, made-up parameter.
- Scripts: `req.body` reads and sets the fields of a form URL-encoded body;
  on a multipart or file body, assigning it fails with a clear error instead
  of being silently ignored.
- Scripts: `print` output is capped (10,000 lines or 1 MiB per send, lines
  cut at 64 KiB), so a script printing in a loop can't freeze Velvet.
- `velvet-cli code` and `velvet-cli show` mask auth tokens, passwords, API
  keys and client secrets unless `--reveal` is given.
- `velvet-cli --data-file` with a copy of `app_data.json` no longer edits the
  real data: a data file with another name keeps its workspaces in
  `<name>.workspaces/`.
- A failure while packaging for the Microsoft Store no longer stops a
  release's website downloads from updating.

## 0.12.1

### Improved

- **Velvet is on its way to the Microsoft Store**, as "Velvet API Client".
  Installs from the Store are signed by Microsoft, so Windows no longer
  shows a SmartScreen warning. The Store version updates itself through the
  Store, so it hides Velvet's own update check.
- **A privacy policy** at [http-velvet.dev/privacy](https://http-velvet.dev/privacy/).
  In short: no accounts, no telemetry, and requests go only where you send them.
- The website is now pre-rendered HTML (no WebAssembly), so it loads faster
  and search engines can read it.

## 0.12.0

### New

- **WebSocket requests.** Pick **WS** in the method menu (or the plug button
  next to New Request), press Connect, and send messages from the Message
  tab; the response pane lists every message sent and received, newest
  first, with JSON pretty-printed. The handshake uses the request's params,
  headers, auth, variables and the network settings like any request.
  Messages can be saved with the request. See
  [docs/websockets.md](docs/websockets.md).

### Improved

- **Easier install on macOS.** The .dmg now opens with an Applications
  shortcut next to Velvet, so you install it by dragging one onto the
  other.
- **Getting ready for the app stores.** Release builds can now be signed
  and uploaded to the Mac App Store (sandboxed build) and packaged as an
  MSIX for the Microsoft Store, and Windows builds can be signed so
  SmartScreen stops warning about them. Each step switches on once its
  signing secrets are set up (see
  [docs/distribution.md](docs/distribution.md)); store builds hide the
  update check and the CLI installer, since the store handles updates.
  macOS notarization can now use an App Store Connect API key.

## 0.11.0

### New

- **Response headers, cookies and timing.** The response pane has tabs
  for the body, every response header, the cookies the response set, and
  a timing breakdown (waiting for the server vs downloading the body),
  with the HTTP version.
- **Paste a curl command** into the URL bar to fill in the whole request:
  method, URL, headers, body and auth. velvet-cli has
  `import --curl '<command>' --name <path>`.
- **Copy as code.** The code button next to Save copies the request as
  cURL, JavaScript `fetch`, Python `requests` or Rust `reqwest`, with its
  auth and variables filled in. velvet-cli has `code <path> --as <language>`,
  which shows secret variables as `***` unless you add `--reveal`.
- **Collection runner.** "Run…" in a collection's or folder's menu sends
  every request in it in order, like pressing Send on each, so a login
  request's capture feeds the requests after it. Set iterations, a delay,
  and whether to stop at the first failure; each request shows its status,
  time, tests and why it failed. velvet-cli has
  `run-collection <path> [--iterations] [--delay] [--bail] [--junit FILE]`,
  which exits 2 when a request fails.
- **Save a response body to a file**, including images and other binary
  responses.
- **Turn rows on and off.** Params, headers and form fields each have a
  checkbox and a description. A row that is off stays in the table but
  isn't sent, so you can keep a debug header around without deleting it.
  Postman, Insomnia and Bruno imports keep their turned-off rows, and
  collection files save them with `enabled: false`.
- **Folder settings.** Every folder, not just the collection, can have
  its own variables, auth, scripts and default headers (folder menu →
  Variables, Auth & headers, Scripts). A request uses the nearest folder's
  auth when it inherits, sees its folders' variables (the nearer folder
  wins, and the active environment wins over all), runs the collection's
  and each folder's scripts before its own, and is sent with its folders'
  headers unless it sets the same header itself. Collections can have
  default headers too. Postman folder auth and Insomnia folder auth,
  variables and headers are imported.
- **Docs.** Requests have a Docs tab and collections and folders a Docs
  page (folder menu → Docs) for notes in Markdown, shown rendered with
  tables, code blocks and links. Descriptions from Postman, Insomnia,
  OpenAPI and Bruno imports come in as docs, and collection files keep
  them.
- **Export to Postman.** Export a collection or folder as a Postman
  Collection v2.1 file (folder menu → Export to Postman…, or
  `velvet-cli export`), to share with people on Postman, Insomnia, Bruno
  or Hoppscotch. Requests, folders, docs, auth, variables and turned-off
  rows go along; folder headers are copied onto the requests, and secret
  variables are left empty. Postman imports now also read `:id` path
  variables and folder variables.
- **Request settings.** A new Settings tab per request sets its own
  timeout, whether to follow redirects, whether to check TLS certificates
  (off for local self-signed servers) and HTTP/1.1 only. They're saved
  with the request, apply in velvet-cli too, and come in from and go out
  to Postman (`followRedirects`, `strictSSL`).
- **HEAD and OPTIONS** requests, from the app, curl import (`-I`), Copy
  as (`curl --head`), scripts and every importer.
- **Keyboard shortcuts.** Cmd/Ctrl+Enter sends, Cmd/Ctrl+T opens a new
  request, Cmd/Ctrl+L jumps to the URL, alongside Cmd/Ctrl+S to save and
  Cmd/Ctrl+W to close a tab (all in the Request and Window menus).
- **Update check.** At launch Velvet asks GitHub for the latest release
  and, when there's a newer one, says so at the top of the gear menu (with
  a dot on the gear). Turn it off with "Check for updates when Velvet
  starts" at the bottom of that menu.
- **Global variables and `.env` files.** Environments → Globals holds
  variables every request in the workspace can use (a collection's,
  folder's or environment's variable of the same name wins); velvet-cli
  has `globals show / set / unset`. A collection kept as a folder of files
  can have a `.env` file beside it, used as `{{process.env.NAME}}` like in
  Bruno; Velvet adds it to the folder's `.gitignore` so it stays on your
  computer.
- **GraphQL bodies.** Pick GraphQL on the Body tab to write a query and its
  variables side by side; Velvet sends them as JSON. Load schema asks the
  server for its queries and mutations, and clicking one types it into the
  query. Postman, Insomnia and Bruno GraphQL requests import as GraphQL, and
  Export to Postman keeps them.
- **Drag and drop in the sidebar.** Drag a request or folder to reorder
  it, drop it on a folder to move it inside, or drag collections into a
  new order. Open tabs follow the request.

### Improved

- **velvet-cli runs captures and scripts.** `run` and `send` now apply the
  request's captures and run its pre-request and post-response scripts,
  the same way the app does, and save the variables they change. Breaking
  for scripts in CI: with `--fail`, a failed `test()` or a script error
  now also exits 2, and `--json` output gains `tests`, `script_errors`,
  `logs` and `captures`.
- **HTTP/2 and compression.** Velvet now offers HTTP/2 to HTTPS servers
  (the Timing tab shows which version was used) and accepts gzip, Brotli,
  zstd and deflate responses, which it decompresses for you.
- Collection files and OpenAPI YAML are read and written with
  `serde_norway`, a maintained fork of the archived `serde_yaml`. The file
  format is unchanged.
- **Large responses no longer freeze the window.** Formatting is done once
  per response instead of on every keystroke, and bodies over 256 KB show
  their start with "Show all" and "Save to file".

## 0.10.0

### New

- **Request scripts in [Rhai](https://rhai.rs).** Each request has a
  Scripts tab with a "Before sending" and an "After the response" script,
  and each collection has a Scripts page (collection menu → Scripts) whose
  scripts run before the request's own. Scripts can change the request,
  read the response, set environment, collection and request variables,
  and sign requests with `sha256`, `hmac_sha256`, base64 and `uuid`.
  `test()` and `assert` results, script errors and `print` output show in
  a new **Tests** view in the response pane. Scripts run sandboxed, with
  limits on time and work. See `docs/scripting.md` for the API and how it
  maps to Postman's `pm.*` and Bruno's `bru.*`. velvet-cli doesn't run
  scripts yet.
- **Bruno import.** Import a Bruno JSON export, or pick a Bruno collection
  folder (the one with `bruno.json`) to read its `.bru` files, folders and
  environments. Works from the import dialog and from
  `velvet-cli import <folder-or-file>`. Secret Bruno variables come in
  empty, since Bruno keeps their values on the machine where they were
  set. Bruno scripts and tests are not translated yet.
- **Cancel a running request.** While a request runs, Send turns into
  Cancel.
- **Request timeout** in network settings, 30 seconds by default (0 waits
  forever). It applies to connecting and to each wait for more data, so a
  silent server fails but a slow download that keeps arriving finishes.
  velvet-cli has `--timeout SECONDS`.

### Improved

- **A quieter, more polished look.** The accent color is kept for the main
  actions, active states use tints, method colors follow the usual scheme
  (GET green, POST amber, PUT blue, PATCH purple, DELETE red), and buttons
  and links show a keyboard focus ring. Response bodies have line numbers,
  the response header says "Not sent yet" or "Waiting for the server…",
  and empty panes and variable tables explain what to do next.
- **History keeps every request**, including errors and 4xx/5xx responses,
  shows each entry's status and when it was sent, keeps 100 entries (was
  50), and has a Clear history button.
- **Response search** ignores case, works in Raw as well as Pretty, shows
  "2 of 7", and Enter / Shift+Enter move between matches. JSON coloring
  handles escaped quotes, negative and exponent numbers, and array values.
- Requests send a `Velvet/<version>` User-Agent unless they set their own.
- The response time now includes reading the body.
- Collection tree menus close when you click outside them.

### Fixed

- Opening Environments or a collection's settings while a request was
  running dropped the request and left the tab loading forever. Requests
  now keep running across views.
- Searching the response for words like `span` or `class` matched the
  highlighting markup and broke the view.
- A response whose body was cut off showed the status with an empty body;
  it now reports that the body could not be read.
- `velvet-cli send --save-as` said "Saved" but dropped the request when the
  response wasn't 2xx.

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
