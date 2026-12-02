# Distributing Velvet

How Velvet's release builds get signed, so that they open without Gatekeeper or
SmartScreen warnings, and how they reach the app stores. Everything here runs in
GitHub Actions on a `v*` tag (see the `release` skill). Each signing step looks
for its secrets and **skips with a warning when they are missing**, so a release
still builds before any of this is set up.

Secrets are added in GitHub under **Settings → Secrets and variables → Actions →
New repository secret**. Variables (not secret, such as an ID) go on the
**Variables** tab of the same page.

## macOS: direct download (Developer ID + notarization)

`build.yml` signs `Velvet.app` and the `.dmg` with your **Developer ID
Application** certificate, sends the `.dmg` to Apple's notary service, staples
the ticket, and runs Gatekeeper's own check (`spctl`) on the result.

| Secret | What it is |
| --- | --- |
| `MACOS_CERTIFICATE` | The Developer ID Application certificate and its private key, as a base64 `.p12` |
| `MACOS_CERTIFICATE_PASSWORD` | The password you gave the `.p12` when exporting it |
| `APP_STORE_CONNECT_API_KEY` | The contents of the `AuthKey_XXXXXXXXXX.p8` file (paste the whole file, including the `BEGIN`/`END` lines) |
| `APP_STORE_CONNECT_KEY_ID` | The key's ID, the `XXXXXXXXXX` in the file name |
| `APP_STORE_CONNECT_ISSUER_ID` | The Issuer ID shown above the keys list (a UUID) |
| `APPLE_TEAM_ID` | Your 10-character Team ID |

Notarization uses the App Store Connect API key when it is set. The older
`APPLE_ID` + `APPLE_APP_SPECIFIC_PASSWORD` (+ `APPLE_TEAM_ID`) secrets still
work if the key isn't set; once the key works you can delete those two.

### 1. Find your Team ID

[developer.apple.com/account](https://developer.apple.com/account) → **Membership
details** → **Team ID**. Save it as `APPLE_TEAM_ID`.

### 2. Create the Developer ID Application certificate

Skip this if `MACOS_CERTIFICATE` is already set and releases notarize.

1. On your Mac open **Keychain Access** → menu **Keychain Access → Certificate
   Assistant → Request a Certificate From a Certificate Authority…**. Enter your
   email and name, choose **Saved to disk**, and save the `.certSigningRequest`.
2. Go to [Certificates](https://developer.apple.com/account/resources/certificates/list)
   → **+** → **Developer ID Application** → *Profile type* **G2 Sub-CA** →
   upload the request → **Download**. (Only the Account Holder can create
   Developer ID certificates.)
3. Double-click the downloaded `.cer`. It goes into the **login** keychain,
   next to the private key that step 1 created.

### 3. Export it as a `.p12` and add the secrets

1. In Keychain Access, select the **login** keychain → **My Certificates**.
   Find **Developer ID Application: <your name> (TEAMID)**. Expand it to check
   there is a private key under it; without the key the export is useless.
2. Right-click the certificate (not the key) → **Export…** → format **Personal
   Information Exchange (.p12)** → save as `developer-id.p12` → set a password.
3. In Terminal:
   ```bash
   base64 -i developer-id.p12 | pbcopy
   ```
   Paste into a new secret `MACOS_CERTIFICATE`. Save the password as
   `MACOS_CERTIFICATE_PASSWORD`.
4. Delete `developer-id.p12` from disk afterwards; the original stays in your
   keychain.

### 4. Create the App Store Connect API key

The same key notarizes the download and uploads the Mac App Store build.

1. [App Store Connect](https://appstoreconnect.apple.com) → **Users and Access**
   → **Integrations** → **App Store Connect API** → **Team Keys**. (The first
   time, click **Request Access** and accept.)
2. **Generate API Key** (or **+**). Name it `Velvet CI` and give it the
   **App Manager** role.
3. **Download** the `AuthKey_XXXXXXXXXX.p8`. Apple lets you download it only
   once, so keep it somewhere safe such as a password manager.
4. Add the secrets:
   ```bash
   pbcopy < AuthKey_XXXXXXXXXX.p8   # → APP_STORE_CONNECT_API_KEY
   ```
   `APP_STORE_CONNECT_KEY_ID` is the Key ID column, and
   `APP_STORE_CONNECT_ISSUER_ID` is the **Issuer ID** above the table.

### Checking a build

The release log's *Package (macOS)* step ends with `spctl` printing
`accepted` and `source=Notarized Developer ID`. On a Mac, after downloading:

```bash
spctl --assess --type open --context context:primary-signature -v Velvet-macos-arm64.dmg
xcrun stapler validate Velvet-macos-arm64.dmg
```
