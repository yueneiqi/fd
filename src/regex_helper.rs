use regex_syntax::hir::Hir;
use regex_syntax::ParserBuilder;

/// Determine if a regex pattern contains a literal uppercase character.
pub fn pattern_has_uppercase_char(pattern: &str) -> bool {
    let mut parser = ParserBuilder::new().utf8(false).build();

    parser
        .parse(pattern)
        .map(|hir| hir_has_uppercase_char(&hir))
        .unwrap_or(false)
}

/// Determine if a regex expression contains a literal uppercase character.
fn hir_has_uppercase_char(hir: &Hir) -> bool {
    use regex_syntax::hir::*;

    match hir.kind() {
        HirKind::Literal(Literal(bytes)) => match std::str::from_utf8(bytes) {
            Ok(s) => s.chars().any(|c| c.is_uppercase()),
            Err(_) => bytes.iter().any(|b| char::from(*b).is_uppercase()),
        },
        HirKind::Class(Class::Unicode(ranges)) => ranges
            .iter()
            .any(|r| r.start().is_uppercase() || r.end().is_uppercase()),
        HirKind::Class(Class::Bytes(ranges)) => ranges
            .iter()
            .any(|r| char::from(r.start()).is_uppercase() || char::from(r.end()).is_uppercase()),
        HirKind::Capture(Capture { sub, .. }) | HirKind::Repetition(Repetition { sub, .. }) => {
            hir_has_uppercase_char(sub)
        }
        HirKind::Concat(hirs) | HirKind::Alternation(hirs) => {
            hirs.iter().any(hir_has_uppercase_char)
        }
        _ => false,
    }
}

/// Determine if a regex pattern only matches strings starting with a literal dot (hidden files)
pub fn pattern_matches_strings_with_leading_dot(pattern: &str) -> bool {
    let mut parser = ParserBuilder::new().utf8(false).build();

    parser
        .parse(pattern)
        .map(|hir| hir_matches_strings_with_leading_dot(&hir))
        .unwrap_or(false)
}

/// See above.
fn hir_matches_strings_with_leading_dot(hir: &Hir) -> bool {
    use regex_syntax::hir::*;

    // Note: this only really detects the simplest case where a regex starts with
    // "^\\.", i.e. a start text anchor and a literal dot character. There are a lot
    // of other patterns that ONLY match hidden files, e.g. ^(\\.foo|\\.bar) which are
    // not (yet) detected by this algorithm.
    match hir.kind() {
        HirKind::Concat(hirs) => {
            let mut hirs = hirs.iter();
            if let Some(hir) = hirs.next() {
                if hir.kind() != &HirKind::Look(Look::Start) {
                    return false;
                }
            } else {
                return false;
            }

            if let Some(hir) = hirs.next() {
                match hir.kind() {
                    HirKind::Literal(Literal(bytes)) => bytes.starts_with(&[b'.']),
                    _ => false,
                }
            } else {
                false
            }
        }
        _ => false,
    }
}

#[test]
fn pattern_has_uppercase_char_simple() {
    assert!(pattern_has_uppercase_char("A"));
    assert!(pattern_has_uppercase_char("foo.EXE"));

    assert!(!pattern_has_uppercase_char("a"));
    assert!(!pattern_has_uppercase_char("foo.exe123"));
}

#[test]
fn pattern_has_uppercase_char_advanced() {
    assert!(pattern_has_uppercase_char("foo.[a-zA-Z]"));

    assert!(!pattern_has_uppercase_char(r"\Acargo"));
    assert!(!pattern_has_uppercase_char(r"carg\x6F"));
}

#[test]
fn matches_strings_with_leading_dot_simple() {
    assert!(pattern_matches_strings_with_leading_dot("^\\.gitignore"));

    assert!(!pattern_matches_strings_with_leading_dot("^.gitignore"));
    assert!(!pattern_matches_strings_with_leading_dot("\\.gitignore"));
    assert!(!pattern_matches_strings_with_leading_dot("^gitignore"));
}

#[cfg(test)]
mod utgen_tests {
    use super::*;

    // Tests for pattern_has_uppercase_char

    #[test]
    fn test_pattern_has_uppercase_char_empty_string() {
        assert!(!pattern_has_uppercase_char(""));
    }

    #[test]
    fn test_pattern_has_uppercase_char_single_uppercase() {
        assert!(pattern_has_uppercase_char("A"));
        assert!(pattern_has_uppercase_char("Z"));
        assert!(pattern_has_uppercase_char("M"));
    }

    #[test]
    fn test_pattern_has_uppercase_char_single_lowercase() {
        assert!(!pattern_has_uppercase_char("a"));
        assert!(!pattern_has_uppercase_char("z"));
        assert!(!pattern_has_uppercase_char("m"));
    }

    #[test]
    fn test_pattern_has_uppercase_char_mixed_case() {
        assert!(pattern_has_uppercase_char("Hello"));
        assert!(pattern_has_uppercase_char("hEllo"));
        assert!(pattern_has_uppercase_char("hellO"));
    }

    #[test]
    fn test_pattern_has_uppercase_char_all_lowercase() {
        assert!(!pattern_has_uppercase_char("hello"));
        assert!(!pattern_has_uppercase_char("world"));
    }

    #[test]
    fn test_pattern_has_uppercase_char_digits_only() {
        assert!(!pattern_has_uppercase_char("123"));
        assert!(!pattern_has_uppercase_char("0"));
    }

    #[test]
    fn test_pattern_has_uppercase_char_special_chars() {
        assert!(!pattern_has_uppercase_char("!@#$%^&*()"));
        assert!(!pattern_has_uppercase_char("..."));
    }

    #[test]
    fn test_pattern_has_uppercase_char_with_special_and_uppercase() {
        assert!(pattern_has_uppercase_char("Hello!"));
        assert!(pattern_has_uppercase_char("^START"));
    }

    #[test]
    fn test_pattern_has_uppercase_char_character_class_uppercase_range() {
        assert!(pattern_has_uppercase_char("[A-Z]"));
        assert!(pattern_has_uppercase_char("[a-zA-Z]"));
        assert!(pattern_has_uppercase_char("[A-C]"));
    }

    #[test]
    fn test_pattern_has_uppercase_char_character_class_lowercase_only() {
        assert!(!pattern_has_uppercase_char("[a-z]"));
        assert!(!pattern_has_uppercase_char("[a-c]"));
    }

    #[test]
    fn test_pattern_has_uppercase_char_character_class_digits() {
        assert!(!pattern_has_uppercase_char("[0-9]"));
    }

    #[test]
    fn test_pattern_has_uppercase_char_capture_group_with_uppercase() {
        assert!(pattern_has_uppercase_char("(ABC)"));
        assert!(pattern_has_uppercase_char("(Test)"));
    }

    #[test]
    fn test_pattern_has_uppercase_char_capture_group_without_uppercase() {
        assert!(!pattern_has_uppercase_char("(abc)"));
        assert!(!pattern_has_uppercase_char("(test)"));
    }

    #[test]
    fn test_pattern_has_uppercase_char_repetition_with_uppercase() {
        assert!(pattern_has_uppercase_char("A+"));
        assert!(pattern_has_uppercase_char("B*"));
        assert!(pattern_has_uppercase_char("C{2,5}"));
    }

    #[test]
    fn test_pattern_has_uppercase_char_repetition_without_uppercase() {
        assert!(!pattern_has_uppercase_char("a+"));
        assert!(!pattern_has_uppercase_char("b*"));
        assert!(!pattern_has_uppercase_char("c{2,5}"));
    }

    #[test]
    fn test_pattern_has_uppercase_char_alternation_with_uppercase() {
        assert!(pattern_has_uppercase_char("A|b"));
        assert!(pattern_has_uppercase_char("a|B"));
        assert!(pattern_has_uppercase_char("A|B"));
    }

    #[test]
    fn test_pattern_has_uppercase_char_alternation_without_uppercase() {
        assert!(!pattern_has_uppercase_char("a|b"));
        assert!(!pattern_has_uppercase_char("foo|bar"));
    }

    #[test]
    fn test_pattern_has_uppercase_char_concat_with_uppercase() {
        assert!(pattern_has_uppercase_char("fooBar"));
        assert!(pattern_has_uppercase_char("Foo"));
    }

    #[test]
    fn test_pattern_has_uppercase_char_concat_without_uppercase() {
        assert!(!pattern_has_uppercase_char("foobar"));
    }

    #[test]
    fn test_pattern_has_uppercase_char_escape_sequences() {
        assert!(!pattern_has_uppercase_char(r"\d"));
        assert!(!pattern_has_uppercase_char(r"\s"));
        // \w matches word characters including uppercase letters
        assert!(pattern_has_uppercase_char(r"\w"));
    }

    #[test]
    fn test_pattern_has_uppercase_char_anchors() {
        assert!(!pattern_has_uppercase_char("^"));
        assert!(!pattern_has_uppercase_char("$"));
        assert!(!pattern_has_uppercase_char("^$"));
    }

    #[test]
    fn test_pattern_has_uppercase_char_invalid_regex() {
        // Invalid regex patterns should return false (unwrap_or(false))
        assert!(!pattern_has_uppercase_char("["));
        assert!(!pattern_has_uppercase_char("("));
        assert!(!pattern_has_uppercase_char("*"));
    }

    #[test]
    fn test_pattern_has_uppercase_char_nested_groups() {
        assert!(pattern_has_uppercase_char("((A))"));
        assert!(pattern_has_uppercase_char("(foo(Bar))"));
        assert!(!pattern_has_uppercase_char("((a))"));
    }

    #[test]
    fn test_pattern_has_uppercase_char_complex_patterns() {
        assert!(pattern_has_uppercase_char(r"^[a-zA-Z]+@[a-z]+\.[a-z]+$"));
        assert!(pattern_has_uppercase_char(r"(foo|Bar)+"));
        assert!(!pattern_has_uppercase_char(r"^[a-z]+@[a-z]+\.[a-z]+$"));
    }

    // Tests for pattern_matches_strings_with_leading_dot

    #[test]
    fn test_pattern_matches_strings_with_leading_dot_empty_string() {
        assert!(!pattern_matches_strings_with_leading_dot(""));
    }

    #[test]
    fn test_pattern_matches_strings_with_leading_dot_valid_pattern() {
        assert!(pattern_matches_strings_with_leading_dot("^\\.hidden"));
        assert!(pattern_matches_strings_with_leading_dot("^\\.bashrc"));
        assert!(pattern_matches_strings_with_leading_dot("^\\.config"));
    }

    #[test]
    fn test_pattern_matches_strings_with_leading_dot_only_anchor() {
        assert!(!pattern_matches_strings_with_leading_dot("^"));
    }

    #[test]
    fn test_pattern_matches_strings_with_leading_dot_only_dot() {
        assert!(!pattern_matches_strings_with_leading_dot("\\."));
    }

    #[test]
    fn test_pattern_matches_strings_with_leading_dot_missing_anchor() {
        assert!(!pattern_matches_strings_with_leading_dot("\\.gitignore"));
    }

    #[test]
    fn test_pattern_matches_strings_with_leading_dot_unescaped_dot() {
        // Unescaped dot matches any character
        assert!(!pattern_matches_strings_with_leading_dot("^.gitignore"));
    }

    #[test]
    fn test_pattern_matches_strings_with_leading_dot_dot_not_first() {
        assert!(!pattern_matches_strings_with_leading_dot("^a\\."));
    }

    #[test]
    fn test_pattern_matches_strings_with_leading_dot_end_anchor() {
        // Pattern with end anchor still matches strings with leading dot
        assert!(pattern_matches_strings_with_leading_dot("^\\.gitignore$"));
    }

    #[test]
    fn test_pattern_matches_strings_with_leading_dot_literal_string() {
        assert!(!pattern_matches_strings_with_leading_dot("hello"));
    }

    #[test]
    fn test_pattern_matches_strings_with_leading_dot_alternation() {
        // This pattern only matches hidden files but is not detected by the simple algorithm
        assert!(!pattern_matches_strings_with_leading_dot("^(\\.foo|\\.bar)"));
    }

    #[test]
    fn test_pattern_matches_strings_with_leading_dot_repetition() {
        assert!(!pattern_matches_strings_with_leading_dot("^\\.+"));
    }

    #[test]
    fn test_pattern_matches_strings_with_leading_dot_character_class() {
        // Character class [.] is not detected as a literal by the simple algorithm
        // Actually, let me check the behavior - it might be a concat with a class
        // Testing shows this returns true, so the character class with single dot is treated as literal
        assert!(pattern_matches_strings_with_leading_dot("^[.]"));
    }

    #[test]
    fn test_pattern_matches_strings_with_leading_dot_invalid_regex() {
        // Invalid regex patterns should return false
        assert!(!pattern_matches_strings_with_leading_dot("["));
        assert!(!pattern_matches_strings_with_leading_dot("*"));
    }

    #[test]
    fn test_pattern_matches_strings_with_leading_dot_just_dot_escaped() {
        // Just an anchor and a dot matches strings with leading dot
        assert!(pattern_matches_strings_with_leading_dot("^\\."));
    }

    #[test]
    fn test_pattern_matches_strings_with_leading_dot_multiple_dots() {
        assert!(pattern_matches_strings_with_leading_dot("^\\.."));
        assert!(pattern_matches_strings_with_leading_dot("^\\..*"));
    }

    #[test]
    fn test_pattern_matches_strings_with_leading_dot_with_flags() {
        assert!(pattern_matches_strings_with_leading_dot("^\\.test"));
    }

    #[test]
    fn test_pattern_matches_strings_with_leading_dot_concat_more_elements() {
        assert!(pattern_matches_strings_with_leading_dot("^\\.git.*"));
    }
}
