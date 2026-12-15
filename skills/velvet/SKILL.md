---
name: velvet
description: Record and re-run HTTP API calls in Velvet collections with velvet-cli. Use when exploring, testing or documenting an HTTP API so every request you make is saved where people can open it in the Velvet app and run it again.
---

# Velvet: record the APIs you explore

`velvet-cli` reads and writes the same data file as the Velvet desktop app.
Every request you save lands in a collection that a developer can open in
Velvet, inspect, and re-run. Use it instead of ad-hoc `curl` whenever the
call is worth keeping.

## Setup

```bash
velvet-cli --version          # is it installed?
# if not: ask the user to pick Velvet > Install Command Line Tool… in the
# app's menu (macOS), or install it from source:
cargo install --git https://github.com/serbanbjd/velvet velvet-cli
velvet-cli data-path          # which data file is in use
```

You can work while the Velvet app is open. When it is, `velvet-cli` sends
its changes to the app instead of the file, and they show up in the sidebar
right away; `velvet-cli data-path --json` reports `"live": true`. If it
reports `"live": false` while the user has Velvet open, their Velvet is older
than live control: ask them to quit it (or update it) before you write, or
the app will overwrite your changes. Reading (`list`, `show`) is always safe.

Add `--json` to any command for machine-readable output. Errors go to stderr
(or `{"error": ...}` with `--json`) with exit code 1.

## The loop: discover, record, re-run

1. **Look before you add.** `velvet-cli list --json` shows existing
   collections; reuse one rather than creating a near-duplicate.
2. **Put the host and secrets in an environment**, never in the request:
   ```bash
   velvet-cli env create "Stripe test"
   velvet-cli env set "Stripe test" base_url https://api.stripe.com
   velvet-cli env set "Stripe test" api_key "$STRIPE_KEY" --secret
   velvet-cli env use "Stripe test"
   ```
   Values that belong to one API rather than one environment (a base URL
   that differs between collections, a default version) can live on the
   collection instead: `velvet-cli collection set Stripe base_url
   https://api.stripe.com`. When both define a name, the environment wins.
3. **Try a request and record it in one step** with `send --save-as`:
   ```bash
   velvet-cli send --url '{{base_url}}/v1/customers' -q limit=3 \
     --bearer '{{api_key}}' \
     --save-as 'Stripe/Customers/List customers' --save-response
   ```
   Missing folders are created. `--save-response` stores the response with
   the request as an example; leave it off when the response holds personal
   data or secrets.
4. **Re-run anything saved** by its path:
   ```bash
   velvet-cli run 'Stripe/Customers/List customers'
   velvet-cli run 'Stripe/Customers/Get customer' --path-param id=cus_123
   velvet-cli run 'Stripe/Customers/List customers' --env "Stripe live" -q limit=10
   ```
   The method and final URL are printed first (to stderr, or as `method`
   and `url` with `--json`), so you can see exactly what was sent. Secret
   variables in it show as `***`. `--fail`
   exits with code 2 on a 4xx/5xx status or a failed script test, handy in scripts.
   `run` and `send` work like Send in the app: the request's captures store
   values (a login can save `{{token}}` for the next request) and its Rhai
   scripts and tests run, with results on stderr (or in `--json`). Captured
   values are never printed, only whether each capture worked.
5. **If the API publishes a spec, import it** instead of typing requests:
   `velvet-cli import https://example.com/openapi.json` (OpenAPI 2/3,
   Postman, Insomnia and Bruno JSON files or URLs, or a Bruno collection
   folder: `velvet-cli import ./my-bruno-collection`). OpenAPI operations land in one
   folder per tag, and the spec's bearer or basic security becomes the
   collection's auth with a `{{token}}` (or `{{username}}`/`{{password}}`)
   placeholder: set it in an environment. Check `collection show <name>`
   afterwards; specs often leave `security` off operations that need it,
   which `request auth <path> --inherit` fixes.
6. **Auth lives on the collection.** Requests inherit it unless they set
   their own, so log in once and store the token:
   ```bash
   velvet-cli collection auth Stripe --bearer '{{token}}'
   velvet-cli env set "Stripe test" token "$TOKEN" --secret
   ```

## Command reference

| Command | What it does |
|---|---|
| `list [Collection/Folder]` | Collection tree |
| `show <path> [--reveal]` | A saved request as JSON (auth token, password, API key and client secret as `***` unless `--reveal`) |
| `collection create <name>` / `folder create <path>` | Make folders (parents included) |
| `collection show / set / unset <name> ...` | Collection variables and auth |
| `collection auth <name> --bearer T / --basic u:p / --api-key name=v [--api-key-in-query] / --none` | Auth its requests inherit |
| `collection open <dir>` | Add a collection kept as a folder of YAML files (e.g. in a git repo) |
| `collection link <name> <dir>` / `collection unlink <name>` | Keep a collection in a folder of YAML files from now on, or stop (these and `open` need the app closed; in the app use its sidebar) |
| `request auth <path> --inherit / --bearer T / --basic u:p / --api-key name=v [--api-key-in-query] / --none` | One request's auth |
| `request add <path> --url ... [--force]` | Save without sending |
| `send --url ... [--save-as <path>] [--force]` | Send now, optionally save |
| `run <path> [-q k=v] [--path-param k=v]` | Send a saved request |
| `run-collection <Collection[/Folder]> [--iterations N] [--delay MS] [--bail] [--junit FILE]` | Send every request in order (captures feed later requests); exits 2 if any fails |
| `remove <path> [--recursive]` | Delete a request or folder |
| `env list / show / create / set / unset / use` | Environments and variables |
| `globals show / set / unset` | The workspace's global variables, which every request can use (anything else of the same name wins) |
| `import <file-or-url> [--name]` | Import a spec as a new collection |
| `import --curl '<curl command>' --name <path> [--force]` | Save a curl command (from docs or browser dev tools) as a request; `-` reads it from stdin |
| `code <path> [--as curl\|fetch\|python\|rust] [--env NAME] [--var k=v] [--reveal]` | Print a saved request as code, with variables filled in (secret ones and auth secrets as `***` unless `--reveal`) |
| `export <Collection[/Folder]> [-o FILE]` | Write a collection or folder as a Postman Collection v2.1 file (secret variables left empty) |

Request flags (for `send` and `request add`): `-X METHOD`, `--url`,
`-H 'Name: value'`, `-q key=value`, `--path-param name=value`, one body of
`--json-body`, `--body`, `--body-file`, `--form key=value` or
`--multipart key=value` / `key=@file`, and `--bearer TOKEN`,
`--basic user:pass`, `--api-key name=value` (a header; add
`--api-key-in-query` to send it as a query parameter) or `--no-auth` (by
default a request uses its collection's auth).

Send flags (for `send` and `run`): `--env NAME`, `--var key=value`,
`--save-response`, `--fail`, `--timeout SECONDS` (how long to wait for a
connection or for more data; default the app's Network setting, 30 s; `0`
waits forever). Global flags: `--json`, `--workspace NAME`,
`--data-file PATH` (or `VELVET_DATA_FILE`). A data file not named
`app_data.json` keeps its workspaces in `<name>.workspaces/` beside it, so a
copy of `app_data.json` is safe to experiment on: it starts from the real data
and its first save writes its own folder.

## Conventions

- Paths are `Collection/Folder/.../Request name`. One collection per API,
  one folder per resource, and request names that say what the call does
  ("Create customer", not "POST 2").
- Use `{{base_url}}` and other `{{variables}}` in URLs, headers, auth and
  bodies so the same request works against every environment. URL tokens
  like `/users/{id}` are path parameters, set with `--path-param`.
- Ask before sending requests that change or delete real data, and prefer a
  test or staging environment while exploring.
- Requests resolve variables in this order, later winning: the
  collection's variables, the environment (`--env` or the active one),
  then `--var`. An unsaved `send` (no `--save-as`) sees no collection.
- Undefined variables fail the request with their names listed; set them
  with `env set` or pass `--var` rather than hard-coding values.
