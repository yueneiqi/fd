mod input;

use std::borrow::Cow;
use std::ffi::{OsStr, OsString};
use std::fmt::{self, Display, Formatter};
use std::path::{Component, Path, Prefix};
use std::sync::OnceLock;

use aho_corasick::AhoCorasick;

use self::input::{basename, dirname, remove_extension};

/// Designates what should be written to a buffer
///
/// Each `Token` contains either text, or a placeholder variant, which will be used to generate
/// commands after all tokens for a given command template have been collected.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Token {
    Placeholder,
    Basename,
    Parent,
    NoExt,
    BasenameNoExt,
    Text(String),
}

impl Display for Token {
    fn fmt(&self, f: &mut Formatter) -> fmt::Result {
        match *self {
            Token::Placeholder => f.write_str("{}")?,
            Token::Basename => f.write_str("{/}")?,
            Token::Parent => f.write_str("{//}")?,
            Token::NoExt => f.write_str("{.}")?,
            Token::BasenameNoExt => f.write_str("{/.}")?,
            Token::Text(ref string) => f.write_str(string)?,
        }
        Ok(())
    }
}

/// A parsed format string
///
/// This is either a collection of `Token`s including at least one placeholder variant,
/// or a fixed text.
#[derive(Clone, Debug, PartialEq)]
pub enum FormatTemplate {
    Tokens(Vec<Token>),
    Text(String),
}

static PLACEHOLDERS: OnceLock<AhoCorasick> = OnceLock::new();

impl FormatTemplate {
    pub fn has_tokens(&self) -> bool {
        matches!(self, FormatTemplate::Tokens(_))
    }

    pub fn parse(fmt: &str) -> Self {
        // NOTE: we assume that { and } have the same length
        const BRACE_LEN: usize = '{'.len_utf8();
        let mut tokens = Vec::new();
        let mut remaining = fmt;
        let mut buf = String::new();
        let placeholders = PLACEHOLDERS.get_or_init(|| {
            AhoCorasick::new(["{{", "}}", "{}", "{/}", "{//}", "{.}", "{/.}"]).unwrap()
        });
        while let Some(m) = placeholders.find(remaining) {
            match m.pattern().as_u32() {
                0 | 1 => {
                    // we found an escaped {{ or }}, so add
                    // everything up to the first char to the buffer
                    // then skip the second one.
                    buf += &remaining[..m.start() + BRACE_LEN];
                    remaining = &remaining[m.end()..];
                }
                id if !remaining[m.end()..].starts_with('}') => {
                    buf += &remaining[..m.start()];
                    if !buf.is_empty() {
                        tokens.push(Token::Text(std::mem::take(&mut buf)));
                    }
                    tokens.push(token_from_pattern_id(id));
                    remaining = &remaining[m.end()..];
                }
                _ => {
                    // We got a normal pattern, but the final "}"
                    // is escaped, so add up to that to the buffer, then
                    // skip the final }
                    buf += &remaining[..m.end()];
                    remaining = &remaining[m.end() + BRACE_LEN..];
                }
            }
        }
        // Add the rest of the string to the buffer, and add the final buffer to the tokens
        if !remaining.is_empty() {
            buf += remaining;
        }
        if tokens.is_empty() {
            // No placeholders were found, so just return the text
            return FormatTemplate::Text(buf);
        }
        // Add final text segment
        if !buf.is_empty() {
            tokens.push(Token::Text(buf));
        }
        debug_assert!(!tokens.is_empty());
        FormatTemplate::Tokens(tokens)
    }

    /// Generate a result string from this template. If path_separator is Some, then it will replace
    /// the path separator in all placeholder tokens. Fixed text and tokens are not affected by
    /// path separator substitution.
    pub fn generate(&self, path: impl AsRef<Path>, path_separator: Option<&str>) -> OsString {
        use Token::*;
        let path = path.as_ref();

        match *self {
            Self::Tokens(ref tokens) => {
                let mut s = OsString::new();
                for token in tokens {
                    match token {
                        Basename => s.push(Self::replace_separator(basename(path), path_separator)),
                        BasenameNoExt => s.push(Self::replace_separator(
                            &remove_extension(basename(path).as_ref()),
                            path_separator,
                        )),
                        NoExt => s.push(Self::replace_separator(
                            &remove_extension(path),
                            path_separator,
                        )),
                        Parent => s.push(Self::replace_separator(&dirname(path), path_separator)),
                        Placeholder => {
                            s.push(Self::replace_separator(path.as_ref(), path_separator))
                        }
                        Text(ref string) => s.push(string),
                    }
                }
                s
            }
            Self::Text(ref text) => OsString::from(text),
        }
    }

    /// Replace the path separator in the input with the custom separator string. If path_separator
    /// is None, simply return a borrowed Cow<OsStr> of the input. Otherwise, the input is
    /// interpreted as a Path and its components are iterated through and re-joined into a new
    /// OsString.
    fn replace_separator<'a>(path: &'a OsStr, path_separator: Option<&str>) -> Cow<'a, OsStr> {
        // fast-path - no replacement necessary
        if path_separator.is_none() {
            return Cow::Borrowed(path);
        }

        let path_separator = path_separator.unwrap();
        let mut out = OsString::with_capacity(path.len());
        let mut components = Path::new(path).components().peekable();

        while let Some(comp) = components.next() {
            match comp {
                // Absolute paths on Windows are tricky.  A Prefix component is usually a drive
                // letter or UNC path, and is usually followed by RootDir. There are also
                // "verbatim" prefixes beginning with "\\?\" that skip normalization. We choose to
                // ignore verbatim path prefixes here because they're very rare, might be
                // impossible to reach here, and there's no good way to deal with them. If users
                // are doing something advanced involving verbatim windows paths, they can do their
                // own output filtering with a tool like sed.
                Component::Prefix(prefix) => {
                    if let Prefix::UNC(server, share) = prefix.kind() {
                        // Prefix::UNC is a parsed version of '\\server\share'
                        out.push(path_separator);
                        out.push(path_separator);
                        out.push(server);
                        out.push(path_separator);
                        out.push(share);
                    } else {
                        // All other Windows prefix types are rendered as-is. This results in e.g. "C:" for
                        // drive letters. DeviceNS and Verbatim* prefixes won't have backslashes converted,
                        // but they're not returned by directories fd can search anyway so we don't worry
                        // about them.
                        out.push(comp.as_os_str());
                    }
                }

                // Root directory is always replaced with the custom separator.
                Component::RootDir => out.push(path_separator),

                // Everything else is joined normally, with a trailing separator if we're not last
                _ => {
                    out.push(comp.as_os_str());
                    if components.peek().is_some() {
                        out.push(path_separator);
                    }
                }
            }
        }
        Cow::Owned(out)
    }
}

// Convert the id from an aho-corasick match to the
// appropriate token
fn token_from_pattern_id(id: u32) -> Token {
    use Token::*;
    match id {
        2 => Placeholder,
        3 => Basename,
        4 => Parent,
        5 => NoExt,
        6 => BasenameNoExt,
        _ => unreachable!(),
    }
}

#[cfg(test)]
mod fmt_tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn parse_no_placeholders() {
        let templ = FormatTemplate::parse("This string has no placeholders");
        assert_eq!(
            templ,
            FormatTemplate::Text("This string has no placeholders".into())
        );
    }

    #[test]
    fn parse_only_brace_escapes() {
        let templ = FormatTemplate::parse("This string only has escapes like {{ and }}");
        assert_eq!(
            templ,
            FormatTemplate::Text("This string only has escapes like { and }".into())
        );
    }

    #[test]
    fn all_placeholders() {
        use Token::*;

        let templ = FormatTemplate::parse(
            "{{path={} \
            basename={/} \
            parent={//} \
            noExt={.} \
            basenameNoExt={/.} \
            }}",
        );
        assert_eq!(
            templ,
            FormatTemplate::Tokens(vec![
                Text("{path=".into()),
                Placeholder,
                Text(" basename=".into()),
                Basename,
                Text(" parent=".into()),
                Parent,
                Text(" noExt=".into()),
                NoExt,
                Text(" basenameNoExt=".into()),
                BasenameNoExt,
                Text(" }".into()),
            ])
        );

        let mut path = PathBuf::new();
        path.push("a");
        path.push("folder");
        path.push("file.txt");

        let expanded = templ.generate(&path, Some("/")).into_string().unwrap();

        assert_eq!(
            expanded,
            "{path=a/folder/file.txt \
            basename=file.txt \
            parent=a/folder \
            noExt=a/folder/file \
            basenameNoExt=file }"
        );
    }
}

#[cfg(test)]
mod utgen_tests {
    use super::*;
    use std::path::PathBuf;

    // Token Display tests
    #[test]
    fn test_token_display_placeholder() {
        let token = Token::Placeholder;
        assert_eq!(format!("{}", token), "{}");
    }

    #[test]
    fn test_token_display_basename() {
        let token = Token::Basename;
        assert_eq!(format!("{}", token), "{/}");
    }

    #[test]
    fn test_token_display_parent() {
        let token = Token::Parent;
        assert_eq!(format!("{}", token), "{//}");
    }

    #[test]
    fn test_token_display_noext() {
        let token = Token::NoExt;
        assert_eq!(format!("{}", token), "{.}");
    }

    #[test]
    fn test_token_display_basename_noext() {
        let token = Token::BasenameNoExt;
        assert_eq!(format!("{}", token), "{/.}");
    }

    #[test]
    fn test_token_display_text() {
        let token = Token::Text("hello world".to_string());
        assert_eq!(format!("{}", token), "hello world");
    }

    #[test]
    fn test_token_display_text_empty() {
        let token = Token::Text("".to_string());
        assert_eq!(format!("{}", token), "");
    }

    // Token equality and cloning
    #[test]
    fn test_token_equality() {
        assert_eq!(Token::Placeholder, Token::Placeholder);
        assert_eq!(Token::Basename, Token::Basename);
        assert_eq!(Token::Text("foo".into()), Token::Text("foo".into()));
        assert_ne!(Token::Placeholder, Token::Basename);
        assert_ne!(Token::Text("foo".into()), Token::Text("bar".into()));
    }

    #[test]
    fn test_token_clone() {
        let token = Token::Text("test".to_string());
        let cloned = token.clone();
        assert_eq!(token, cloned);
    }

    // FormatTemplate::has_tokens tests
    #[test]
    fn test_has_tokens_true() {
        let templ = FormatTemplate::Tokens(vec![Token::Placeholder]);
        assert!(templ.has_tokens());
    }

    #[test]
    fn test_has_tokens_false() {
        let templ = FormatTemplate::Text("plain text".to_string());
        assert!(!templ.has_tokens());
    }

    // FormatTemplate::parse edge cases
    #[test]
    fn test_parse_empty_string() {
        let templ = FormatTemplate::parse("");
        assert_eq!(templ, FormatTemplate::Text("".into()));
    }

    #[test]
    fn test_parse_single_placeholder() {
        let templ = FormatTemplate::parse("{}");
        assert_eq!(templ, FormatTemplate::Tokens(vec![Token::Placeholder]));
    }

    #[test]
    fn test_parse_single_basename() {
        let templ = FormatTemplate::parse("{/}");
        assert_eq!(templ, FormatTemplate::Tokens(vec![Token::Basename]));
    }

    #[test]
    fn test_parse_single_parent() {
        let templ = FormatTemplate::parse("{//}");
        assert_eq!(templ, FormatTemplate::Tokens(vec![Token::Parent]));
    }

    #[test]
    fn test_parse_single_noext() {
        let templ = FormatTemplate::parse("{.}");
        assert_eq!(templ, FormatTemplate::Tokens(vec![Token::NoExt]));
    }

    #[test]
    fn test_parse_single_basename_noext() {
        let templ = FormatTemplate::parse("{/.}");
        assert_eq!(templ, FormatTemplate::Tokens(vec![Token::BasenameNoExt]));
    }

    #[test]
    fn test_parse_placeholder_at_start() {
        let templ = FormatTemplate::parse("{} suffix");
        assert_eq!(
            templ,
            FormatTemplate::Tokens(vec![Token::Placeholder, Token::Text(" suffix".into())])
        );
    }

    #[test]
    fn test_parse_placeholder_at_end() {
        let templ = FormatTemplate::parse("prefix {}");
        assert_eq!(
            templ,
            FormatTemplate::Tokens(vec![Token::Text("prefix ".into()), Token::Placeholder])
        );
    }

    #[test]
    fn test_parse_multiple_consecutive_placeholders() {
        let templ = FormatTemplate::parse("{}{/}{//}");
        assert_eq!(
            templ,
            FormatTemplate::Tokens(vec![Token::Placeholder, Token::Basename, Token::Parent])
        );
    }

    #[test]
    fn test_parse_placeholder_with_text_between() {
        let templ = FormatTemplate::parse("{} middle {/}");
        assert_eq!(
            templ,
            FormatTemplate::Tokens(vec![
                Token::Placeholder,
                Token::Text(" middle ".into()),
                Token::Basename
            ])
        );
    }

    #[test]
    fn test_parse_escaped_before_placeholder() {
        let templ = FormatTemplate::parse("{{{}");
        assert_eq!(
            templ,
            FormatTemplate::Tokens(vec![Token::Text("{".into()), Token::Placeholder])
        );
    }

    #[test]
    fn test_parse_escaped_after_placeholder() {
        // When {} is followed by }, the entire {}} is treated as escaped text
        let templ = FormatTemplate::parse("{}}}");
        assert_eq!(templ, FormatTemplate::Text("{}}".into()));
    }

    #[test]
    fn test_parse_mixed_escapes_and_placeholders() {
        let templ = FormatTemplate::parse("{{}} and {}");
        assert_eq!(
            templ,
            FormatTemplate::Tokens(vec![Token::Text("{} and ".into()), Token::Placeholder])
        );
    }

    #[test]
    fn test_parse_only_escaped_braces() {
        let templ = FormatTemplate::parse("{{}}");
        assert_eq!(templ, FormatTemplate::Text("{}".into()));
    }

    #[test]
    fn test_parse_placeholder_followed_by_escaped_closing() {
        // When {} is followed by }, the entire {}} is treated as escaped text
        let templ = FormatTemplate::parse("{}}}");
        assert_eq!(templ, FormatTemplate::Text("{}}".into()));
    }

    #[test]
    fn test_parse_utf8_text_with_placeholders() {
        let templ = FormatTemplate::parse("💖 {} 🎉");
        assert_eq!(
            templ,
            FormatTemplate::Tokens(vec![
                Token::Text("💖 ".into()),
                Token::Placeholder,
                Token::Text(" 🎉".into())
            ])
        );
    }

    // FormatTemplate::generate tests
    #[test]
    fn test_generate_text_variant() {
        let templ = FormatTemplate::Text("static text".to_string());
        let result = templ.generate("any/path", None);
        assert_eq!(result, OsString::from("static text"));
    }

    #[test]
    fn test_generate_text_variant_with_separator() {
        let templ = FormatTemplate::Text("static text".to_string());
        let result = templ.generate("any/path", Some("/"));
        assert_eq!(result, OsString::from("static text"));
    }

    #[test]
    fn test_generate_placeholder_no_separator() {
        let templ = FormatTemplate::Tokens(vec![Token::Placeholder]);
        let path = PathBuf::from("foo/bar.txt");
        let result = templ.generate(&path, None);
        assert_eq!(result, path.as_os_str());
    }

    #[test]
    fn test_generate_placeholder_with_separator() {
        let templ = FormatTemplate::Tokens(vec![Token::Placeholder]);
        let mut path = PathBuf::new();
        path.push("foo");
        path.push("bar.txt");
        let result = templ.generate(&path, Some("/"));
        assert_eq!(result.to_string_lossy(), "foo/bar.txt");
    }

    #[test]
    fn test_generate_basename_simple() {
        let templ = FormatTemplate::Tokens(vec![Token::Basename]);
        let mut path = PathBuf::new();
        path.push("dir");
        path.push("file.txt");
        let result = templ.generate(&path, None);
        assert_eq!(result, OsString::from("file.txt"));
    }

    #[test]
    fn test_generate_parent_simple() {
        let templ = FormatTemplate::Tokens(vec![Token::Parent]);
        let mut path = PathBuf::new();
        path.push("dir");
        path.push("file.txt");
        let result = templ.generate(&path, Some("/"));
        assert_eq!(result, OsString::from("dir"));
    }

    #[test]
    fn test_generate_noext_simple() {
        let templ = FormatTemplate::Tokens(vec![Token::NoExt]);
        let mut path = PathBuf::new();
        path.push("dir");
        path.push("file.txt");
        let result = templ.generate(&path, Some("/"));
        assert_eq!(result.to_string_lossy(), "dir/file");
    }

    #[test]
    fn test_generate_basename_noext_simple() {
        let templ = FormatTemplate::Tokens(vec![Token::BasenameNoExt]);
        let mut path = PathBuf::new();
        path.push("dir");
        path.push("file.txt");
        let result = templ.generate(&path, None);
        assert_eq!(result, OsString::from("file"));
    }

    #[test]
    fn test_generate_text_token() {
        let templ = FormatTemplate::Tokens(vec![Token::Text("prefix".into())]);
        let result = templ.generate("any/path", None);
        assert_eq!(result, OsString::from("prefix"));
    }

    #[test]
    fn test_generate_mixed_tokens() {
        let templ = FormatTemplate::Tokens(vec![
            Token::Text("File: ".into()),
            Token::Basename,
            Token::Text(" in ".into()),
            Token::Parent,
        ]);
        let mut path = PathBuf::new();
        path.push("dir");
        path.push("file.txt");
        let result = templ.generate(&path, Some("/"));
        assert_eq!(result.to_string_lossy(), "File: file.txt in dir");
    }

    #[test]
    fn test_generate_with_empty_path() {
        let templ = FormatTemplate::Tokens(vec![Token::Placeholder]);
        let path = PathBuf::from("");
        let result = templ.generate(&path, None);
        assert_eq!(result, OsString::from(""));
    }

    #[test]
    fn test_generate_root_path() {
        let templ = FormatTemplate::Tokens(vec![Token::Placeholder]);
        let path = PathBuf::from("/");
        let result = templ.generate(&path, Some("/"));
        assert_eq!(result, OsString::from("/"));
    }

    #[test]
    fn test_generate_basename_root_path() {
        let templ = FormatTemplate::Tokens(vec![Token::Basename]);
        let path = PathBuf::from("/");
        let result = templ.generate(&path, None);
        // basename of "/" should be "/"
        assert_eq!(result, OsString::from("/"));
    }

    #[test]
    fn test_generate_with_custom_separator_multiple_levels() {
        let templ = FormatTemplate::Tokens(vec![Token::Placeholder]);
        let mut path = PathBuf::new();
        path.push("a");
        path.push("b");
        path.push("c");
        path.push("file.txt");
        let result = templ.generate(&path, Some("\\"));
        assert_eq!(result.to_string_lossy(), "a\\b\\c\\file.txt");
    }

    #[test]
    fn test_generate_with_custom_separator_dash() {
        let templ = FormatTemplate::Tokens(vec![Token::Placeholder]);
        let mut path = PathBuf::new();
        path.push("dir");
        path.push("file.txt");
        let result = templ.generate(&path, Some("-"));
        assert_eq!(result.to_string_lossy(), "dir-file.txt");
    }

    // token_from_pattern_id tests (indirect via parse)
    #[test]
    fn test_token_from_pattern_id_via_parse() {
        // id 2 -> Placeholder
        assert_eq!(FormatTemplate::parse("{}"), FormatTemplate::Tokens(vec![Token::Placeholder]));
        // id 3 -> Basename
        assert_eq!(FormatTemplate::parse("{/}"), FormatTemplate::Tokens(vec![Token::Basename]));
        // id 4 -> Parent
        assert_eq!(FormatTemplate::parse("{//}"), FormatTemplate::Tokens(vec![Token::Parent]));
        // id 5 -> NoExt
        assert_eq!(FormatTemplate::parse("{.}"), FormatTemplate::Tokens(vec![Token::NoExt]));
        // id 6 -> BasenameNoExt
        assert_eq!(FormatTemplate::parse("{/.}"), FormatTemplate::Tokens(vec![Token::BasenameNoExt]));
    }

    // Replace separator edge cases
    #[test]
    fn test_replace_separator_none_returns_borrowed() {
        let templ = FormatTemplate::Tokens(vec![Token::Placeholder]);
        let mut path = PathBuf::new();
        path.push("dir");
        path.push("file.txt");
        let result = templ.generate(&path, None);
        // Should preserve the original path separator
        assert_eq!(result, path.as_os_str());
    }

    #[test]
    fn test_replace_separator_single_component() {
        let templ = FormatTemplate::Tokens(vec![Token::Placeholder]);
        let path = PathBuf::from("file.txt");
        let result = templ.generate(&path, Some("/"));
        assert_eq!(result, OsString::from("file.txt"));
    }

    #[test]
    fn test_replace_separator_current_dir() {
        let templ = FormatTemplate::Tokens(vec![Token::Placeholder]);
        let path = PathBuf::from("./file.txt");
        let result = templ.generate(&path, Some("/"));
        assert_eq!(result.to_string_lossy(), "./file.txt");
    }

    #[test]
    fn test_replace_separator_parent_dir() {
        let templ = FormatTemplate::Tokens(vec![Token::Placeholder]);
        let path = PathBuf::from("../file.txt");
        let result = templ.generate(&path, Some("/"));
        assert_eq!(result.to_string_lossy(), "../file.txt");
    }

    // FormatTemplate clone and equality
    #[test]
    fn test_format_template_clone_tokens() {
        let templ = FormatTemplate::Tokens(vec![Token::Placeholder, Token::Text("test".into())]);
        let cloned = templ.clone();
        assert_eq!(templ, cloned);
    }

    #[test]
    fn test_format_template_clone_text() {
        let templ = FormatTemplate::Text("test".to_string());
        let cloned = templ.clone();
        assert_eq!(templ, cloned);
    }

    #[test]
    fn test_format_template_not_equal() {
        let templ1 = FormatTemplate::Text("test".to_string());
        let templ2 = FormatTemplate::Tokens(vec![Token::Placeholder]);
        assert_ne!(templ1, templ2);
    }

    // Additional edge cases for parsing
    #[test]
    fn test_parse_triple_escaped_braces() {
        let templ = FormatTemplate::parse("{{{{}}}}");
        assert_eq!(templ, FormatTemplate::Text("{{}}".into()));
    }

    #[test]
    fn test_parse_placeholder_surrounded_by_escapes() {
        // {{ is escaped to {, then {}} is escaped to {}}
        let templ = FormatTemplate::parse("{{{}}}");
        assert_eq!(templ, FormatTemplate::Text("{{}}".into()));
    }

    #[test]
    fn test_parse_all_placeholders_no_text() {
        let templ = FormatTemplate::parse("{}{/}{//}{.}{/.}");
        assert_eq!(
            templ,
            FormatTemplate::Tokens(vec![
                Token::Placeholder,
                Token::Basename,
                Token::Parent,
                Token::NoExt,
                Token::BasenameNoExt
            ])
        );
    }

    #[test]
    fn test_parse_newlines_in_text() {
        let templ = FormatTemplate::parse("line1\n{}\nline2");
        assert_eq!(
            templ,
            FormatTemplate::Tokens(vec![
                Token::Text("line1\n".into()),
                Token::Placeholder,
                Token::Text("\nline2".into())
            ])
        );
    }

    #[test]
    fn test_parse_tabs_in_text() {
        let templ = FormatTemplate::parse("\t{}\t");
        assert_eq!(
            templ,
            FormatTemplate::Tokens(vec![
                Token::Text("\t".into()),
                Token::Placeholder,
                Token::Text("\t".into())
            ])
        );
    }

    // UTF-8 edge cases
    #[test]
    fn test_generate_utf8_filename() {
        let templ = FormatTemplate::Tokens(vec![Token::Basename]);
        let path = PathBuf::from("dir/💖.txt");
        let result = templ.generate(&path, None);
        assert_eq!(result.to_string_lossy(), "💖.txt");
    }

    #[test]
    fn test_generate_utf8_dirname() {
        let templ = FormatTemplate::Tokens(vec![Token::Parent]);
        let path = PathBuf::from("💖/file.txt");
        let result = templ.generate(&path, Some("/"));
        assert_eq!(result.to_string_lossy(), "💖");
    }
}
