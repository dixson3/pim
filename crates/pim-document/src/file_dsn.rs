//! Local file locators used for app and graph interchange.
use std::fmt::{self, Write};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileDsnError(&'static str);

impl fmt::Display for FileDsnError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid file DSN: {}", self.0)
    }
}
impl std::error::Error for FileDsnError {}

fn literal(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b"-._~/".contains(&b)
}

/// Decode a local UTF-8 path, leaving relative paths relative to the caller.
/// `file:dir/file.edn` and `file:///dir/file.edn` are the canonical forms.
pub fn parse_file_dsn(dsn: &str) -> Result<PathBuf, FileDsnError> {
    let rest = dsn
        .strip_prefix("file:")
        .ok_or(FileDsnError("expected file: scheme"))?;
    let path = if let Some(after) = rest.strip_prefix("//") {
        if !after.starts_with('/') || after.starts_with("//") {
            return Err(FileDsnError(
                "expected a local absolute path with empty authority",
            ));
        }
        after
    } else {
        rest
    };
    if path.is_empty() {
        return Err(FileDsnError("empty path"));
    }
    let mut decoded = Vec::with_capacity(path.len());
    let mut bytes = path.bytes();
    while let Some(b) = bytes.next() {
        if b == b'%' {
            let mut digit = || {
                bytes
                    .next()
                    .and_then(|v| char::from(v).to_digit(16))
                    .ok_or(FileDsnError("malformed percent escape"))
            };
            let byte = (digit()? * 16 + digit()?) as u8;
            if matches!(byte, 0 | b'/' | b'\\') {
                return Err(FileDsnError("encoded NUL or separator"));
            }
            decoded.push(byte);
        } else if literal(b) {
            decoded.push(b);
        } else {
            return Err(FileDsnError(
                "percent-encode spaces and reserved characters",
            ));
        }
    }
    String::from_utf8(decoded)
        .map(PathBuf::from)
        .map_err(|_| FileDsnError("path is not UTF-8"))
}

/// Encode a path without resolving symlinks or requiring the file to exist.
pub fn format_file_dsn(path: &Path) -> Result<String, FileDsnError> {
    let path = path.to_str().ok_or(FileDsnError("path is not UTF-8"))?;
    if path.is_empty() || path.starts_with("//") || path.contains(['\0', '\\']) {
        return Err(FileDsnError(
            "expected a nonempty local path with slash separators",
        ));
    }
    let mut dsn = String::from(if path.starts_with('/') {
        "file://"
    } else {
        "file:"
    });
    for byte in path.bytes() {
        if literal(byte) {
            dsn.push(char::from(byte));
        } else {
            write!(dsn, "%{byte:02X}").expect("writing to a String");
        }
    }
    Ok(dsn)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_and_parse_relative_and_absolute_paths() {
        for (path, dsn) in [
            ("dir/a #?%λ.edn", "file:dir/a%20%23%3F%25%CE%BB.edn"),
            ("/tmp/test.edn", "file:///tmp/test.edn"),
            ("../x", "file:../x"),
        ] {
            assert_eq!(format_file_dsn(Path::new(path)).unwrap(), dsn);
            assert_eq!(parse_file_dsn(dsn).unwrap(), Path::new(path));
        }
        assert_eq!(
            parse_file_dsn("file:/tmp/a%3fb").unwrap(),
            Path::new("/tmp/a?b")
        );
    }

    #[test]
    fn malformed_or_remote_locators_fail() {
        for dsn in [
            "",
            "x.edn",
            "http:/a",
            "file:",
            "file://host/path",
            "file:////host/path",
            "file:a?b",
            "file:a#b",
            "file:a b",
            "file:%",
            "file:%0",
            "file:%BG",
            "file:%00",
            "file:%2f",
            "file:%5c",
            "file:%FF",
        ] {
            assert!(parse_file_dsn(dsn).is_err(), "{dsn}");
        }
    }
}
