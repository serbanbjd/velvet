//! A `.env` file beside a collection kept as a folder of files, like
//! Bruno's: `NAME=value` lines whose values requests use as
//! `{{process.env.NAME}}`. The file is meant to stay out of git (Velvet
//! adds it to the folder's `.gitignore`), so secrets can live there.

use crate::models::EnvVariable;
use std::path::Path;

/// The prefix `.env` values are used with: `{{process.env.NAME}}`.
pub const PREFIX: &str = "process.env.";

/// The file name, in the collection's folder.
pub const FILE_NAME: &str = ".env";

/// The variables of `dir/.env`, named `process.env.NAME`. None when there's
/// no such file.
pub fn variables(dir: &Path) -> Vec<EnvVariable> {
    match std::fs::read_to_string(dir.join(FILE_NAME)) {
        Ok(text) => parse(&text)
            .into_iter()
            .map(|(k, v)| {
                let mut var = EnvVariable::new(format!("{PREFIX}{k}"), v);
                var.secret = true;
                var
            })
            .collect(),
        Err(_) => Vec::new(),
    }
}

/// `NAME=value` pairs, in order. Blank lines and `#` comments are skipped,
/// `export ` is allowed, values may be in single quotes (taken as is) or
/// double quotes (with `\n`, `\"` and `\\` escapes), and an unquoted
/// value ends at ` #`.
pub fn parse(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line = line.strip_prefix("export ").unwrap_or(line);
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        if key.is_empty() {
            continue;
        }
        let value = value.trim();
        let value = if let Some(inner) = value.strip_prefix('\'') {
            inner.split('\'').next().unwrap_or("").to_string()
        } else if let Some(inner) = value.strip_prefix('"') {
            let mut out = String::new();
            let mut chars = inner.chars();
            while let Some(c) = chars.next() {
                match c {
                    '"' => break,
                    '\\' => match chars.next() {
                        Some('n') => out.push('\n'),
                        Some('t') => out.push('\t'),
                        Some(other) => out.push(other),
                        None => {}
                    },
                    other => out.push(other),
                }
            }
            out
        } else {
            match value.find(" #") {
                Some(i) => value[..i].trim_end().to_string(),
                None => value.to_string(),
            }
        };
        out.push((key.to_string(), value));
    }
    out
}

/// Makes sure the collection folder's `.gitignore` lists `.env`. An
/// existing file is only appended to, never rewritten, whatever its
/// encoding; one that can't be read is left alone (the error is returned).
pub fn ignore_in_git(dir: &Path) -> std::io::Result<()> {
    use std::io::Write;
    let path = dir.join(".gitignore");
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(e),
    };
    let listed = bytes
        .split(|b| *b == b'\n')
        .any(|line| matches!(line.trim_ascii(), b".env" | b"/.env"));
    if listed {
        return Ok(());
    }
    let mut addition = String::new();
    if !bytes.is_empty() && !bytes.ends_with(b"\n") {
        addition.push('\n');
    }
    addition.push_str(".env\n");
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?
        .write_all(addition.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_dotenv_lines() {
        let text = "# comment\nTOKEN=abc123\nexport HOST = api.dev \nQUOTED=\"a b\\nc\" # note\nRAW='x\\ny'\nTRAIL=v # c\n\nBAD LINE\n=nokey\n";
        assert_eq!(
            parse(text),
            vec![
                ("TOKEN".to_string(), "abc123".to_string()),
                ("HOST".to_string(), "api.dev".to_string()),
                ("QUOTED".to_string(), "a b\nc".to_string()),
                ("RAW".to_string(), "x\\ny".to_string()),
                ("TRAIL".to_string(), "v".to_string()),
            ]
        );
    }

    #[test]
    fn reads_the_file_and_keeps_it_out_of_git() {
        let dir = std::env::temp_dir().join(format!("velvet-dotenv-{}", fastrand::u64(..)));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(variables(&dir).is_empty());
        std::fs::write(dir.join(".env"), "TOKEN=t0k\n").unwrap();
        let vars = variables(&dir);
        assert_eq!(vars[0].key, "process.env.TOKEN");
        assert_eq!(vars[0].initial_value, "t0k");
        assert!(vars[0].secret);

        std::fs::write(dir.join(".gitignore"), "target").unwrap();
        ignore_in_git(&dir).unwrap();
        ignore_in_git(&dir).unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.join(".gitignore")).unwrap(),
            "target\n.env\n"
        );
        // Text that isn't UTF-8 is kept as it is.
        std::fs::write(dir.join(".gitignore"), b"# Caf\xe9\nbuild").unwrap();
        ignore_in_git(&dir).unwrap();
        assert_eq!(
            std::fs::read(dir.join(".gitignore")).unwrap(),
            b"# Caf\xe9\nbuild\n.env\n"
        );
        std::fs::remove_dir_all(&dir).ok();
    }
}
