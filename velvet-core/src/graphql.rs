//! GraphQL schema introspection: the query that asks a server for its
//! schema, and a summary of the answer (the root query and mutation fields
//! with their arguments and types) for the body editor's schema list.

use serde_json::Value;

/// Asks for the root operation types and, for every type, its fields and
/// their arguments. Type references are followed four levels deep, which
/// covers wrappers like `[Item!]!`.
pub const INTROSPECTION_QUERY: &str = "query IntrospectionQuery {
  __schema {
    queryType { name }
    mutationType { name }
    subscriptionType { name }
    types {
      name
      kind
      fields {
        name
        description
        args { name type { ...TypeRef } }
        type { ...TypeRef }
      }
    }
  }
}

fragment TypeRef on __Type {
  kind
  name
  ofType { kind name ofType { kind name ofType { kind name } } }
}";

/// One field of a root type, written the way GraphQL shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct SchemaField {
    pub name: String,
    /// `(name, type)` per argument, like `("id", "ID!")`.
    pub args: Vec<(String, String)>,
    /// The result type, like `[User!]!`.
    pub ty: String,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Schema {
    pub queries: Vec<SchemaField>,
    pub mutations: Vec<SchemaField>,
    pub subscriptions: Vec<SchemaField>,
}

impl Schema {
    /// Reads an introspection response body (`{"data": {"__schema": ...}}`).
    /// A response with `errors` and no schema gives those errors' messages.
    pub fn from_response(body: &str) -> Result<Schema, String> {
        let json: Value = serde_json::from_str(body)
            .map_err(|_| "The server's answer isn't JSON, so it isn't a GraphQL schema.")?;
        let schema = &json["data"]["__schema"];
        if !schema.is_object() {
            let errors = error_messages(&json);
            return Err(if errors.is_empty() {
                "The server didn't send a schema. It may have introspection turned off.".into()
            } else {
                errors.join("\n")
            });
        }
        let fields_of = |root: &Value| -> Vec<SchemaField> {
            let Some(name) = root["name"].as_str() else {
                return Vec::new();
            };
            let Some(ty) = schema["types"]
                .as_array()
                .and_then(|types| types.iter().find(|t| t["name"] == name))
            else {
                return Vec::new();
            };
            ty["fields"]
                .as_array()
                .map(|fields| {
                    fields
                        .iter()
                        .map(|f| SchemaField {
                            name: f["name"].as_str().unwrap_or("").to_string(),
                            args: f["args"]
                                .as_array()
                                .map(|args| {
                                    args.iter()
                                        .map(|a| {
                                            (
                                                a["name"].as_str().unwrap_or("").to_string(),
                                                type_name(&a["type"]),
                                            )
                                        })
                                        .collect()
                                })
                                .unwrap_or_default(),
                            ty: type_name(&f["type"]),
                            description: f["description"].as_str().unwrap_or("").to_string(),
                        })
                        .collect()
                })
                .unwrap_or_default()
        };
        Ok(Schema {
            queries: fields_of(&schema["queryType"]),
            mutations: fields_of(&schema["mutationType"]),
            subscriptions: fields_of(&schema["subscriptionType"]),
        })
    }
}

impl SchemaField {
    /// `name(arg: Type, ...): Type`.
    pub fn signature(&self) -> String {
        if self.args.is_empty() {
            format!("{}: {}", self.name, self.ty)
        } else {
            let args: Vec<String> = self
                .args
                .iter()
                .map(|(name, ty)| format!("{name}: {ty}"))
                .collect();
            format!("{}({}): {}", self.name, args.join(", "), self.ty)
        }
    }
}

/// A type reference as GraphQL writes it: `String`, `[ID!]!` and so on.
fn type_name(t: &Value) -> String {
    match t["kind"].as_str() {
        Some("NON_NULL") => format!("{}!", type_name(&t["ofType"])),
        Some("LIST") => format!("[{}]", type_name(&t["ofType"])),
        _ => t["name"].as_str().unwrap_or("?").to_string(),
    }
}

/// The `message` of each entry of a GraphQL answer's `errors`.
fn error_messages(json: &Value) -> Vec<&str> {
    json["errors"]
        .as_array()
        .map(|errors| {
            errors
                .iter()
                .filter_map(|e| e["message"].as_str())
                .collect()
        })
        .unwrap_or_default()
}

/// The GraphQL error messages in a response body, one per line, if it has
/// any.
pub fn errors_in(body: &str) -> Option<String> {
    let json: Value = serde_json::from_str(body).ok()?;
    let errors = error_messages(&json);
    (!errors.is_empty()).then(|| errors.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_root_fields_with_wrapped_types() {
        let body = serde_json::json!({ "data": { "__schema": {
            "queryType": { "name": "Query" },
            "mutationType": null,
            "subscriptionType": null,
            "types": [{ "name": "Query", "kind": "OBJECT", "fields": [{
                "name": "user",
                "description": "One user.",
                "args": [{ "name": "id", "type": {
                    "kind": "NON_NULL", "name": null,
                    "ofType": { "kind": "SCALAR", "name": "ID", "ofType": null } } }],
                "type": { "kind": "NON_NULL", "name": null, "ofType": {
                    "kind": "LIST", "name": null, "ofType": {
                        "kind": "OBJECT", "name": "User", "ofType": null } } }
            }] }]
        } } })
        .to_string();
        let schema = Schema::from_response(&body).unwrap();
        assert_eq!(schema.queries.len(), 1);
        assert!(schema.mutations.is_empty());
        assert_eq!(schema.queries[0].signature(), "user(id: ID!): [User]!");
        assert_eq!(schema.queries[0].description, "One user.");
    }

    #[test]
    fn reports_server_errors() {
        let err = Schema::from_response(r#"{"errors":[{"message":"introspection is off"}]}"#)
            .unwrap_err();
        assert_eq!(err, "introspection is off");
        assert!(Schema::from_response("<html>").is_err());
    }

    #[test]
    fn errors_in_reads_graphql_error_messages() {
        assert_eq!(
            errors_in(r#"{"errors":[{"message":"not allowed"},{"message":"try later"}]}"#),
            Some("not allowed\ntry later".to_string())
        );
        assert_eq!(errors_in("Forbidden"), None);
        assert_eq!(errors_in(r#"{"errors":[]}"#), None);
    }
}
