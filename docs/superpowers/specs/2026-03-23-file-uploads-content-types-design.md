# Design Spec: Supporting File Uploads and Various Content Types

## 1. Introduction
Velvet currently supports a single, text-only request body. This design introduces support for `multipart/form-data` (with file uploads), `application/x-www-form-urlencoded`, and `application/octet-stream` (binary) bodies, as well as an improved UI for managing these formats.

## 2. Goals
- Support `multipart/form-data` with both text and file fields.
- Support `application/x-www-form-urlencoded`.
- Support `application/octet-stream` (binary) file uploads.
- Enhance the OpenAPI parser to correctly identify and import these body types.
- Provide a user-friendly UI for selecting body types and managing file attachments.

## 3. Data Model Changes (`src/engine/models.rs`)

We'll replace the existing `Option<String>` in `RequestState` with a more robust `RequestBody` struct and `BodyType` enum.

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

impl Default for RequestBody {
    fn default() -> Self {
        Self {
            body_type: BodyType::None,
            raw_content: String::new(),
            multipart_fields: Vec::new(),
            url_encoded_fields: Vec::new(),
            binary_file_path: String::new(),
        }
    }
}
```

Update `RequestState`:
```rust
pub struct RequestState {
    // ... other fields
    pub body: RequestBody, // Replacing Option<String>
    // ...
}
```

## 4. UI Updates (`src/components/workbench.rs`)

- **Body Tab Redesign**: Use inner tabs to switch between `None`, `Multipart`, `UrlEncoded`, `Raw`, and `Binary`.
- **Multipart Editor**: A list of fields where each row has:
    - Key input.
    - Type toggle (Text/File).
    - Value: either a text input or a "Select File" button.
- **UrlEncoded Editor**: A list of key-value pairs (reusing the existing Params/Headers editor style).
- **Binary Editor**: A single file picker showing the selected path.
- **Raw Editor**: The existing text area for JSON/Text.

## 5. OpenAPI Parser (`src/engine/openapi.rs`)

Update the parser to populate the new `RequestBody` structure:
- **OAS 3.0**: Check `requestBody.content`. If `multipart/form-data` or `application/x-www-form-urlencoded` is present, populate the respective fields in `RequestBody`.
- **Swagger 2.0**: Handle `consumes` and `parameters` where `in: formData`.
- **File Detection**: Infer `is_file: true` for schema properties with `type: string` and `format: binary` or `format: base64`.

## 6. Networking Engine (`src/engine/networking.rs`)

Update `send_request` to build the correct request based on `RequestBody`:
- **Multipart**: Build `reqwest::multipart::Form`. For file fields, read file content from the specified path.
- **UrlEncoded**: Use `request_builder.form(&req.body.url_encoded_fields)`.
- **Binary**: Use `request_builder.body(file_content)` where `file_content` is read from `req.body.binary_file_path`.
- **Raw**: Use `request_builder.body(req.body.raw_content)`.

## 7. Dependencies
- Add `rfd` (Native File Dialogs) for cross-platform file picking in the desktop app.
- Ensure `reqwest` has the `multipart` feature enabled in `Cargo.toml`.

## 8. Verification Strategy
- **Unit Tests**:
    - Test `parse_openapi` with specs containing multipart and url-encoded bodies.
    - Verify `RequestBody` serialization/deserialization.
- **Integration Tests**:
    - Mock `reqwest` calls to ensure the correct body format is sent.
- **Manual Testing**:
    - Import `openapi-example.json` and verify the `/api/upload/avatar` endpoint displays the multipart editor.
    - Test file selection and verify the request is sent with the file attached.
