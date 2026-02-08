use anyhow::{anyhow, Result};
use nix::unistd::{Group, User};
use std::fs;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OwnerFilter {
    uid: Check<u32>,
    gid: Check<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Check<T> {
    Equal(T),
    NotEq(T),
    Ignore,
}

impl OwnerFilter {
    const IGNORE: Self = OwnerFilter {
        uid: Check::Ignore,
        gid: Check::Ignore,
    };

    /// Parses an owner constraint
    /// Returns an error if the string is invalid
    /// Returns Ok(None) when string is acceptable but a noop (such as "" or ":")
    pub fn from_string(input: &str) -> Result<Self> {
        let mut it = input.split(':');
        let (fst, snd) = (it.next(), it.next());

        if it.next().is_some() {
            return Err(anyhow!(
                "more than one ':' present in owner string '{}'. See 'fd --help'.",
                input
            ));
        }

        let uid = Check::parse(fst, |s| {
            if let Ok(uid) = s.parse() {
                Ok(uid)
            } else {
                User::from_name(s)?
                    .map(|user| user.uid.as_raw())
                    .ok_or_else(|| anyhow!("'{}' is not a recognized user name", s))
            }
        })?;
        let gid = Check::parse(snd, |s| {
            if let Ok(gid) = s.parse() {
                Ok(gid)
            } else {
                Group::from_name(s)?
                    .map(|group| group.gid.as_raw())
                    .ok_or_else(|| anyhow!("'{}' is not a recognized group name", s))
            }
        })?;

        Ok(OwnerFilter { uid, gid })
    }

    /// If self is a no-op (ignore both uid and gid) then return `None`, otherwise wrap in a `Some`
    pub fn filter_ignore(self) -> Option<Self> {
        if self == Self::IGNORE {
            None
        } else {
            Some(self)
        }
    }

    pub fn matches(&self, md: &fs::Metadata) -> bool {
        use std::os::unix::fs::MetadataExt;

        self.uid.check(md.uid()) && self.gid.check(md.gid())
    }
}

impl<T: PartialEq> Check<T> {
    fn check(&self, v: T) -> bool {
        match self {
            Check::Equal(x) => v == *x,
            Check::NotEq(x) => v != *x,
            Check::Ignore => true,
        }
    }

    fn parse<F>(s: Option<&str>, f: F) -> Result<Self>
    where
        F: Fn(&str) -> Result<T>,
    {
        let (s, equality) = match s {
            Some("") | None => return Ok(Check::Ignore),
            Some(s) if s.starts_with('!') => (&s[1..], false),
            Some(s) => (s, true),
        };

        f(s).map(|x| {
            if equality {
                Check::Equal(x)
            } else {
                Check::NotEq(x)
            }
        })
    }
}

#[cfg(test)]
mod owner_parsing {
    use super::OwnerFilter;

    macro_rules! owner_tests {
        ($($name:ident: $value:expr => $result:pat,)*) => {
            $(
                #[test]
                fn $name() {
                    let o = OwnerFilter::from_string($value);
                    match o {
                        $result => {},
                        _ => panic!("{:?} does not match {}", o, stringify!($result)),
                    }
                }
            )*
        };
    }

    use super::Check::*;
    owner_tests! {
        empty:      ""      => Ok(OwnerFilter::IGNORE),
        uid_only:   "5"     => Ok(OwnerFilter { uid: Equal(5), gid: Ignore     }),
        uid_gid:    "9:3"   => Ok(OwnerFilter { uid: Equal(9), gid: Equal(3)   }),
        gid_only:   ":8"    => Ok(OwnerFilter { uid: Ignore,   gid: Equal(8)   }),
        colon_only: ":"     => Ok(OwnerFilter::IGNORE),
        trailing:   "5:"    => Ok(OwnerFilter { uid: Equal(5), gid: Ignore     }),

        uid_negate: "!5"    => Ok(OwnerFilter { uid: NotEq(5), gid: Ignore     }),
        both_negate:"!4:!3" => Ok(OwnerFilter { uid: NotEq(4), gid: NotEq(3)   }),
        uid_not_gid:"6:!8"  => Ok(OwnerFilter { uid: Equal(6), gid: NotEq(8)   }),

        more_colons:"3:5:"  => Err(_),
        only_colons:"::"    => Err(_),
    }
}

#[cfg(test)]
mod utgen_tests {
    use super::*;

    // Tests for Check::check method
    #[test]
    fn test_check_equal_matching() {
        let check = Check::Equal(42u32);
        assert!(check.check(42));
    }

    #[test]
    fn test_check_equal_not_matching() {
        let check = Check::Equal(42u32);
        assert!(!check.check(43));
    }

    #[test]
    fn test_check_noteq_different() {
        let check = Check::NotEq(42u32);
        assert!(check.check(43));
    }

    #[test]
    fn test_check_noteq_same() {
        let check = Check::NotEq(42u32);
        assert!(!check.check(42));
    }

    #[test]
    fn test_check_ignore_always_true() {
        let check: Check<u32> = Check::Ignore;
        assert!(check.check(0));
        assert!(check.check(42));
        assert!(check.check(u32::MAX));
    }

    #[test]
    fn test_check_equal_with_zero() {
        let check = Check::Equal(0u32);
        assert!(check.check(0));
        assert!(!check.check(1));
    }

    #[test]
    fn test_check_noteq_with_zero() {
        let check = Check::NotEq(0u32);
        assert!(!check.check(0));
        assert!(check.check(1));
    }

    #[test]
    fn test_check_equal_with_max_value() {
        let check = Check::Equal(u32::MAX);
        assert!(check.check(u32::MAX));
        assert!(!check.check(u32::MAX - 1));
    }

    // Tests for OwnerFilter::filter_ignore method
    #[test]
    fn test_filter_ignore_both_ignore() {
        let filter = OwnerFilter {
            uid: Check::Ignore,
            gid: Check::Ignore,
        };
        assert_eq!(filter.filter_ignore(), None);
    }

    #[test]
    fn test_filter_ignore_uid_only() {
        let filter = OwnerFilter {
            uid: Check::Equal(100),
            gid: Check::Ignore,
        };
        assert_eq!(filter.filter_ignore(), Some(filter));
    }

    #[test]
    fn test_filter_ignore_gid_only() {
        let filter = OwnerFilter {
            uid: Check::Ignore,
            gid: Check::Equal(200),
        };
        assert_eq!(filter.filter_ignore(), Some(filter));
    }

    #[test]
    fn test_filter_ignore_both_set() {
        let filter = OwnerFilter {
            uid: Check::Equal(100),
            gid: Check::Equal(200),
        };
        assert_eq!(filter.filter_ignore(), Some(filter));
    }

    #[test]
    fn test_filter_ignore_uid_noteq() {
        let filter = OwnerFilter {
            uid: Check::NotEq(100),
            gid: Check::Ignore,
        };
        assert_eq!(filter.filter_ignore(), Some(filter));
    }

    #[test]
    fn test_filter_ignore_gid_noteq() {
        let filter = OwnerFilter {
            uid: Check::Ignore,
            gid: Check::NotEq(200),
        };
        assert_eq!(filter.filter_ignore(), Some(filter));
    }

    #[test]
    fn test_filter_ignore_both_noteq() {
        let filter = OwnerFilter {
            uid: Check::NotEq(100),
            gid: Check::NotEq(200),
        };
        assert_eq!(filter.filter_ignore(), Some(filter));
    }

    // Tests for OwnerFilter::matches method
    #[test]
    fn test_matches_ignore_all() {
        let filter = OwnerFilter {
            uid: Check::Ignore,
            gid: Check::Ignore,
        };
        // Get metadata of the current source file
        let metadata = fs::metadata("src/filter/owner.rs").unwrap();
        assert!(filter.matches(&metadata));
    }

    #[test]
    fn test_matches_with_real_file() {
        use std::os::unix::fs::MetadataExt;

        // Get actual uid and gid from a file
        let metadata = fs::metadata("src/filter/owner.rs").unwrap();
        let file_uid = metadata.uid();
        let file_gid = metadata.gid();

        // Create filter matching the file's ownership
        let filter = OwnerFilter {
            uid: Check::Equal(file_uid),
            gid: Check::Equal(file_gid),
        };
        assert!(filter.matches(&metadata));
    }

    #[test]
    fn test_matches_uid_mismatch() {
        use std::os::unix::fs::MetadataExt;

        let metadata = fs::metadata("src/filter/owner.rs").unwrap();
        let file_uid = metadata.uid();

        // Use a different uid that's unlikely to match
        let different_uid = if file_uid == 0 { 1 } else { 0 };

        let filter = OwnerFilter {
            uid: Check::Equal(different_uid),
            gid: Check::Ignore,
        };
        assert!(!filter.matches(&metadata));
    }

    #[test]
    fn test_matches_gid_mismatch() {
        use std::os::unix::fs::MetadataExt;

        let metadata = fs::metadata("src/filter/owner.rs").unwrap();
        let file_gid = metadata.gid();

        // Use a different gid that's unlikely to match
        let different_gid = if file_gid == 0 { 1 } else { 0 };

        let filter = OwnerFilter {
            uid: Check::Ignore,
            gid: Check::Equal(different_gid),
        };
        assert!(!filter.matches(&metadata));
    }

    #[test]
    fn test_matches_uid_noteq_matching() {
        use std::os::unix::fs::MetadataExt;

        let metadata = fs::metadata("src/filter/owner.rs").unwrap();
        let file_uid = metadata.uid();

        // Use a different uid
        let different_uid = if file_uid == 0 { 1 } else { 0 };

        let filter = OwnerFilter {
            uid: Check::NotEq(different_uid),
            gid: Check::Ignore,
        };
        assert!(filter.matches(&metadata));
    }

    #[test]
    fn test_matches_uid_noteq_not_matching() {
        use std::os::unix::fs::MetadataExt;

        let metadata = fs::metadata("src/filter/owner.rs").unwrap();
        let file_uid = metadata.uid();

        let filter = OwnerFilter {
            uid: Check::NotEq(file_uid),
            gid: Check::Ignore,
        };
        assert!(!filter.matches(&metadata));
    }

    #[test]
    fn test_matches_both_uid_gid_match() {
        use std::os::unix::fs::MetadataExt;

        let metadata = fs::metadata("src/filter/owner.rs").unwrap();
        let file_uid = metadata.uid();
        let file_gid = metadata.gid();

        let filter = OwnerFilter {
            uid: Check::Equal(file_uid),
            gid: Check::Equal(file_gid),
        };
        assert!(filter.matches(&metadata));
    }

    #[test]
    fn test_matches_uid_match_gid_mismatch() {
        use std::os::unix::fs::MetadataExt;

        let metadata = fs::metadata("src/filter/owner.rs").unwrap();
        let file_uid = metadata.uid();
        let file_gid = metadata.gid();

        let different_gid = if file_gid == 0 { 1 } else { 0 };

        let filter = OwnerFilter {
            uid: Check::Equal(file_uid),
            gid: Check::Equal(different_gid),
        };
        assert!(!filter.matches(&metadata));
    }

    #[test]
    fn test_matches_uid_mismatch_gid_match() {
        use std::os::unix::fs::MetadataExt;

        let metadata = fs::metadata("src/filter/owner.rs").unwrap();
        let file_uid = metadata.uid();
        let file_gid = metadata.gid();

        let different_uid = if file_uid == 0 { 1 } else { 0 };

        let filter = OwnerFilter {
            uid: Check::Equal(different_uid),
            gid: Check::Equal(file_gid),
        };
        assert!(!filter.matches(&metadata));
    }

    // Additional tests for from_string edge cases
    #[test]
    fn test_from_string_zero_uid() {
        let result = OwnerFilter::from_string("0").unwrap();
        assert_eq!(result.uid, Check::Equal(0));
        assert_eq!(result.gid, Check::Ignore);
    }

    #[test]
    fn test_from_string_zero_gid() {
        let result = OwnerFilter::from_string(":0").unwrap();
        assert_eq!(result.uid, Check::Ignore);
        assert_eq!(result.gid, Check::Equal(0));
    }

    #[test]
    fn test_from_string_zero_both() {
        let result = OwnerFilter::from_string("0:0").unwrap();
        assert_eq!(result.uid, Check::Equal(0));
        assert_eq!(result.gid, Check::Equal(0));
    }

    #[test]
    fn test_from_string_max_u32_uid() {
        let result = OwnerFilter::from_string("4294967295").unwrap();
        assert_eq!(result.uid, Check::Equal(u32::MAX));
        assert_eq!(result.gid, Check::Ignore);
    }

    #[test]
    fn test_from_string_max_u32_gid() {
        let result = OwnerFilter::from_string(":4294967295").unwrap();
        assert_eq!(result.uid, Check::Ignore);
        assert_eq!(result.gid, Check::Equal(u32::MAX));
    }

    #[test]
    fn test_from_string_negated_zero_uid() {
        let result = OwnerFilter::from_string("!0").unwrap();
        assert_eq!(result.uid, Check::NotEq(0));
        assert_eq!(result.gid, Check::Ignore);
    }

    #[test]
    fn test_from_string_negated_zero_gid() {
        let result = OwnerFilter::from_string(":!0").unwrap();
        assert_eq!(result.uid, Check::Ignore);
        assert_eq!(result.gid, Check::NotEq(0));
    }

    #[test]
    fn test_from_string_large_uid_value() {
        let result = OwnerFilter::from_string("1000000").unwrap();
        assert_eq!(result.uid, Check::Equal(1000000));
        assert_eq!(result.gid, Check::Ignore);
    }

    #[test]
    fn test_from_string_large_gid_value() {
        let result = OwnerFilter::from_string(":1000000").unwrap();
        assert_eq!(result.uid, Check::Ignore);
        assert_eq!(result.gid, Check::Equal(1000000));
    }

    #[test]
    fn test_from_string_negated_trailing_colon() {
        let result = OwnerFilter::from_string("!100:").unwrap();
        assert_eq!(result.uid, Check::NotEq(100));
        assert_eq!(result.gid, Check::Ignore);
    }

    #[test]
    fn test_from_string_multiple_colons_error_message() {
        let result = OwnerFilter::from_string("1:2:3");
        assert!(result.is_err());
        let err_msg = result.unwrap_err().to_string();
        assert!(err_msg.contains("more than one ':'"));
        assert!(err_msg.contains("1:2:3"));
    }

    #[test]
    fn test_from_string_many_colons() {
        let result = OwnerFilter::from_string("1:2:3:4:5");
        assert!(result.is_err());
    }

    #[test]
    fn test_from_string_invalid_uid_format() {
        let result = OwnerFilter::from_string("abc");
        // Will fail if "abc" is not a valid user name
        // This is system-dependent, so we just check it doesn't panic
        let _ = result;
    }

    #[test]
    fn test_from_string_invalid_gid_format() {
        let result = OwnerFilter::from_string(":xyz");
        // Will fail if "xyz" is not a valid group name
        // This is system-dependent, so we just check it doesn't panic
        let _ = result;
    }

    #[test]
    fn test_from_string_negated_only_bang() {
        let result = OwnerFilter::from_string("!");
        // Should try to parse empty string after '!'
        // This is system-dependent behavior
        let _ = result;
    }

    #[test]
    fn test_from_string_negated_gid_only_bang() {
        let result = OwnerFilter::from_string(":!");
        // Should try to parse empty string after '!'
        // This is system-dependent behavior
        let _ = result;
    }

    // Tests for OwnerFilter constant
    #[test]
    fn test_ignore_constant() {
        assert_eq!(OwnerFilter::IGNORE.uid, Check::Ignore);
        assert_eq!(OwnerFilter::IGNORE.gid, Check::Ignore);
    }

    // Tests for Check::parse method indirectly through from_string
    #[test]
    fn test_parse_empty_string_uid() {
        // Empty uid part
        let result = OwnerFilter::from_string(":100").unwrap();
        assert_eq!(result.uid, Check::Ignore);
        assert_eq!(result.gid, Check::Equal(100));
    }

    #[test]
    fn test_parse_none_uid() {
        // Missing uid part (only gid specified)
        let result = OwnerFilter::from_string(":100").unwrap();
        assert_eq!(result.uid, Check::Ignore);
    }

    // Test PartialEq and Eq traits for OwnerFilter
    #[test]
    fn test_owner_filter_equality() {
        let f1 = OwnerFilter {
            uid: Check::Equal(100),
            gid: Check::Equal(200),
        };
        let f2 = OwnerFilter {
            uid: Check::Equal(100),
            gid: Check::Equal(200),
        };
        assert_eq!(f1, f2);
    }

    #[test]
    fn test_owner_filter_inequality_uid() {
        let f1 = OwnerFilter {
            uid: Check::Equal(100),
            gid: Check::Equal(200),
        };
        let f2 = OwnerFilter {
            uid: Check::Equal(101),
            gid: Check::Equal(200),
        };
        assert_ne!(f1, f2);
    }

    #[test]
    fn test_owner_filter_inequality_gid() {
        let f1 = OwnerFilter {
            uid: Check::Equal(100),
            gid: Check::Equal(200),
        };
        let f2 = OwnerFilter {
            uid: Check::Equal(100),
            gid: Check::Equal(201),
        };
        assert_ne!(f1, f2);
    }

    // Test Clone trait
    #[test]
    fn test_owner_filter_clone() {
        let f1 = OwnerFilter {
            uid: Check::Equal(100),
            gid: Check::NotEq(200),
        };
        let f2 = f1.clone();
        assert_eq!(f1, f2);
    }

    #[test]
    fn test_check_clone() {
        let c1 = Check::Equal(42u32);
        let c2 = c1.clone();
        assert_eq!(c1, c2);
    }

    // Test Debug trait
    #[test]
    fn test_owner_filter_debug() {
        let filter = OwnerFilter {
            uid: Check::Equal(100),
            gid: Check::Ignore,
        };
        let debug_str = format!("{:?}", filter);
        assert!(debug_str.contains("OwnerFilter"));
    }

    #[test]
    fn test_check_debug() {
        let check = Check::Equal(42u32);
        let debug_str = format!("{:?}", check);
        assert!(debug_str.contains("Equal"));
    }
}
