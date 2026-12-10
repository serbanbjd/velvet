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

## Mac App Store

`app-store.yml` builds a separate, sandboxed copy of the release (entitlements in
`velvet/entitlements-mas.plist`), signs it with your **Apple Distribution**
certificate, wraps it in a `.pkg` signed with your **Mac Installer
Distribution** certificate, and uploads it to App Store Connect. It runs on every
`v*` tag from `release.yml`, or by hand from **Actions → Mac App Store → Run
workflow** (untick *upload* to only build and check). The upload lands under
**TestFlight**; submitting a version for review is still done by hand in App
Store Connect.

In the sandboxed build Velvet hides its own update check (the App Store updates
it) and **Install Command Line Tool** (a sandboxed app can't write to
`/usr/local/bin`), and doesn't ship `velvet-cli`.

| Secret | What it is |
| --- | --- |
| `MAS_CERTIFICATE` | Apple Distribution **and** Mac Installer Distribution certificates with their private keys, in one base64 `.p12` |
| `MAS_CERTIFICATE_PASSWORD` | The `.p12` password |
| `MAS_PROVISIONING_PROFILE` | The Mac App Store provisioning profile, base64 |
| `APPLE_TEAM_ID` | As above |
| `APP_STORE_CONNECT_API_KEY`, `_KEY_ID`, `_ISSUER_ID` | As above; without them the build is signed but not uploaded |

### 1. Register the bundle ID

[Identifiers](https://developer.apple.com/account/resources/identifiers/list) →
**+** → **App IDs** → **App** → Description `Velvet`, **Explicit** Bundle ID
`com.serban.velvet` (the `identifier` in `velvet/Dioxus.toml`). No extra
capabilities are needed. **Register**.

### 2. Create the app in App Store Connect

[App Store Connect](https://appstoreconnect.apple.com) → **Apps** → **+** →
**New App** → platform **macOS**, name `Velvet`, primary language, bundle ID
`com.serban.velvet`, SKU `velvet`. The name must be free on the store; if it is
taken, use something like "Velvet API Client" (the app itself stays "Velvet").

### 3. Create the two certificates

Make a new certificate signing request as in *macOS: direct download*, step 2.1
(you can reuse one request for both). Then at
[Certificates](https://developer.apple.com/account/resources/certificates/list)
→ **+**, create and download each of:

- **Apple Distribution**
- **Mac Installer Distribution**

Double-click both `.cer` files so they land in your **login** keychain.

### 4. Export both into one `.p12`

1. Keychain Access → **login** → **My Certificates**. Check that
   **Apple Distribution: …** and **3rd Party Mac Developer Installer: …** (the
   Installer certificate's name in the keychain) each have a private key.
2. Select **both** (⌘-click) → right-click → **Export 2 items…** → `.p12` →
   save as `mas.p12` → set a password.
3. ```bash
   base64 -i mas.p12 | pbcopy    # → MAS_CERTIFICATE
   ```
   and the password → `MAS_CERTIFICATE_PASSWORD`. Delete `mas.p12` afterwards.

### 5. Create the provisioning profile

[Profiles](https://developer.apple.com/account/resources/profiles/list) → **+**
→ **Distribution: Mac App Store Connect** → App ID **com.serban.velvet** →
certificate: the **Apple Distribution** one from step 3 → name
`Velvet Mac App Store` → **Download**.

```bash
base64 -i Velvet_Mac_App_Store.provisionprofile | pbcopy   # → MAS_PROVISIONING_PROFILE
```

When the Apple Distribution certificate expires (yearly), make a new one,
regenerate this profile with it, and update both secrets.

### 6. Run it and submit

Run **Actions → Mac App Store** with the latest tag. When it is green, the build
appears in App Store Connect under **TestFlight** after Apple processes it
(usually 10–30 minutes; you get an email). Fill in the store listing
(screenshots at 1280×800 or larger, description, privacy policy URL, the App
Privacy questionnaire: Velvet collects no data), pick the build under the macOS
version, and **Add for Review**.

Known limits of the sandboxed build, tracked in #158:

- It is Apple silicon only (the App Store accepts that from macOS 11).
- A collection folder or a custom data folder chosen in an open panel is
  reachable until Velvet quits; after a relaunch the sandbox needs a
  security-scoped bookmark to reach it again, which Velvet doesn't save yet.
  Data in the default data folder is not affected.

## Windows

There are two independent things here, and you can do either or both:

- **Signing the download** removes "Unknown publisher" and, once the signature
  has built up reputation, the SmartScreen "Windows protected your PC" screen.
  It needs a code-signing certificate; `build.yml` uses **Azure Artifact
  Signing** (formerly *Trusted Signing*, about $10 a month).
- **The Microsoft Store** needs no certificate of your own if you submit the
  MSIX package that `build.yml` makes: the Store signs it, and Store installs
  never show SmartScreen. Registering as an individual developer is free.

### Who can use Azure Artifact Signing

Public-trust certificates are issued to organizations in the USA, Canada, the
EU and the UK, and to **individual developers in the USA and Canada** only.
If neither fits, the Store route still works, and for the direct download the
alternative is an OV code-signing certificate from a commercial CA (for example
Certum's open-source developer certificate); `build.yml` would then need a
`signtool` step instead of the Azure one.

### Set up Artifact Signing

1. In the [Azure portal](https://portal.azure.com), create a subscription if
   you have none, then search **Artifact Signing accounts** → **Create**. Pick
   a region (its endpoint, e.g. `https://weu.codesigning.azure.net/` for West
   Europe, is on the account's **Overview** page) and the Basic tier.
2. In the account → **Identity validations** → **New** → *Public* → fill in
   your organization (or individual) details and finish the verification
   (Microsoft may ask for documents; it can take days).
3. **Certificate profiles** → **Create** → *Public Trust* → pick the validated
   identity → name it, e.g. `velvet`.
4. Create a login for GitHub: **Microsoft Entra ID** → **App registrations** →
   **New registration** → name `velvet-ci` → **Register**. Note the
   **Application (client) ID** and **Directory (tenant) ID**. Then
   **Certificates & secrets** → **New client secret** → copy the **Value**.
5. Back in the signing account → **Access control (IAM)** → **Add role
   assignment** → role **Artifact Signing Certificate Profile Signer** → member
   `velvet-ci`.
6. Add to GitHub:

| Name | Kind | Value |
| --- | --- | --- |
| `AZURE_TENANT_ID` | secret | Directory (tenant) ID |
| `AZURE_CLIENT_ID` | secret | Application (client) ID |
| `AZURE_CLIENT_SECRET` | secret | The client secret's value (it expires; renew it before then) |
| `AZURE_SIGNING_ENDPOINT` | variable | The account's endpoint URL |
| `AZURE_SIGNING_ACCOUNT` | variable | The signing account's name |
| `AZURE_CERTIFICATE_PROFILE` | variable | The certificate profile's name |

The next release signs `velvet.exe` and the installer. SmartScreen reputation
grows with downloads, so the warning can still appear for the first days after
signing starts.

### Microsoft Store

1. Sign up at [Partner Center](https://partner.microsoft.com/dashboard/registration)
   as an individual (free) or company developer.
2. **Apps and games** → **New product** → **MSIX or PWA app** → reserve the name.
   `Velvet` was taken, so the product is **Velvet API Client** (Store ID
   `9NPV2D4TRZLJ`, https://apps.microsoft.com/detail/9NPV2D4TRZLJ). The two
   `DisplayName`s in `velvet/msix/AppxManifest.xml` must match the reserved name,
   or Partner Center rejects the package.
3. In the product → **Product management** → **Product identity**, copy three
   values into GitHub **variables**:

| Variable | Partner Center field |
| --- | --- |
| `MSSTORE_IDENTITY_NAME` | Package/Identity/Name |
| `MSSTORE_PUBLISHER` | Package/Identity/Publisher (starts with `CN=`) |
| `MSSTORE_PUBLISHER_DISPLAY_NAME` | Package/Properties/PublisherDisplayName |

4. The next tagged release attaches `msstore-Velvet-x86_64.msix` to its GitHub
   release (it is not put on the website, because only the Store can install it).
5. In Partner Center → **Start your submission**: upload that `.msix` under
   **Packages**, fill in pricing (free), properties (category *Developer
   tools*), age rating, and the store listing (description, at least one
   screenshot), then **Submit**. For later versions, create a new submission
   and upload the new `.msix`.

Inside the Store package Velvet hides its own update check and **Install
Command Line Tool**, the same as the Mac App Store build.
