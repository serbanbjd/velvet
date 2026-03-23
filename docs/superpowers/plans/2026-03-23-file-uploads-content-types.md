# File Uploads & Content Types Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add support for `multipart/form-data` (with file uploads), `application/x-www-form-urlencoded`, and `application/octet-stream` (binary) request bodies, including an enhanced UI for managing these formats.

**Architecture:** 
1. **Data Model**: Replace `Option<String>` body with a structured `RequestBody` enum and struct.
2. **OpenAPI Parser**: Update to populate `RequestBody` from OAS 3.0 `requestBody` and Swagger 2.0 `formData` parameters.
3. **Networking**: Update `send_request` to build `reqwest` multipart forms and binary bodies, resolving variables in fields and file paths.
4. **UI**: Redesign the "Body" tab in `Workbench` with inner tabs for switching between modes and a specialized editor for multipart fields with text/file toggles.

**Tech Stack:** 
- **Rust/Dioxus**: Frontend UI.
- **reqwest**: HTTP client (with `multipart` feature).
- **rfd**: Native file picker for desktop.
- **serde**: Serialization/deserialization of `RequestBody`.

---

### Task 1: Data Model & Dependencies

**Files:**
- Modify: `Cargo.toml`
- Modify: `src/engine/models.rs`

- [ ] **Step 1: Add dependencies to Cargo.toml**
Add `rfd = "0.15"` and enable `multipart` feature for `reqwest`.

```toml
reqwest = { version = "0.13.2", default-features = false, features = ["json", "rustls", "query", "multipart"] }
rfd = "0.15"
```

- [ ] **Step 2: Update models.rs with RequestBody struct**
Define `BodyType`, `MultipartField`, and `RequestBody`. Update `RequestState`.

```rust
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub enum BodyType {
    #[default]
    None,
    Multipart,
    UrlEncoded,
    Raw,
    Binary,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MultipartField {
    pub key: String,
    pub value: String,
    pub is_file: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RequestBody {
    pub body_type: BodyType,
    pub raw_content: String,
    pub multipart_fields: Vec<MultipartField>,
    pub url_encoded_fields: Vec<(String, String)>,
    pub binary_file_path: String,
}

// ... update RequestState to use RequestBody instead of Option<String>
```

- [ ] **Step 3: Run cargo check to verify types**
Run: `cargo check`
Expected: SUCCESS

- [ ] **Step 4: Commit changes**
```bash
git add Cargo.toml src/engine/models.rs
git commit -m "feat: add RequestBody model and dependencies"
```

### Task 2: OpenAPI Parser Updates

**Files:**
- Modify: `src/engine/openapi.rs`

- [ ] **Step 1: Update OpenAPI parser to handle new RequestBody structure**
Modify `parse_openapi` to detect `multipart/form-data` and `application/x-www-form-urlencoded`.

```rust
// In parse_openapi:
// 1. Detect content type in OAS 3.0 requestBody
// 2. Map schema to MultipartField, detecting files via format: binary
// 3. Handle Swagger 2.0 consumes and formData parameters
```

- [ ] **Step 2: Add a unit test for parsing multipart OpenAPI**
Add a test case in `src/engine/openapi.rs` or a new test file that parses a multipart spec.

- [ ] **Step 3: Run tests**
Run: `cargo test engine::openapi`
Expected: PASS

- [ ] **Step 4: Commit changes**
```bash
git add src/engine/openapi.rs
git commit -m "feat: update OpenAPI parser to support multipart and url-encoded bodies"
```

### Task 3: Networking Engine Enhancements

**Files:**
- Modify: `src/engine/networking.rs`

- [ ] **Step 1: Update send_request to build Multipart/Binary bodies**
Handle `BodyType::Multipart`, `BodyType::Binary`, and `BodyType::UrlEncoded`.

```rust
// In send_request:
match &req.body.body_type {
    BodyType::Multipart => {
        let mut form = reqwest::multipart::Form::new();
        for field in &req.body.multipart_fields {
            // resolve variables in key and value
            if field.is_file {
                let bytes = std::fs::read(&resolved_path)?;
                form = form.part(resolved_key, reqwest::multipart::Part::bytes(bytes).file_name(filename));
            } else {
                form = form.text(resolved_key, resolved_value);
            }
        }
        request_builder = request_builder.multipart(form);
    }
    // ... handle other types
}
```

- [ ] **Step 2: Run cargo check**
Run: `cargo check`
Expected: SUCCESS

- [ ] **Step 3: Commit changes**
```bash
git add src/engine/networking.rs
git commit -m "feat: enhance networking engine to support complex request bodies"
```

### Task 4: UI Redesign in Workbench

**Files:**
- Modify: `src/components/workbench.rs`

- [ ] **Step 1: Implement Body Type selector (Inner Tabs)**
Add sub-tabs: None, Multipart, URL Encoded, Raw, Binary.

- [ ] **Step 2: Implement Multipart Editor with File Picker**
Create a table for multipart fields. Use `rfd::AsyncFileDialog` for file selection.

```rust
// In Workbench:
// For MultipartField where is_file is true:
button {
    onclick: move |_| {
        spawn(async move {
            if let Some(handle) = rfd::AsyncFileDialog::new().pick_file().await {
                let path = handle.path().to_string_lossy().to_string();
                // update state
            }
        });
    },
    "{field.value.as_ref().unwrap_or(\"Select File...\")}"
}
```

- [ ] **Step 3: Implement UrlEncoded and Binary editors**
Re-use parameter editor style for UrlEncoded. Simple file picker for Binary.

- [ ] **Step 4: Commit changes**
```bash
git add src/components/workbench.rs
git commit -m "feat: redesign Body tab UI with multipart and file upload support"
```

### Task 5: Integration & Manual Verification

- [ ] **Step 1: Verify with openapi-example.json**
Import the example spec. Navigate to `/api/upload/avatar`. Verify it uses Multipart mode and identifies the file field.

- [ ] **Step 2: Perform a manual file upload test**
Use a tool like [Webhook.site](https://webhook.site) to verify the multipart request structure and file attachment.

- [ ] **Step 3: Final Commit & Cleanup**
```bash
git commit --allow-empty -m "chore: complete file upload and content type support"
```
