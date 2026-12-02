//! Static files the page links to.
//!
//! Components call [`asset`] while the page renders. It returns a URL with a
//! content hash in the file name, so nginx can let browsers cache the file
//! forever, and remembers the file so [`write_used`] copies it to the output.

use std::cell::RefCell;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Where the source files live, relative to the crate root.
pub const SOURCE_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/assets");

thread_local! {
    /// (source path, published file name) for every asset used so far.
    static USED: RefCell<Vec<(PathBuf, String)>> = const { RefCell::new(Vec::new()) };
}

/// The published URL of `assets/<path>`, such as `/assets/workbench-1a2b3c4d5e.png`.
///
/// Panics if the file is missing, so a typo fails the build instead of
/// shipping a broken image.
pub fn asset(path: &str) -> String {
    let source = Path::new(SOURCE_DIR).join(path);
    let bytes =
        fs::read(&source).unwrap_or_else(|err| panic!("missing asset {}: {err}", source.display()));
    let name = fingerprinted_name(&source, &bytes);
    USED.with(|used| {
        let mut used = used.borrow_mut();
        if !used.iter().any(|(_, n)| *n == name) {
            used.push((source, name.clone()));
        }
    });
    format!("/assets/{name}")
}

/// The contents of `assets/<path>`, for files inlined into the page.
pub fn read(path: &str) -> String {
    let source = Path::new(SOURCE_DIR).join(path);
    fs::read_to_string(&source)
        .unwrap_or_else(|err| panic!("missing asset {}: {err}", source.display()))
}

/// Copies every asset used so far into `<out>/assets/`.
pub fn write_used(out: &Path) -> io::Result<()> {
    let dir = out.join("assets");
    fs::create_dir_all(&dir)?;
    USED.with(|used| {
        for (source, name) in used.borrow().iter() {
            fs::copy(source, dir.join(name))?;
        }
        Ok(())
    })
}

/// `name.ext` becomes `name-<hash>.ext`.
fn fingerprinted_name(source: &Path, bytes: &[u8]) -> String {
    let stem = source
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("asset");
    let hash = format!("{:016x}", fnv1a(bytes));
    match source.extension().and_then(|e| e.to_str()) {
        Some(ext) => format!("{stem}-{}.{ext}", &hash[..10]),
        None => format!("{stem}-{}", &hash[..10]),
    }
}

/// 64-bit FNV-1a: stable across Rust versions, unlike `DefaultHasher`.
fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_change_with_contents() {
        let a = fingerprinted_name(Path::new("x/shot.png"), b"one");
        let b = fingerprinted_name(Path::new("x/shot.png"), b"two");
        assert!(a.starts_with("shot-") && a.ends_with(".png"));
        assert_ne!(a, b);
        assert_eq!(a, fingerprinted_name(Path::new("x/shot.png"), b"one"));
    }
}
