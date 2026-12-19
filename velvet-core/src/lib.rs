//! Velvet's engine: the data model, saving and loading, `{{variable}}`
//! resolution, sending requests, importers, and live control of a running
//! app. It has no UI code, so the desktop app (`velvet`) and `velvet-cli`
//! both build on it, and its tests run without the desktop libraries.

pub mod bru;
pub mod bruno;
pub mod capture;
pub mod channel;
pub mod collection_files;
pub mod collections;
pub mod control;
pub mod cookies;
pub mod crypto;
pub mod curl;
pub mod diagnostics;
pub mod dotenv;
pub mod environment_io;
pub mod format;
pub mod graphql;
pub mod insomnia;
pub mod models;
pub mod network;
pub mod networking;
pub mod oauth;
pub mod openapi;
pub mod persistence;
pub mod pipeline;
pub mod postman;
pub mod postman_export;
pub mod resolver;
pub mod runner;
pub mod scripting;
pub mod secrets;
pub mod snippet;
pub mod updates;
pub mod variables;
pub mod websocket;
