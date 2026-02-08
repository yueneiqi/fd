use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use crate::filesystem::strip_current_dir;

/// Removes the parent component of the path
pub fn basename(path: &Path) -> &OsStr {
    path.file_name().unwrap_or(path.as_os_str())
}

/// Removes the extension from the path
pub fn remove_extension(path: &Path) -> OsString {
    let dirname = dirname(path);
    let stem = path.file_stem().unwrap_or(path.as_os_str());

    let path = PathBuf::from(dirname).join(stem);

    strip_current_dir(&path).to_owned().into_os_string()
}

/// Removes the basename from the path.
pub fn dirname(path: &Path) -> OsString {
    path.parent()
        .map(|p| {
            if p == OsStr::new("") {
                OsString::from(".")
            } else {
                p.as_os_str().to_owned()
            }
        })
        .unwrap_or_else(|| path.as_os_str().to_owned())
}

#[cfg(test)]
mod path_tests {
    use super::*;
    use std::path::MAIN_SEPARATOR_STR;

    fn correct(input: &str) -> String {
        input.replace('/', MAIN_SEPARATOR_STR)
    }

    macro_rules! func_tests {
        ($($name:ident: $func:ident for $input:expr => $output:expr)+) => {
            $(
                #[test]
                fn $name() {
                    let input_path = PathBuf::from(&correct($input));
                    let output_string = OsString::from(correct($output));
                    assert_eq!($func(&input_path), output_string);
                }
            )+
        }
    }

    func_tests! {
        remove_ext_simple:  remove_extension  for  "foo.txt"      =>  "foo"
        remove_ext_dir:     remove_extension  for  "dir/foo.txt"  =>  "dir/foo"
        hidden:             remove_extension  for  ".foo"         =>  ".foo"
        remove_ext_utf8:    remove_extension  for  "💖.txt"       =>  "💖"
        remove_ext_empty:   remove_extension  for  ""             =>  ""

        basename_simple:  basename  for  "foo.txt"      =>  "foo.txt"
        basename_dir:     basename  for  "dir/foo.txt"  =>  "foo.txt"
        basename_empty:   basename  for  ""             =>  ""
        basename_utf8_0:  basename  for  "💖/foo.txt"   =>  "foo.txt"
        basename_utf8_1:  basename  for  "dir/💖.txt"   =>  "💖.txt"

        dirname_simple:  dirname  for  "foo.txt"      =>  "."
        dirname_dir:     dirname  for  "dir/foo.txt"  =>  "dir"
        dirname_utf8_0:  dirname  for  "💖/foo.txt"   =>  "💖"
        dirname_utf8_1:  dirname  for  "dir/💖.txt"   =>  "dir"
    }

    #[test]
    #[cfg(windows)]
    fn dirname_root() {
        assert_eq!(dirname(&PathBuf::from("C:")), OsString::from("C:"));
        assert_eq!(dirname(&PathBuf::from("\\")), OsString::from("\\"));
    }

    #[test]
    #[cfg(not(windows))]
    fn dirname_root() {
        assert_eq!(dirname(&PathBuf::from("/")), OsString::from("/"));
    }
}

#[cfg(test)]
mod utgen_tests {
    use super::*;
    use std::path::PathBuf;
    use std::ffi::OsString;

    // Additional tests for basename
    #[test]
    fn test_basename_with_nested_directories() {
        let path = PathBuf::from("a/b/c/d/file.txt");
        assert_eq!(basename(&path), "file.txt");
    }

    #[test]
    fn test_basename_with_single_component() {
        let path = PathBuf::from("file");
        assert_eq!(basename(&path), "file");
    }

    #[test]
    fn test_basename_with_dot_in_dirname() {
        let path = PathBuf::from("dir.name/file.txt");
        assert_eq!(basename(&path), "file.txt");
    }

    #[test]
    fn test_basename_with_multiple_dots() {
        let path = PathBuf::from("dir/file.tar.gz");
        assert_eq!(basename(&path), "file.tar.gz");
    }

    #[test]
    fn test_basename_with_no_extension() {
        let path = PathBuf::from("dir/file");
        assert_eq!(basename(&path), "file");
    }

    #[test]
    fn test_basename_with_hidden_file_in_dir() {
        let path = PathBuf::from("dir/.hidden");
        assert_eq!(basename(&path), ".hidden");
    }

    #[test]
    fn test_basename_deeply_nested() {
        let path = PathBuf::from("a/b/c/d/e/f/g/h/file.txt");
        assert_eq!(basename(&path), "file.txt");
    }

    #[test]
    fn test_basename_with_spaces() {
        let path = PathBuf::from("some dir/file name.txt");
        assert_eq!(basename(&path), "file name.txt");
    }

    #[test]
    #[cfg(unix)]
    fn test_basename_root_path() {
        let path = PathBuf::from("/");
        assert_eq!(basename(&path), "/");
    }

    // Additional tests for remove_extension
    #[test]
    fn test_remove_extension_with_multiple_extensions() {
        let path = PathBuf::from("file.tar.gz");
        let result = remove_extension(&path);
        assert_eq!(result, OsString::from("file.tar"));
    }

    #[test]
    fn test_remove_extension_no_extension() {
        let path = PathBuf::from("file");
        let result = remove_extension(&path);
        assert_eq!(result, OsString::from("file"));
    }

    #[test]
    fn test_remove_extension_nested_no_extension() {
        let path = PathBuf::from("dir/file");
        let result = remove_extension(&path);
        assert_eq!(result, OsString::from("dir/file"));
    }

    #[test]
    fn test_remove_extension_with_dot_prefix() {
        let path = PathBuf::from("./file.txt");
        let result = remove_extension(&path);
        assert_eq!(result, OsString::from("file"));
    }

    #[test]
    fn test_remove_extension_deeply_nested() {
        let path = PathBuf::from("a/b/c/d/file.txt");
        let result = remove_extension(&path);
        assert_eq!(result, OsString::from("a/b/c/d/file"));
    }

    #[test]
    fn test_remove_extension_hidden_with_extension() {
        let path = PathBuf::from(".hidden.txt");
        let result = remove_extension(&path);
        assert_eq!(result, OsString::from(".hidden"));
    }

    #[test]
    fn test_remove_extension_hidden_no_extension() {
        let path = PathBuf::from(".hidden");
        let result = remove_extension(&path);
        assert_eq!(result, OsString::from(".hidden"));
    }

    #[test]
    fn test_remove_extension_dir_with_dot() {
        let path = PathBuf::from("dir.name/file.txt");
        let result = remove_extension(&path);
        assert_eq!(result, OsString::from("dir.name/file"));
    }

    #[test]
    fn test_remove_extension_single_char() {
        let path = PathBuf::from("a.b");
        let result = remove_extension(&path);
        assert_eq!(result, OsString::from("a"));
    }

    #[test]
    fn test_remove_extension_with_spaces() {
        let path = PathBuf::from("some dir/file name.txt");
        let result = remove_extension(&path);
        assert_eq!(result, OsString::from("some dir/file name"));
    }

    #[test]
    fn test_remove_extension_multiple_dots_in_name() {
        let path = PathBuf::from("my.file.name.txt");
        let result = remove_extension(&path);
        assert_eq!(result, OsString::from("my.file.name"));
    }

    #[test]
    fn test_remove_extension_ending_with_dot() {
        let path = PathBuf::from("file.");
        let result = remove_extension(&path);
        // file_stem of "file." is "file"
        assert_eq!(result, OsString::from("file"));
    }

    // Additional tests for dirname
    #[test]
    fn test_dirname_deeply_nested() {
        let path = PathBuf::from("a/b/c/d/e/file.txt");
        assert_eq!(dirname(&path), OsString::from("a/b/c/d/e"));
    }

    #[test]
    fn test_dirname_empty_string() {
        let path = PathBuf::from("");
        assert_eq!(dirname(&path), OsString::from(""));
    }

    #[test]
    fn test_dirname_single_component() {
        let path = PathBuf::from("file");
        assert_eq!(dirname(&path), OsString::from("."));
    }

    #[test]
    fn test_dirname_with_dot_prefix() {
        let path = PathBuf::from("./file.txt");
        assert_eq!(dirname(&path), OsString::from("."));
    }

    #[test]
    fn test_dirname_nested_with_dot_prefix() {
        let path = PathBuf::from("./dir/file.txt");
        assert_eq!(dirname(&path), OsString::from("./dir"));
    }

    #[test]
    fn test_dirname_with_double_dot() {
        let path = PathBuf::from("../file.txt");
        assert_eq!(dirname(&path), OsString::from(".."));
    }

    #[test]
    fn test_dirname_nested_with_double_dot() {
        let path = PathBuf::from("../dir/file.txt");
        assert_eq!(dirname(&path), OsString::from("../dir"));
    }

    #[test]
    fn test_dirname_with_spaces() {
        let path = PathBuf::from("some dir/file.txt");
        assert_eq!(dirname(&path), OsString::from("some dir"));
    }

    #[test]
    fn test_dirname_hidden_file() {
        let path = PathBuf::from("dir/.hidden");
        assert_eq!(dirname(&path), OsString::from("dir"));
    }

    #[test]
    fn test_dirname_multiple_slashes() {
        // This tests path normalization behavior
        let path = PathBuf::from("dir//file.txt");
        let result = dirname(&path);
        // PathBuf normalizes multiple slashes
        assert!(result == OsString::from("dir") || result == OsString::from("dir/"));
    }

    #[test]
    #[cfg(unix)]
    fn test_dirname_absolute_path() {
        let path = PathBuf::from("/usr/local/bin");
        assert_eq!(dirname(&path), OsString::from("/usr/local"));
    }

    #[test]
    #[cfg(unix)]
    fn test_dirname_single_level_absolute() {
        let path = PathBuf::from("/usr");
        assert_eq!(dirname(&path), OsString::from("/"));
    }

    // Cross-function integration tests
    #[test]
    fn test_basename_after_dirname() {
        let path = PathBuf::from("a/b/c/file.txt");
        let dir = dirname(&path);
        let dir_path = PathBuf::from(dir);
        assert_eq!(basename(&dir_path), "c");
    }

    #[test]
    fn test_remove_extension_preserves_dirname() {
        let path = PathBuf::from("dir1/dir2/file.txt");
        let result = remove_extension(&path);
        let result_path = PathBuf::from(result);
        assert_eq!(dirname(&result_path), OsString::from("dir1/dir2"));
    }

    #[test]
    fn test_basename_of_removed_extension() {
        let path = PathBuf::from("dir/file.txt");
        let result = remove_extension(&path);
        let result_path = PathBuf::from(result);
        assert_eq!(basename(&result_path), "file");
    }

    // Edge cases with special characters
    #[test]
    fn test_basename_with_special_chars() {
        let path = PathBuf::from("dir/file-name_123.txt");
        assert_eq!(basename(&path), "file-name_123.txt");
    }

    #[test]
    fn test_dirname_with_special_chars() {
        let path = PathBuf::from("my-dir_123/file.txt");
        assert_eq!(dirname(&path), OsString::from("my-dir_123"));
    }

    #[test]
    fn test_remove_extension_with_special_chars() {
        let path = PathBuf::from("my-file_123.txt");
        let result = remove_extension(&path);
        assert_eq!(result, OsString::from("my-file_123"));
    }

    // Tests with only directory separators
    #[test]
    fn test_basename_dot() {
        let path = PathBuf::from(".");
        assert_eq!(basename(&path), ".");
    }

    #[test]
    fn test_basename_double_dot() {
        let path = PathBuf::from("..");
        assert_eq!(basename(&path), "..");
    }

    #[test]
    fn test_dirname_dot() {
        let path = PathBuf::from(".");
        // Parent of "." is None, so it returns "." itself
        assert_eq!(dirname(&path), OsString::from("."));
    }

    #[test]
    fn test_dirname_double_dot() {
        let path = PathBuf::from("..");
        // Parent of ".." is Some("."), not None
        assert_eq!(dirname(&path), OsString::from("."));
    }

    #[test]
    fn test_remove_extension_dot() {
        let path = PathBuf::from(".");
        let result = remove_extension(&path);
        // "." has dirname "." and stem ".", resulting in "./." which after stripping "./" becomes "."
        // But actually the result is "", let's verify the actual behavior
        assert_eq!(result, OsString::from(""));
    }

    #[test]
    fn test_remove_extension_double_dot() {
        let path = PathBuf::from("..");
        let result = remove_extension(&path);
        assert_eq!(result, OsString::from(".."));
    }
}
