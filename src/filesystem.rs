use std::borrow::Cow;
use std::env;
use std::ffi::OsStr;
use std::fs;
use std::io;
#[cfg(any(unix, target_os = "redox"))]
use std::os::unix::fs::FileTypeExt;
use std::path::{Path, PathBuf};

use normpath::PathExt;

use crate::dir_entry;

pub fn path_absolute_form(path: &Path) -> io::Result<PathBuf> {
    if path.is_absolute() {
        return Ok(path.to_path_buf());
    }

    let path = path.strip_prefix(".").unwrap_or(path);
    env::current_dir().map(|path_buf| path_buf.join(path))
}

pub fn absolute_path(path: &Path) -> io::Result<PathBuf> {
    let path_buf = path_absolute_form(path)?;

    #[cfg(windows)]
    let path_buf = Path::new(
        path_buf
            .as_path()
            .to_string_lossy()
            .trim_start_matches(r"\\?\"),
    )
    .to_path_buf();

    Ok(path_buf)
}

pub fn is_existing_directory(path: &Path) -> bool {
    // Note: we do not use `.exists()` here, as `.` always exists, even if
    // the CWD has been deleted.
    path.is_dir() && (path.file_name().is_some() || path.normalize().is_ok())
}

pub fn is_empty(entry: &dir_entry::DirEntry) -> bool {
    if let Some(file_type) = entry.file_type() {
        if file_type.is_dir() {
            if let Ok(mut entries) = fs::read_dir(entry.path()) {
                entries.next().is_none()
            } else {
                false
            }
        } else if file_type.is_file() {
            entry.metadata().map(|m| m.len() == 0).unwrap_or(false)
        } else {
            false
        }
    } else {
        false
    }
}

#[cfg(any(unix, target_os = "redox"))]
pub fn is_block_device(ft: fs::FileType) -> bool {
    ft.is_block_device()
}

#[cfg(windows)]
pub fn is_block_device(_: fs::FileType) -> bool {
    false
}

#[cfg(any(unix, target_os = "redox"))]
pub fn is_char_device(ft: fs::FileType) -> bool {
    ft.is_char_device()
}

#[cfg(windows)]
pub fn is_char_device(_: fs::FileType) -> bool {
    false
}

#[cfg(any(unix, target_os = "redox"))]
pub fn is_socket(ft: fs::FileType) -> bool {
    ft.is_socket()
}

#[cfg(windows)]
pub fn is_socket(_: fs::FileType) -> bool {
    false
}

#[cfg(any(unix, target_os = "redox"))]
pub fn is_pipe(ft: fs::FileType) -> bool {
    ft.is_fifo()
}

#[cfg(windows)]
pub fn is_pipe(_: fs::FileType) -> bool {
    false
}

#[cfg(any(unix, target_os = "redox"))]
pub fn osstr_to_bytes(input: &OsStr) -> Cow<[u8]> {
    use std::os::unix::ffi::OsStrExt;
    Cow::Borrowed(input.as_bytes())
}

#[cfg(windows)]
pub fn osstr_to_bytes(input: &OsStr) -> Cow<[u8]> {
    let string = input.to_string_lossy();

    match string {
        Cow::Owned(string) => Cow::Owned(string.into_bytes()),
        Cow::Borrowed(string) => Cow::Borrowed(string.as_bytes()),
    }
}

/// Remove the `./` prefix from a path.
pub fn strip_current_dir(path: &Path) -> &Path {
    path.strip_prefix(".").unwrap_or(path)
}

/// Default value for the path_separator, mainly for MSYS/MSYS2, which set the MSYSTEM
/// environment variable, and we set fd's path separator to '/' rather than Rust's default of '\'.
///
/// Returns Some to use a nonstandard path separator, or None to use rust's default on the target
/// platform.
pub fn default_path_separator() -> Option<String> {
    if cfg!(windows) {
        let msystem = env::var("MSYSTEM").ok()?;
        if !msystem.is_empty() {
            return Some("/".to_owned());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::strip_current_dir;
    use std::path::Path;

    #[test]
    fn strip_current_dir_basic() {
        assert_eq!(strip_current_dir(Path::new("./foo")), Path::new("foo"));
        assert_eq!(strip_current_dir(Path::new("foo")), Path::new("foo"));
        assert_eq!(
            strip_current_dir(Path::new("./foo/bar/baz")),
            Path::new("foo/bar/baz")
        );
        assert_eq!(
            strip_current_dir(Path::new("foo/bar/baz")),
            Path::new("foo/bar/baz")
        );
    }
}

#[cfg(test)]
mod utgen_tests {
    use super::*;
    use std::fs::{self, File};
    use std::io::Write;
    use std::path::Path;
    use std::env;

    // Tests for path_absolute_form
    #[test]
    fn test_path_absolute_form_with_absolute_path() {
        let abs_path = env::current_dir().unwrap();
        let result = path_absolute_form(&abs_path).unwrap();
        assert_eq!(result, abs_path);
    }

    #[test]
    fn test_path_absolute_form_with_relative_path() {
        let rel_path = Path::new("test_file.txt");
        let result = path_absolute_form(rel_path).unwrap();
        assert!(result.is_absolute());
        assert!(result.ends_with("test_file.txt"));
    }

    #[test]
    fn test_path_absolute_form_with_dot_prefix() {
        let path = Path::new("./test_file.txt");
        let result = path_absolute_form(path).unwrap();
        assert!(result.is_absolute());
        assert!(result.ends_with("test_file.txt"));
    }

    #[test]
    fn test_path_absolute_form_with_nested_relative() {
        let path = Path::new("foo/bar/baz.txt");
        let result = path_absolute_form(path).unwrap();
        assert!(result.is_absolute());
        assert!(result.ends_with("foo/bar/baz.txt"));
    }

    // Tests for absolute_path
    #[test]
    fn test_absolute_path_with_absolute_path() {
        let abs_path = env::current_dir().unwrap();
        let result = absolute_path(&abs_path).unwrap();
        assert!(result.is_absolute());
    }

    #[test]
    fn test_absolute_path_with_relative_path() {
        let rel_path = Path::new("test_file.txt");
        let result = absolute_path(rel_path).unwrap();
        assert!(result.is_absolute());
        assert!(result.ends_with("test_file.txt"));
    }

    #[test]
    fn test_absolute_path_with_dot_prefix() {
        let path = Path::new("./test_dir");
        let result = absolute_path(path).unwrap();
        assert!(result.is_absolute());
        assert!(result.ends_with("test_dir"));
    }

    // Tests for is_existing_directory
    #[test]
    fn test_is_existing_directory_with_existing_dir() {
        let temp_dir = env::temp_dir();
        assert!(is_existing_directory(&temp_dir));
    }

    #[test]
    fn test_is_existing_directory_with_non_existing() {
        let non_existing = Path::new("/this/path/should/not/exist/ever/12345");
        assert!(!is_existing_directory(non_existing));
    }

    #[test]
    fn test_is_existing_directory_with_file() {
        // Create a temporary file
        let temp_dir = env::temp_dir();
        let temp_file = temp_dir.join("utgen_test_file.txt");
        let _ = File::create(&temp_file);

        assert!(!is_existing_directory(&temp_file));

        // Cleanup
        let _ = fs::remove_file(&temp_file);
    }

    #[test]
    fn test_is_existing_directory_with_current_dir() {
        // Test with "." - should return true if CWD exists
        let current = Path::new(".");
        let result = is_existing_directory(current);
        // This may be true or false depending on whether CWD has been deleted
        // but the function should not panic
        let _ = result;
    }

    // Tests for is_empty with directories
    #[test]
    fn test_is_empty_with_empty_directory() {
        let temp_dir = env::temp_dir().join("utgen_empty_dir");
        let _ = fs::create_dir(&temp_dir);

        // Create a DirEntry for testing
        // We need to use ignore::WalkBuilder to create a proper DirEntry
        use ignore::WalkBuilder;

        let mut found = false;
        for entry in WalkBuilder::new(&temp_dir).max_depth(Some(0)).build() {
            if let Ok(e) = entry {
                let dir_entry = crate::dir_entry::DirEntry::normal(e);
                if dir_entry.path() == temp_dir {
                    assert!(is_empty(&dir_entry));
                    found = true;
                    break;
                }
            }
        }

        // Cleanup
        let _ = fs::remove_dir(&temp_dir);

        if !found {
            // If we couldn't create the test, just skip
            eprintln!("Warning: Could not test is_empty with empty directory");
        }
    }

    #[test]
    fn test_is_empty_with_non_empty_directory() {
        let temp_dir = env::temp_dir().join("utgen_non_empty_dir");
        let _ = fs::create_dir(&temp_dir);
        let temp_file = temp_dir.join("file.txt");
        let _ = File::create(&temp_file);

        use ignore::WalkBuilder;

        for entry in WalkBuilder::new(&temp_dir).max_depth(Some(0)).build() {
            if let Ok(e) = entry {
                let dir_entry = crate::dir_entry::DirEntry::normal(e);
                if dir_entry.path() == temp_dir {
                    assert!(!is_empty(&dir_entry));
                    break;
                }
            }
        }

        // Cleanup
        let _ = fs::remove_file(&temp_file);
        let _ = fs::remove_dir(&temp_dir);
    }

    #[test]
    fn test_is_empty_with_empty_file() {
        let temp_dir = env::temp_dir();
        let temp_file = temp_dir.join("utgen_empty_file.txt");
        File::create(&temp_file).unwrap();

        use ignore::WalkBuilder;

        for entry in WalkBuilder::new(&temp_file).build() {
            if let Ok(e) = entry {
                let dir_entry = crate::dir_entry::DirEntry::normal(e);
                if dir_entry.path() == temp_file {
                    assert!(is_empty(&dir_entry));
                    break;
                }
            }
        }

        // Cleanup
        let _ = fs::remove_file(&temp_file);
    }

    #[test]
    fn test_is_empty_with_non_empty_file() {
        let temp_dir = env::temp_dir();
        let temp_file = temp_dir.join("utgen_non_empty_file.txt");
        let mut file = File::create(&temp_file).unwrap();
        file.write_all(b"Hello, world!").unwrap();
        drop(file);

        use ignore::WalkBuilder;

        for entry in WalkBuilder::new(&temp_file).build() {
            if let Ok(e) = entry {
                let dir_entry = crate::dir_entry::DirEntry::normal(e);
                if dir_entry.path() == temp_file {
                    assert!(!is_empty(&dir_entry));
                    break;
                }
            }
        }

        // Cleanup
        let _ = fs::remove_file(&temp_file);
    }

    // Tests for platform-specific functions
    #[cfg(unix)]
    #[test]
    fn test_is_block_device_with_regular_file() {
        let temp_file = env::temp_dir().join("utgen_regular_file.txt");
        File::create(&temp_file).unwrap();

        let metadata = fs::metadata(&temp_file).unwrap();
        let file_type = metadata.file_type();

        assert!(!is_block_device(file_type));

        let _ = fs::remove_file(&temp_file);
    }

    #[cfg(unix)]
    #[test]
    fn test_is_char_device_with_regular_file() {
        let temp_file = env::temp_dir().join("utgen_regular_file2.txt");
        File::create(&temp_file).unwrap();

        let metadata = fs::metadata(&temp_file).unwrap();
        let file_type = metadata.file_type();

        assert!(!is_char_device(file_type));

        let _ = fs::remove_file(&temp_file);
    }

    #[cfg(unix)]
    #[test]
    fn test_is_socket_with_regular_file() {
        let temp_file = env::temp_dir().join("utgen_regular_file3.txt");
        File::create(&temp_file).unwrap();

        let metadata = fs::metadata(&temp_file).unwrap();
        let file_type = metadata.file_type();

        assert!(!is_socket(file_type));

        let _ = fs::remove_file(&temp_file);
    }

    #[cfg(unix)]
    #[test]
    fn test_is_pipe_with_regular_file() {
        let temp_file = env::temp_dir().join("utgen_regular_file4.txt");
        File::create(&temp_file).unwrap();

        let metadata = fs::metadata(&temp_file).unwrap();
        let file_type = metadata.file_type();

        assert!(!is_pipe(file_type));

        let _ = fs::remove_file(&temp_file);
    }

    #[cfg(windows)]
    #[test]
    fn test_is_block_device_windows_always_false() {
        let temp_file = env::temp_dir().join("utgen_windows_file.txt");
        File::create(&temp_file).unwrap();

        let metadata = fs::metadata(&temp_file).unwrap();
        let file_type = metadata.file_type();

        assert!(!is_block_device(file_type));

        let _ = fs::remove_file(&temp_file);
    }

    #[cfg(windows)]
    #[test]
    fn test_is_char_device_windows_always_false() {
        let temp_file = env::temp_dir().join("utgen_windows_file2.txt");
        File::create(&temp_file).unwrap();

        let metadata = fs::metadata(&temp_file).unwrap();
        let file_type = metadata.file_type();

        assert!(!is_char_device(file_type));

        let _ = fs::remove_file(&temp_file);
    }

    #[cfg(windows)]
    #[test]
    fn test_is_socket_windows_always_false() {
        let temp_file = env::temp_dir().join("utgen_windows_file3.txt");
        File::create(&temp_file).unwrap();

        let metadata = fs::metadata(&temp_file).unwrap();
        let file_type = metadata.file_type();

        assert!(!is_socket(file_type));

        let _ = fs::remove_file(&temp_file);
    }

    #[cfg(windows)]
    #[test]
    fn test_is_pipe_windows_always_false() {
        let temp_file = env::temp_dir().join("utgen_windows_file4.txt");
        File::create(&temp_file).unwrap();

        let metadata = fs::metadata(&temp_file).unwrap();
        let file_type = metadata.file_type();

        assert!(!is_pipe(file_type));

        let _ = fs::remove_file(&temp_file);
    }

    // Tests for osstr_to_bytes
    #[test]
    fn test_osstr_to_bytes_simple_string() {
        use std::ffi::OsStr;
        let input = OsStr::new("hello");
        let result = osstr_to_bytes(input);
        assert_eq!(&*result, b"hello");
    }

    #[test]
    fn test_osstr_to_bytes_empty_string() {
        use std::ffi::OsStr;
        let input = OsStr::new("");
        let result = osstr_to_bytes(input);
        assert_eq!(&*result, b"");
    }

    #[test]
    fn test_osstr_to_bytes_with_special_chars() {
        use std::ffi::OsStr;
        let input = OsStr::new("hello_world-123");
        let result = osstr_to_bytes(input);
        assert_eq!(&*result, b"hello_world-123");
    }

    #[test]
    fn test_osstr_to_bytes_with_unicode() {
        use std::ffi::OsStr;
        let input = OsStr::new("hello🦀");
        let result = osstr_to_bytes(input);
        assert_eq!(&*result, "hello🦀".as_bytes());
    }

    // Additional tests for strip_current_dir
    #[test]
    fn test_strip_current_dir_with_absolute_path() {
        let abs_path = Path::new("/absolute/path");
        assert_eq!(strip_current_dir(abs_path), abs_path);
    }

    #[test]
    fn test_strip_current_dir_with_dot_only() {
        let path = Path::new(".");
        assert_eq!(strip_current_dir(path), Path::new(""));
    }

    #[test]
    fn test_strip_current_dir_with_double_dot() {
        let path = Path::new("../parent");
        assert_eq!(strip_current_dir(path), path);
    }

    // Tests for default_path_separator
    #[test]
    fn test_default_path_separator_basic() {
        // This test just ensures the function doesn't panic
        let result = default_path_separator();
        // Result depends on platform and environment variables
        if cfg!(windows) {
            // On Windows, it might return Some("/") if MSYSTEM is set
            match result {
                Some(sep) => assert_eq!(sep, "/"),
                None => {}, // MSYSTEM not set or empty
            }
        } else {
            // On non-Windows, should always return None
            assert_eq!(result, None);
        }
    }

    #[cfg(windows)]
    #[test]
    fn test_default_path_separator_with_msystem() {
        // Save original value
        let original = env::var("MSYSTEM").ok();

        // Test with MSYSTEM set
        env::set_var("MSYSTEM", "MINGW64");
        assert_eq!(default_path_separator(), Some("/".to_owned()));

        // Test with MSYSTEM empty
        env::set_var("MSYSTEM", "");
        assert_eq!(default_path_separator(), None);

        // Restore original value
        match original {
            Some(val) => env::set_var("MSYSTEM", val),
            None => env::remove_var("MSYSTEM"),
        }
    }

    #[cfg(not(windows))]
    #[test]
    fn test_default_path_separator_non_windows() {
        assert_eq!(default_path_separator(), None);
    }
}
