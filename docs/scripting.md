# Scripts

A request can run a script **before it is sent** (pre-request) and one **after the
response arrives** (post-response). A collection can have both too; they run for every
request saved in it, before the request's own script.

Scripts are written in [Rhai](https://rhai.rs/book/), a small scripting language that
looks like a mix of Rust and JavaScript:

```rust
// Pre-request: sign the request
let now = unix_time();
req.set_header("X-Timestamp", now);
req.set_header("X-Signature", hmac_sha256(env.get("api_secret"), `${req.method} ${req.url} ${now}`));
```

```rust
// Post-response: check it and keep the token for the next request
let body = res.json();
test("status is 200", res.status == 200);
test("returns a token", || assert(body.token != (), "no token in the body"));
env.set("token", body.token);
```

Scripts are saved with the request (and in `collection.yaml` / `<request>.yaml` for a
collection kept as a folder), so they are shared and versioned like the rest of the
request.

## The request: `req`

| Script                     | What it does                                                          |
|----------------------------|-----------------------------------------------------------------------|
| `req.name`                 | The request's name.                                                   |
| `req.method`               | `"GET"`, `"POST"`, ... Assign to change it.                           |
| `req.url`                  | The URL, with `{{variables}}` not yet replaced. Assign to change it; its query becomes the params. |
| `req.body`                 | The raw body text. Assign a string, or a map/array to send it as JSON. A form URL-encoded body reads as `a=1&b=2`; assign that text or a map to set its fields. Multipart and file bodies read as `""` and can't be assigned (the script fails). |
| `req.json()`               | The body parsed as JSON.                                              |
| `req.headers`              | All headers as a map (lower-case names).                              |
| `req.header(name)`         | One header's value (any case), or `()` when there is none.            |
| `req.set_header(name, v)`  | Sets a header, replacing one with the same name.                      |
| `req.remove_header(name)`  | Removes a header.                                                     |
| `req.param(name)`          | A query parameter's value, or `()`.                                   |
| `req.set_param(name, v)`   | Sets a query parameter.                                               |
| `req.remove_param(name)`   | Removes a query parameter.                                            |

Changes apply to what is sent this time; the saved request is not changed. After the
response, `req` can still be read but not changed.

## The response: `res` (post-response only)

| Script               | What it is                                              |
|----------------------|---------------------------------------------------------|
| `res.status`         | The status code, e.g. `200`.                            |
| `res.status_text`    | e.g. `"OK"`.                                            |
| `res.time`           | How long it took, in milliseconds.                      |
| `res.size`           | The size in bytes.                                      |
| `res.content_type`   | The `Content-Type` header.                              |
| `res.body`           | The body as text.                                       |
| `res.json()`         | The body parsed as JSON (objects become maps).          |
| `res.headers`        | All headers as a map (lower-case names).                |
| `res.header(name)`   | One header's value (any case), or `()`.                 |

## Variables: `env`, `collection`, `vars`

| Script                    | What it does                                                    |
|---------------------------|-----------------------------------------------------------------|
| `env.get(name)`           | A variable of the active environment, or `()`.                  |
| `env.set(name, value)`    | Sets its current value (adds the variable if it is new).        |
| `env.unset(name)`         | Clears its current value, so the initial value is used again. The variable itself is kept.   |
| `env.has(name)`           | Whether it is defined.                                          |
| `collection.…`            | The same for the variables of the request's collection.         |
| `vars.get(name)`          | The value `{{name}}` would use: environment first, then the nearest folder, then the collection. |
| `vars.set(name, value)`   | Sets it where it is defined; a new one goes to the environment, or the collection when no environment is active. |
| `vars.resolve(text)`      | Replaces the `{{variables}}` in `text`.                         |

Numbers and booleans are stored as text, maps and arrays as JSON. A value containing
`{{` is refused: variable values are themselves resolved, so a value copied from a
response could otherwise pull your other variables, secrets included, into a later
request.

## Tests

| Script                     | What it does                                                           |
|----------------------------|------------------------------------------------------------------------|
| `test(name, condition)`    | A test that passes when `condition` is true.                           |
| `test(name, \|\| { ... })` | A test that passes when the block runs without an error.               |
| `assert(condition)`        | Fails the test (or the script) when `condition` is false.              |
| `assert(condition, msg)`   | The same, with your message.                                           |
| `assert_eq(actual, expected)` / `assert_ne(a, b)` | Compares two values.                            |
| `throw "message"`          | Fails with your message.                                               |

Results appear in the response pane's **Tests** tab, with anything the script `print`ed.

## Helpers

`parse_json(text)`, `to_json(value)`, `sha256(text)` and `hmac_sha256(key, text)` (hex),
`base64_encode(text)`, `base64_decode(text)`, `uuid()`, `unix_time()` (seconds),
`unix_time_ms()`, plus everything in Rhai's standard library (string, math, array and map
functions).

## Limits

Scripts can't read files, use the network or start programs. `eval` and `import` are
off. A script may run at most 5,000,000 operations and 3 seconds, and the scripts of one
send keep at most 10,000 printed lines or 1 MiB of them (a longer line is cut at 64 KiB);
past that, one line says the rest of the output was dropped. A pre-request script
that fails stops the request from being sent, and the error is shown instead of a
response.

## Coming from Postman or Bruno

Postman scripts use a `pm` object and Bruno scripts use `bru`, `req` and `res` (both in
JavaScript). The common calls map directly:

| Postman                                    | Bruno                              | Velvet                               |
|--------------------------------------------|------------------------------------|--------------------------------------|
| `pm.environment.get/set/unset(k, v)`       | `bru.getEnvVar/setEnvVar(k, v)`    | `env.get/set/unset(k, v)`            |
| `pm.collectionVariables.get/set(k, v)`     | `bru.getCollectionVar(k)`          | `collection.get/set(k, v)`           |
| `pm.variables.get/set(k, v)`               | `bru.getVar/setVar(k, v)`          | `vars.get/set(k, v)`                 |
| `pm.variables.replaceIn(s)`                | `bru.interpolate(s)`               | `vars.resolve(s)`                    |
| `pm.request.headers.upsert({key, value})`  | `req.setHeader(k, v)`              | `req.set_header(k, v)`               |
| `pm.request.url` / `pm.request.method`     | `req.getUrl()` / `req.getMethod()` | `req.url` / `req.method`             |
| `pm.response.code`                         | `res.getStatus()` / `res.status`   | `res.status`                         |
| `pm.response.json()`                       | `res.getBody()` / `res.body`       | `res.json()`                         |
| `pm.response.headers.get(k)`               | `res.getHeader(k)`                 | `res.header(k)`                      |
| `pm.response.responseTime`                 | `res.getResponseTime()`            | `res.time`                           |
| `pm.test(name, fn)`                        | `test(name, fn)`                   | `test(name, \|\| { ... })`           |
| `pm.expect(a).to.eql(b)`                   | `expect(a).to.eql(b)`              | `assert_eq(a, b)`                    |
| `console.log(x)`                           | `console.log(x)`                   | `print(x)`                           |
| `CryptoJS.HmacSHA256(msg, key)`            | (crypto-js)                        | `hmac_sha256(key, msg)`              |

Importing Postman or Bruno collections does not translate their scripts yet.
