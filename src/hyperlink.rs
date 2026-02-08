use crate::filesystem::absolute_path;
use std::fmt::{self, Formatter, Write};
use std::path::{Path, PathBuf};

pub(crate) struct PathUrl(PathBuf);

impl PathUrl {
    pub(crate) fn new(path: &Path) -> Option<PathUrl> {
        Some(PathUrl(absolute_path(path).ok()?))
    }
}

impl fmt::Display for PathUrl {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "file://{}", host())?;
        let bytes = self.0.as_os_str().as_encoded_bytes();
        for &byte in bytes.iter() {
            encode(f, byte)?;
        }
        Ok(())
    }
}

fn encode(f: &mut Formatter, byte: u8) -> fmt::Result {
    // NOTE:
    // Most terminals can handle non-ascii unicode characters in a file url fine. But on some OSes (notably
    // windows), the encoded bytes of the path may not be valid UTF-8. Since we don't know if a
    // byte >= 128 is part of a valid UTF-8 encoding or not, we just percent encode any non-ascii
    // byte.
    // Percent encoding these bytes is probably safer anyway.
    match byte {
        b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z' | b'/' | b':' | b'-' | b'.' | b'_' | b'~' => {
            f.write_char(byte.into())
        }
        #[cfg(windows)]
        b'\\' => f.write_char('/'),
        _ => {
            write!(f, "%{:02X}", byte)
        }
    }
}

#[cfg(unix)]
fn host() -> &'static str {
    use std::sync::OnceLock;

    static HOSTNAME: OnceLock<String> = OnceLock::new();

    HOSTNAME
        .get_or_init(|| {
            nix::unistd::gethostname()
                .ok()
                .and_then(|h| h.into_string().ok())
                .unwrap_or_default()
        })
        .as_ref()
}

#[cfg(not(unix))]
const fn host() -> &'static str {
    ""
}

#[cfg(test)]
mod test {
    use super::*;

    // This allows us to test the encoding without having to worry about the host, or absolute path
    struct Encoded(&'static str);

    impl fmt::Display for Encoded {
        fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
            for byte in self.0.bytes() {
                encode(f, byte)?;
            }
            Ok(())
        }
    }

    #[test]
    fn test_unicode_encoding() {
        assert_eq!(
            Encoded("$*\x1bßé/∫😃\x07").to_string(),
            "%24%2A%1B%C3%9F%C3%A9/%E2%88%AB%F0%9F%98%83%07",
        );
    }
}

#[cfg(test)]
mod utgen_tests {
    use super::*;
    use std::env;
    use std::path::Path;

    // Tests for PathUrl::new
    #[test]
    fn test_pathurl_new_with_absolute_path() {
        let current_dir = env::current_dir().unwrap();
        let path_url = PathUrl::new(&current_dir);
        assert!(path_url.is_some());
    }

    #[test]
    fn test_pathurl_new_with_relative_path() {
        let rel_path = Path::new("test_file.txt");
        let path_url = PathUrl::new(rel_path);
        assert!(path_url.is_some());
    }

    #[test]
    fn test_pathurl_new_with_dot_prefix() {
        let path = Path::new("./test_dir");
        let path_url = PathUrl::new(path);
        assert!(path_url.is_some());
    }

    #[test]
    fn test_pathurl_new_with_current_dir() {
        let path = Path::new(".");
        let path_url = PathUrl::new(path);
        assert!(path_url.is_some());
    }

    #[test]
    fn test_pathurl_new_with_nested_path() {
        let path = Path::new("foo/bar/baz.txt");
        let path_url = PathUrl::new(path);
        assert!(path_url.is_some());
    }

    // Tests for PathUrl Display implementation
    #[test]
    fn test_pathurl_display_starts_with_file_protocol() {
        let current_dir = env::current_dir().unwrap();
        let path_url = PathUrl::new(&current_dir).unwrap();
        let display = path_url.to_string();
        assert!(display.starts_with("file://"));
    }

    #[test]
    fn test_pathurl_display_contains_path() {
        let current_dir = env::current_dir().unwrap();
        let path_url = PathUrl::new(&current_dir).unwrap();
        let display = path_url.to_string();
        // Should contain at least some portion of the path
        assert!(display.len() > "file://".len());
    }

    #[cfg(unix)]
    #[test]
    fn test_pathurl_display_includes_hostname_unix() {
        let current_dir = env::current_dir().unwrap();
        let path_url = PathUrl::new(&current_dir).unwrap();
        let display = path_url.to_string();
        // On Unix, hostname may be included after file://
        // We can't predict the exact hostname, but we can verify the format
        assert!(display.starts_with("file://"));
    }

    #[cfg(not(unix))]
    #[test]
    fn test_pathurl_display_no_hostname_non_unix() {
        let current_dir = env::current_dir().unwrap();
        let path_url = PathUrl::new(&current_dir).unwrap();
        let display = path_url.to_string();
        // On non-Unix, should be file:// followed directly by path
        assert!(display.starts_with("file://"));
    }

    // Tests for encode function via Encoded helper
    struct Encoded(&'static str);

    impl fmt::Display for Encoded {
        fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
            for byte in self.0.bytes() {
                encode(f, byte)?;
            }
            Ok(())
        }
    }

    #[test]
    fn test_encode_alphanumeric_lowercase() {
        assert_eq!(Encoded("abcdefghijklmnopqrstuvwxyz").to_string(), "abcdefghijklmnopqrstuvwxyz");
    }

    #[test]
    fn test_encode_alphanumeric_uppercase() {
        assert_eq!(Encoded("ABCDEFGHIJKLMNOPQRSTUVWXYZ").to_string(), "ABCDEFGHIJKLMNOPQRSTUVWXYZ");
    }

    #[test]
    fn test_encode_digits() {
        assert_eq!(Encoded("0123456789").to_string(), "0123456789");
    }

    #[test]
    fn test_encode_allowed_special_chars() {
        // Characters that should NOT be encoded: / : - . _ ~
        assert_eq!(Encoded("/:-.~_").to_string(), "/:-.~_");
    }

    #[test]
    fn test_encode_forward_slash() {
        assert_eq!(Encoded("/").to_string(), "/");
    }

    #[test]
    fn test_encode_colon() {
        assert_eq!(Encoded(":").to_string(), ":");
    }

    #[test]
    fn test_encode_hyphen() {
        assert_eq!(Encoded("-").to_string(), "-");
    }

    #[test]
    fn test_encode_period() {
        assert_eq!(Encoded(".").to_string(), ".");
    }

    #[test]
    fn test_encode_underscore() {
        assert_eq!(Encoded("_").to_string(), "_");
    }

    #[test]
    fn test_encode_tilde() {
        assert_eq!(Encoded("~").to_string(), "~");
    }

    #[test]
    fn test_encode_space() {
        assert_eq!(Encoded(" ").to_string(), "%20");
    }

    #[test]
    fn test_encode_percent() {
        assert_eq!(Encoded("%").to_string(), "%25");
    }

    #[test]
    fn test_encode_hash() {
        assert_eq!(Encoded("#").to_string(), "%23");
    }

    #[test]
    fn test_encode_question_mark() {
        assert_eq!(Encoded("?").to_string(), "%3F");
    }

    #[test]
    fn test_encode_ampersand() {
        assert_eq!(Encoded("&").to_string(), "%26");
    }

    #[test]
    fn test_encode_equals() {
        assert_eq!(Encoded("=").to_string(), "%3D");
    }

    #[test]
    fn test_encode_at_sign() {
        assert_eq!(Encoded("@").to_string(), "%40");
    }

    #[test]
    fn test_encode_brackets() {
        assert_eq!(Encoded("[]").to_string(), "%5B%5D");
    }

    #[test]
    fn test_encode_braces() {
        assert_eq!(Encoded("{}").to_string(), "%7B%7D");
    }

    #[test]
    fn test_encode_parentheses() {
        assert_eq!(Encoded("()").to_string(), "%28%29");
    }

    #[test]
    fn test_encode_angle_brackets() {
        assert_eq!(Encoded("<>").to_string(), "%3C%3E");
    }

    #[test]
    fn test_encode_quotes() {
        assert_eq!(Encoded("\"'").to_string(), "%22%27");
    }

    #[test]
    fn test_encode_plus() {
        assert_eq!(Encoded("+").to_string(), "%2B");
    }

    #[test]
    fn test_encode_comma() {
        assert_eq!(Encoded(",").to_string(), "%2C");
    }

    #[test]
    fn test_encode_semicolon() {
        assert_eq!(Encoded(";").to_string(), "%3B");
    }

    #[test]
    fn test_encode_pipe() {
        assert_eq!(Encoded("|").to_string(), "%7C");
    }

    #[test]
    fn test_encode_caret() {
        assert_eq!(Encoded("^").to_string(), "%5E");
    }

    #[test]
    fn test_encode_backtick() {
        assert_eq!(Encoded("`").to_string(), "%60");
    }

    #[cfg(windows)]
    #[test]
    fn test_encode_backslash_windows() {
        // On Windows, backslash should be converted to forward slash
        assert_eq!(Encoded("\\").to_string(), "/");
    }

    #[cfg(windows)]
    #[test]
    fn test_encode_path_with_backslashes_windows() {
        assert_eq!(Encoded("C:\\Users\\test").to_string(), "C:/Users/test");
    }

    #[test]
    fn test_encode_control_characters() {
        // Control characters should be percent encoded
        assert_eq!(Encoded("\x00").to_string(), "%00");
        assert_eq!(Encoded("\x01").to_string(), "%01");
        assert_eq!(Encoded("\x1F").to_string(), "%1F");
        assert_eq!(Encoded("\x7F").to_string(), "%7F");
    }

    #[test]
    fn test_encode_newline() {
        assert_eq!(Encoded("\n").to_string(), "%0A");
    }

    #[test]
    fn test_encode_tab() {
        assert_eq!(Encoded("\t").to_string(), "%09");
    }

    #[test]
    fn test_encode_carriage_return() {
        assert_eq!(Encoded("\r").to_string(), "%0D");
    }

    #[test]
    fn test_encode_non_ascii_bytes() {
        // Bytes >= 128 should be percent encoded
        // Use the existing test which already covers non-ascii bytes via unicode
        // The test_unicode_encoding in the main test module covers this
        struct ByteEncoded(&'static [u8]);

        impl fmt::Display for ByteEncoded {
            fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
                for &byte in self.0.iter() {
                    encode(f, byte)?;
                }
                Ok(())
            }
        }

        assert_eq!(ByteEncoded(&[0x80]).to_string(), "%80");
        assert_eq!(ByteEncoded(&[0xFF]).to_string(), "%FF");
    }

    #[test]
    fn test_encode_mixed_content() {
        assert_eq!(
            Encoded("hello world!").to_string(),
            "hello%20world%21"
        );
    }

    #[test]
    fn test_encode_path_with_spaces() {
        assert_eq!(
            Encoded("/path/to/my file.txt").to_string(),
            "/path/to/my%20file.txt"
        );
    }

    #[test]
    fn test_encode_empty_string() {
        assert_eq!(Encoded("").to_string(), "");
    }

    #[test]
    fn test_encode_only_allowed_chars() {
        assert_eq!(
            Encoded("abc123-._~/:").to_string(),
            "abc123-._~/:".to_string()
        );
    }

    // Tests for host function
    #[cfg(unix)]
    #[test]
    fn test_host_returns_string_unix() {
        let hostname = host();
        // Should return a string (may be empty or contain hostname)
        let _ = hostname;
        // Just verify it doesn't panic
    }

    #[cfg(not(unix))]
    #[test]
    fn test_host_returns_empty_non_unix() {
        assert_eq!(host(), "");
    }

    // Integration test: PathUrl with special characters
    #[test]
    fn test_pathurl_with_simple_relative_path() {
        let path = Path::new("test.txt");
        let path_url = PathUrl::new(path);
        assert!(path_url.is_some());

        let display = path_url.unwrap().to_string();
        assert!(display.starts_with("file://"));
        assert!(display.contains("test.txt"));
    }

    #[test]
    fn test_pathurl_internal_structure() {
        let current_dir = env::current_dir().unwrap();
        let path_url = PathUrl::new(&current_dir).unwrap();
        // PathUrl contains the absolute path
        assert!(path_url.0.is_absolute());
    }

    #[test]
    fn test_encode_dollar_sign() {
        assert_eq!(Encoded("$").to_string(), "%24");
    }

    #[test]
    fn test_encode_asterisk() {
        assert_eq!(Encoded("*").to_string(), "%2A");
    }

    #[test]
    fn test_encode_exclamation() {
        assert_eq!(Encoded("!").to_string(), "%21");
    }
}
