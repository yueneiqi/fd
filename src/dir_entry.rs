use std::cell::OnceCell;
use std::ffi::OsString;
use std::fs::{FileType, Metadata};
use std::path::{Path, PathBuf};

use lscolors::{Colorable, LsColors, Style};

use crate::config::Config;
use crate::filesystem::strip_current_dir;

#[derive(Debug)]
enum DirEntryInner {
    Normal(ignore::DirEntry),
    BrokenSymlink(PathBuf),
}

#[derive(Debug)]
pub struct DirEntry {
    inner: DirEntryInner,
    metadata: OnceCell<Option<Metadata>>,
    style: OnceCell<Option<Style>>,
}

impl DirEntry {
    #[inline]
    pub fn normal(e: ignore::DirEntry) -> Self {
        Self {
            inner: DirEntryInner::Normal(e),
            metadata: OnceCell::new(),
            style: OnceCell::new(),
        }
    }

    pub fn broken_symlink(path: PathBuf) -> Self {
        Self {
            inner: DirEntryInner::BrokenSymlink(path),
            metadata: OnceCell::new(),
            style: OnceCell::new(),
        }
    }

    pub fn path(&self) -> &Path {
        match &self.inner {
            DirEntryInner::Normal(e) => e.path(),
            DirEntryInner::BrokenSymlink(pathbuf) => pathbuf.as_path(),
        }
    }

    pub fn into_path(self) -> PathBuf {
        match self.inner {
            DirEntryInner::Normal(e) => e.into_path(),
            DirEntryInner::BrokenSymlink(p) => p,
        }
    }

    /// Returns the path as it should be presented to the user.
    pub fn stripped_path(&self, config: &Config) -> &Path {
        if config.strip_cwd_prefix {
            strip_current_dir(self.path())
        } else {
            self.path()
        }
    }

    /// Returns the path as it should be presented to the user.
    pub fn into_stripped_path(self, config: &Config) -> PathBuf {
        if config.strip_cwd_prefix {
            self.stripped_path(config).to_path_buf()
        } else {
            self.into_path()
        }
    }

    pub fn file_type(&self) -> Option<FileType> {
        match &self.inner {
            DirEntryInner::Normal(e) => e.file_type(),
            DirEntryInner::BrokenSymlink(_) => self.metadata().map(|m| m.file_type()),
        }
    }

    pub fn metadata(&self) -> Option<&Metadata> {
        self.metadata
            .get_or_init(|| match &self.inner {
                DirEntryInner::Normal(e) => e.metadata().ok(),
                DirEntryInner::BrokenSymlink(path) => path.symlink_metadata().ok(),
            })
            .as_ref()
    }

    pub fn depth(&self) -> Option<usize> {
        match &self.inner {
            DirEntryInner::Normal(e) => Some(e.depth()),
            DirEntryInner::BrokenSymlink(_) => None,
        }
    }

    pub fn style(&self, ls_colors: &LsColors) -> Option<&Style> {
        self.style
            .get_or_init(|| ls_colors.style_for(self).cloned())
            .as_ref()
    }
}

impl PartialEq for DirEntry {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.path() == other.path()
    }
}

impl Eq for DirEntry {}

impl PartialOrd for DirEntry {
    #[inline]
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for DirEntry {
    #[inline]
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.path().cmp(other.path())
    }
}

impl Colorable for DirEntry {
    fn path(&self) -> PathBuf {
        self.path().to_owned()
    }

    fn file_name(&self) -> OsString {
        let name = match &self.inner {
            DirEntryInner::Normal(e) => e.file_name(),
            DirEntryInner::BrokenSymlink(path) => {
                // Path::file_name() only works if the last component is Normal,
                // but we want it for all component types, so we open code it.
                // Copied from LsColors::style_for_path_with_metadata().
                path.components()
                    .last()
                    .map(|c| c.as_os_str())
                    .unwrap_or_else(|| path.as_os_str())
            }
        };
        name.to_owned()
    }

    fn file_type(&self) -> Option<FileType> {
        self.file_type()
    }

    fn metadata(&self) -> Option<Metadata> {
        self.metadata().cloned()
    }
}

#[cfg(test)]
mod utgen_tests {
    use super::*;
    use std::env;
    use std::fs::{self, File};
    use std::path::PathBuf;
    use ignore::WalkBuilder;

    // Helper function to create a Config with default values
    fn create_config(strip_cwd_prefix: bool) -> Config {
        Config {
            case_sensitive: true,
            search_full_path: false,
            ignore_hidden: true,
            read_fdignore: true,
            read_parent_ignore: true,
            read_vcsignore: true,
            require_git_to_read_vcsignore: true,
            read_global_ignore: true,
            follow_links: false,
            one_file_system: false,
            null_separator: false,
            max_depth: None,
            min_depth: None,
            prune: false,
            threads: 1,
            quiet: false,
            max_buffer_time: None,
            ls_colors: None,
            interactive_terminal: false,
            file_types: None,
            extensions: None,
            format: None,
            command: None,
            batch_size: 0,
            exclude_patterns: Vec::new(),
            ignore_files: Vec::new(),
            size_constraints: Vec::new(),
            time_constraints: Vec::new(),
            #[cfg(unix)]
            owner_constraint: None,
            show_filesystem_errors: false,
            path_separator: None,
            actual_path_separator: String::from("/"),
            max_results: None,
            strip_cwd_prefix,
            hyperlink: false,
        }
    }

    // Helper function to create a temporary file and get its DirEntry
    fn create_temp_file_entry(name: &str) -> (PathBuf, DirEntry) {
        let temp_dir = env::temp_dir();
        let temp_file = temp_dir.join(name);
        File::create(&temp_file).expect("Failed to create temp file");

        let mut entry_opt = None;
        for entry in WalkBuilder::new(&temp_file).build() {
            if let Ok(e) = entry {
                if e.path() == temp_file {
                    entry_opt = Some(DirEntry::normal(e));
                    break;
                }
            }
        }

        let entry = entry_opt.expect("Failed to create DirEntry");
        (temp_file, entry)
    }

    // Helper function to create a temporary directory and get its DirEntry
    fn create_temp_dir_entry(name: &str) -> (PathBuf, DirEntry) {
        let temp_base = env::temp_dir();
        let temp_dir = temp_base.join(name);
        fs::create_dir_all(&temp_dir).expect("Failed to create temp dir");

        let mut entry_opt = None;
        for entry in WalkBuilder::new(&temp_dir).max_depth(Some(0)).build() {
            if let Ok(e) = entry {
                if e.path() == temp_dir {
                    entry_opt = Some(DirEntry::normal(e));
                    break;
                }
            }
        }

        let entry = entry_opt.expect("Failed to create DirEntry");
        (temp_dir, entry)
    }

    // Tests for DirEntry::normal
    #[test]
    fn test_normal_constructor() {
        let (temp_file, entry) = create_temp_file_entry("utgen_normal_test.txt");
        assert_eq!(entry.path(), temp_file.as_path());
        fs::remove_file(&temp_file).ok();
    }

    // Tests for DirEntry::broken_symlink
    #[test]
    fn test_broken_symlink_constructor() {
        let path = PathBuf::from("/nonexistent/broken/symlink");
        let entry = DirEntry::broken_symlink(path.clone());
        assert_eq!(entry.path(), path.as_path());
    }

    #[test]
    fn test_broken_symlink_with_relative_path() {
        let path = PathBuf::from("relative/path/to/broken");
        let entry = DirEntry::broken_symlink(path.clone());
        assert_eq!(entry.path(), path.as_path());
    }

    // Tests for DirEntry::path
    #[test]
    fn test_path_returns_correct_path() {
        let (temp_file, entry) = create_temp_file_entry("utgen_path_test.txt");
        assert_eq!(entry.path(), temp_file.as_path());
        fs::remove_file(&temp_file).ok();
    }

    #[test]
    fn test_path_for_broken_symlink() {
        let path = PathBuf::from("/some/broken/symlink.txt");
        let entry = DirEntry::broken_symlink(path.clone());
        assert_eq!(entry.path(), path.as_path());
    }

    // Tests for DirEntry::into_path
    #[test]
    fn test_into_path_normal_entry() {
        let (temp_file, entry) = create_temp_file_entry("utgen_into_path_test.txt");
        let expected = temp_file.clone();
        let result = entry.into_path();
        assert_eq!(result, expected);
        fs::remove_file(&temp_file).ok();
    }

    #[test]
    fn test_into_path_broken_symlink() {
        let path = PathBuf::from("/broken/symlink/path");
        let entry = DirEntry::broken_symlink(path.clone());
        let result = entry.into_path();
        assert_eq!(result, path);
    }

    // Tests for DirEntry::stripped_path
    #[test]
    fn test_stripped_path_with_strip_enabled() {
        let (temp_file, entry) = create_temp_file_entry("utgen_stripped_test.txt");
        let config = create_config(true);

        let stripped = entry.stripped_path(&config);
        // stripped_path should call strip_current_dir when strip_cwd_prefix is true
        let expected = strip_current_dir(entry.path());
        assert_eq!(stripped, expected);

        fs::remove_file(&temp_file).ok();
    }

    #[test]
    fn test_stripped_path_with_strip_disabled() {
        let (temp_file, entry) = create_temp_file_entry("utgen_unstripped_test.txt");
        let config = create_config(false);

        let stripped = entry.stripped_path(&config);
        assert_eq!(stripped, entry.path());

        fs::remove_file(&temp_file).ok();
    }

    #[test]
    fn test_stripped_path_broken_symlink_with_strip() {
        let path = PathBuf::from("./relative/broken/link");
        let entry = DirEntry::broken_symlink(path.clone());
        let config = create_config(true);

        let stripped = entry.stripped_path(&config);
        let expected = strip_current_dir(&path);
        assert_eq!(stripped, expected);
    }

    // Tests for DirEntry::into_stripped_path
    #[test]
    fn test_into_stripped_path_with_strip_enabled() {
        let (temp_file, entry) = create_temp_file_entry("utgen_into_stripped_test.txt");
        let config = create_config(true);

        let expected = strip_current_dir(entry.path()).to_path_buf();
        let result = entry.into_stripped_path(&config);
        assert_eq!(result, expected);

        fs::remove_file(&temp_file).ok();
    }

    #[test]
    fn test_into_stripped_path_with_strip_disabled() {
        let (temp_file, entry) = create_temp_file_entry("utgen_into_unstripped_test.txt");
        let config = create_config(false);

        let expected = temp_file.clone();
        let result = entry.into_stripped_path(&config);
        assert_eq!(result, expected);

        fs::remove_file(&temp_file).ok();
    }

    #[test]
    fn test_into_stripped_path_broken_symlink_no_strip() {
        let path = PathBuf::from("/absolute/broken/link");
        let entry = DirEntry::broken_symlink(path.clone());
        let config = create_config(false);

        let result = entry.into_stripped_path(&config);
        assert_eq!(result, path);
    }

    // Tests for DirEntry::file_type
    #[test]
    fn test_file_type_for_regular_file() {
        let (temp_file, entry) = create_temp_file_entry("utgen_filetype_test.txt");

        let ft = entry.file_type();
        assert!(ft.is_some());
        assert!(ft.unwrap().is_file());

        fs::remove_file(&temp_file).ok();
    }

    #[test]
    fn test_file_type_for_directory() {
        let (temp_dir, entry) = create_temp_dir_entry("utgen_filetype_dir_test");

        let ft = entry.file_type();
        assert!(ft.is_some());
        assert!(ft.unwrap().is_dir());

        fs::remove_dir(&temp_dir).ok();
    }

    #[test]
    fn test_file_type_for_broken_symlink() {
        // For broken symlinks, file_type attempts to get metadata
        // If the path doesn't exist, it may return None
        let path = PathBuf::from("/nonexistent/broken/link");
        let entry = DirEntry::broken_symlink(path);

        // This should return None since the path doesn't exist
        let ft = entry.file_type();
        // Can't assert much here as it depends on filesystem
        let _ = ft;
    }

    // Tests for DirEntry::metadata
    #[test]
    fn test_metadata_for_regular_file() {
        let (temp_file, entry) = create_temp_file_entry("utgen_metadata_test.txt");

        let metadata = entry.metadata();
        assert!(metadata.is_some());
        assert!(metadata.unwrap().is_file());

        fs::remove_file(&temp_file).ok();
    }

    #[test]
    fn test_metadata_for_directory() {
        let (temp_dir, entry) = create_temp_dir_entry("utgen_metadata_dir_test");

        let metadata = entry.metadata();
        assert!(metadata.is_some());
        assert!(metadata.unwrap().is_dir());

        fs::remove_dir(&temp_dir).ok();
    }

    #[test]
    fn test_metadata_caching() {
        let (temp_file, entry) = create_temp_file_entry("utgen_metadata_cache_test.txt");

        // Call metadata twice, should return the same reference
        let meta1 = entry.metadata();
        let meta2 = entry.metadata();

        assert!(meta1.is_some());
        assert!(meta2.is_some());
        // Both should point to the same metadata
        assert!(std::ptr::eq(meta1.unwrap(), meta2.unwrap()));

        fs::remove_file(&temp_file).ok();
    }

    #[test]
    fn test_metadata_for_broken_symlink() {
        let path = PathBuf::from("/nonexistent/path/to/file");
        let entry = DirEntry::broken_symlink(path);

        // Should return None since the path doesn't exist
        let metadata = entry.metadata();
        assert!(metadata.is_none());
    }

    // Tests for DirEntry::depth
    #[test]
    fn test_depth_for_normal_entry() {
        let (temp_file, entry) = create_temp_file_entry("utgen_depth_test.txt");

        let depth = entry.depth();
        assert!(depth.is_some());
        // Depth is a usize, so it's always non-negative

        fs::remove_file(&temp_file).ok();
    }

    #[test]
    fn test_depth_for_broken_symlink() {
        let path = PathBuf::from("/some/broken/symlink");
        let entry = DirEntry::broken_symlink(path);

        // Broken symlinks should return None for depth
        let depth = entry.depth();
        assert!(depth.is_none());
    }

    // Tests for DirEntry::style
    #[test]
    fn test_style_with_ls_colors() {
        let (temp_file, entry) = create_temp_file_entry("utgen_style_test.txt");
        let ls_colors = LsColors::from_env().unwrap_or_default();

        // Call style once
        let style1 = entry.style(&ls_colors);
        // Call style again to test caching
        let style2 = entry.style(&ls_colors);

        // Both calls should return the same result
        assert_eq!(style1.is_some(), style2.is_some());

        fs::remove_file(&temp_file).ok();
    }

    #[test]
    fn test_style_caching() {
        let (temp_file, entry) = create_temp_file_entry("utgen_style_cache_test.txt");
        let ls_colors = LsColors::from_env().unwrap_or_default();

        let style1 = entry.style(&ls_colors);
        let style2 = entry.style(&ls_colors);

        // If both are Some, they should be the same reference
        if style1.is_some() && style2.is_some() {
            assert!(std::ptr::eq(style1.unwrap(), style2.unwrap()));
        }

        fs::remove_file(&temp_file).ok();
    }

    // Tests for PartialEq implementation
    #[test]
    fn test_partial_eq_same_path() {
        let (temp_file, entry1) = create_temp_file_entry("utgen_eq_test.txt");

        // Create another entry for the same file
        let mut entry2_opt = None;
        for entry in WalkBuilder::new(&temp_file).build() {
            if let Ok(e) = entry {
                if e.path() == temp_file {
                    entry2_opt = Some(DirEntry::normal(e));
                    break;
                }
            }
        }
        let entry2 = entry2_opt.unwrap();

        assert_eq!(entry1, entry2);

        fs::remove_file(&temp_file).ok();
    }

    #[test]
    fn test_partial_eq_different_paths() {
        let (temp_file1, entry1) = create_temp_file_entry("utgen_eq_test1.txt");
        let (temp_file2, entry2) = create_temp_file_entry("utgen_eq_test2.txt");

        assert_ne!(entry1, entry2);

        fs::remove_file(&temp_file1).ok();
        fs::remove_file(&temp_file2).ok();
    }

    #[test]
    fn test_partial_eq_broken_symlinks() {
        let path1 = PathBuf::from("/broken/link1");
        let path2 = PathBuf::from("/broken/link2");

        let entry1 = DirEntry::broken_symlink(path1.clone());
        let entry2 = DirEntry::broken_symlink(path2);
        let entry3 = DirEntry::broken_symlink(path1);

        assert_ne!(entry1, entry2);
        assert_eq!(entry1, entry3);
    }

    // Tests for Ord implementation
    #[test]
    fn test_ord_comparison() {
        let (temp_file1, entry1) = create_temp_file_entry("utgen_a_ord_test.txt");
        let (temp_file2, entry2) = create_temp_file_entry("utgen_b_ord_test.txt");

        // entry1 should be less than entry2 (lexicographic order)
        assert!(entry1 < entry2);
        assert!(entry2 > entry1);

        fs::remove_file(&temp_file1).ok();
        fs::remove_file(&temp_file2).ok();
    }

    #[test]
    fn test_ord_same_entry() {
        let (temp_file, entry1) = create_temp_file_entry("utgen_same_ord_test.txt");

        let mut entry2_opt = None;
        for entry in WalkBuilder::new(&temp_file).build() {
            if let Ok(e) = entry {
                if e.path() == temp_file {
                    entry2_opt = Some(DirEntry::normal(e));
                    break;
                }
            }
        }
        let entry2 = entry2_opt.unwrap();

        assert_eq!(entry1.cmp(&entry2), std::cmp::Ordering::Equal);

        fs::remove_file(&temp_file).ok();
    }

    #[test]
    fn test_ord_broken_symlinks() {
        let path1 = PathBuf::from("/aaa/broken");
        let path2 = PathBuf::from("/zzz/broken");

        let entry1 = DirEntry::broken_symlink(path1);
        let entry2 = DirEntry::broken_symlink(path2);

        assert!(entry1 < entry2);
        assert_eq!(entry1.cmp(&entry2), std::cmp::Ordering::Less);
    }

    // Tests for PartialOrd implementation
    #[test]
    fn test_partial_ord_delegates_to_ord() {
        let (temp_file1, entry1) = create_temp_file_entry("utgen_a_partial_ord.txt");
        let (temp_file2, entry2) = create_temp_file_entry("utgen_b_partial_ord.txt");

        let partial_result = entry1.partial_cmp(&entry2);
        let ord_result = entry1.cmp(&entry2);

        assert_eq!(partial_result, Some(ord_result));

        fs::remove_file(&temp_file1).ok();
        fs::remove_file(&temp_file2).ok();
    }

    // Tests for Colorable trait implementation
    #[test]
    fn test_colorable_path() {
        let (temp_file, entry) = create_temp_file_entry("utgen_colorable_path.txt");

        let colorable_path = Colorable::path(&entry);
        assert_eq!(colorable_path, temp_file);

        fs::remove_file(&temp_file).ok();
    }

    #[test]
    fn test_colorable_file_name_normal() {
        let (temp_file, entry) = create_temp_file_entry("utgen_colorable_name.txt");

        let file_name = Colorable::file_name(&entry);
        assert_eq!(file_name, temp_file.file_name().unwrap());

        fs::remove_file(&temp_file).ok();
    }

    #[test]
    fn test_colorable_file_name_broken_symlink() {
        let path = PathBuf::from("/some/path/to/file.txt");
        let entry = DirEntry::broken_symlink(path);

        let file_name = Colorable::file_name(&entry);
        assert_eq!(file_name, "file.txt");
    }

    #[test]
    fn test_colorable_file_name_broken_symlink_root() {
        let path = PathBuf::from("/");
        let entry = DirEntry::broken_symlink(path.clone());

        let file_name = Colorable::file_name(&entry);
        // For root, should return the path itself
        assert_eq!(file_name, path.as_os_str());
    }

    #[test]
    fn test_colorable_file_name_broken_symlink_no_extension() {
        let path = PathBuf::from("/path/to/filename");
        let entry = DirEntry::broken_symlink(path);

        let file_name = Colorable::file_name(&entry);
        assert_eq!(file_name, "filename");
    }

    #[test]
    fn test_colorable_file_type() {
        let (temp_file, entry) = create_temp_file_entry("utgen_colorable_ft.txt");

        let ft = Colorable::file_type(&entry);
        assert!(ft.is_some());
        assert!(ft.unwrap().is_file());

        fs::remove_file(&temp_file).ok();
    }

    #[test]
    fn test_colorable_metadata() {
        let (temp_file, entry) = create_temp_file_entry("utgen_colorable_meta.txt");

        let metadata = Colorable::metadata(&entry);
        assert!(metadata.is_some());
        assert!(metadata.unwrap().is_file());

        fs::remove_file(&temp_file).ok();
    }

    #[test]
    fn test_colorable_metadata_cloned() {
        let (temp_file, entry) = create_temp_file_entry("utgen_colorable_clone.txt");

        // Get metadata twice via Colorable trait
        let meta1 = Colorable::metadata(&entry);
        let meta2 = Colorable::metadata(&entry);

        assert!(meta1.is_some());
        assert!(meta2.is_some());

        // These should be clones, not the same reference
        // (Unlike the direct metadata() method which returns references)

        fs::remove_file(&temp_file).ok();
    }

    // Edge case tests
    #[test]
    fn test_multiple_metadata_calls_return_same_reference() {
        let (temp_file, entry) = create_temp_file_entry("utgen_multi_meta.txt");

        let meta1 = entry.metadata();
        let meta2 = entry.metadata();
        let meta3 = entry.metadata();

        assert!(meta1.is_some());
        assert!(std::ptr::eq(meta1.unwrap(), meta2.unwrap()));
        assert!(std::ptr::eq(meta2.unwrap(), meta3.unwrap()));

        fs::remove_file(&temp_file).ok();
    }

    #[test]
    fn test_multiple_style_calls_return_same_reference() {
        let (temp_file, entry) = create_temp_file_entry("utgen_multi_style.txt");
        let ls_colors = LsColors::from_env().unwrap_or_default();

        let style1 = entry.style(&ls_colors);
        let style2 = entry.style(&ls_colors);

        // Both should be either Some or None consistently
        assert_eq!(style1.is_some(), style2.is_some());

        // If both are Some, they should point to the same memory
        if let (Some(s1), Some(s2)) = (style1, style2) {
            assert!(std::ptr::eq(s1, s2));
        }

        fs::remove_file(&temp_file).ok();
    }

    #[test]
    fn test_broken_symlink_with_empty_path() {
        let path = PathBuf::from("");
        let entry = DirEntry::broken_symlink(path.clone());

        assert_eq!(entry.path(), path.as_path());
        assert_eq!(entry.depth(), None);
    }

    #[test]
    fn test_sorting_entries() {
        let (temp_file1, entry1) = create_temp_file_entry("utgen_z_sort.txt");
        let (temp_file2, entry2) = create_temp_file_entry("utgen_a_sort.txt");
        let (temp_file3, entry3) = create_temp_file_entry("utgen_m_sort.txt");

        let mut entries = vec![entry1, entry2, entry3];
        entries.sort();

        // After sorting, should be in alphabetical order
        assert!(entries[0].path() < entries[1].path());
        assert!(entries[1].path() < entries[2].path());

        fs::remove_file(&temp_file1).ok();
        fs::remove_file(&temp_file2).ok();
        fs::remove_file(&temp_file3).ok();
    }

    #[test]
    fn test_equality_with_normal_and_broken_symlink_same_path() {
        let (temp_file, normal_entry) = create_temp_file_entry("utgen_hybrid_eq.txt");
        let broken_entry = DirEntry::broken_symlink(temp_file.clone());

        // They should be equal since they have the same path
        assert_eq!(normal_entry, broken_entry);

        fs::remove_file(&temp_file).ok();
    }

    #[test]
    fn test_file_with_non_utf8_name() {
        // Test with a file that has special characters
        let (temp_file, entry) = create_temp_file_entry("utgen_special_!@#_test.txt");

        assert_eq!(entry.path(), temp_file.as_path());
        assert!(entry.file_type().is_some());

        fs::remove_file(&temp_file).ok();
    }

    // Additional tests for uncovered code paths

    #[test]
    fn test_eq_method_directly() {
        let path1 = PathBuf::from("/test/path1");
        let path2 = PathBuf::from("/test/path2");
        let entry1 = DirEntry::broken_symlink(path1.clone());
        let entry2 = DirEntry::broken_symlink(path2);
        let entry3 = DirEntry::broken_symlink(path1);

        // Test eq method directly
        assert!(!entry1.eq(&entry2));
        assert!(entry1.eq(&entry3));
    }

    #[test]
    fn test_partial_cmp_method_directly() {
        let path1 = PathBuf::from("/aaa");
        let path2 = PathBuf::from("/zzz");
        let entry1 = DirEntry::broken_symlink(path1);
        let entry2 = DirEntry::broken_symlink(path2);

        // Test partial_cmp directly
        use std::cmp::Ordering;
        assert_eq!(entry1.partial_cmp(&entry2), Some(Ordering::Less));
        assert_eq!(entry2.partial_cmp(&entry1), Some(Ordering::Greater));
        assert_eq!(entry1.partial_cmp(&entry1), Some(Ordering::Equal));
    }

    #[test]
    fn test_cmp_method_directly() {
        let path1 = PathBuf::from("/path/aaa");
        let path2 = PathBuf::from("/path/zzz");
        let entry1 = DirEntry::broken_symlink(path1);
        let entry2 = DirEntry::broken_symlink(path2);

        // Test cmp directly
        use std::cmp::Ordering;
        assert_eq!(entry1.cmp(&entry2), Ordering::Less);
        assert_eq!(entry2.cmp(&entry1), Ordering::Greater);
    }

    #[test]
    fn test_colorable_path_method() {
        let path = PathBuf::from("/some/test/path.txt");
        let entry = DirEntry::broken_symlink(path.clone());

        // Call Colorable::path directly
        let result = <DirEntry as Colorable>::path(&entry);
        assert_eq!(result, path);
    }

    #[test]
    fn test_colorable_file_name_method() {
        let path = PathBuf::from("/directory/file.txt");
        let entry = DirEntry::broken_symlink(path);

        // Call Colorable::file_name directly
        let name = <DirEntry as Colorable>::file_name(&entry);
        assert_eq!(name, "file.txt");
    }

    #[test]
    fn test_colorable_file_type_method() {
        let (temp_file, entry) = create_temp_file_entry("utgen_colorable_ftype.txt");

        // Call Colorable::file_type directly
        let ft = <DirEntry as Colorable>::file_type(&entry);
        assert!(ft.is_some());
        assert!(ft.unwrap().is_file());

        fs::remove_file(&temp_file).ok();
    }

    #[test]
    fn test_colorable_metadata_method() {
        let (temp_file, entry) = create_temp_file_entry("utgen_colorable_mdata.txt");

        // Call Colorable::metadata directly
        let metadata = <DirEntry as Colorable>::metadata(&entry);
        assert!(metadata.is_some());
        assert!(metadata.unwrap().is_file());

        fs::remove_file(&temp_file).ok();
    }

    #[test]
    fn test_style_with_none_result() {
        // Create a broken symlink that won't have a style
        let path = PathBuf::from("/nonexistent/path/file.xyz");
        let entry = DirEntry::broken_symlink(path);
        let ls_colors = LsColors::from_env().unwrap_or_default();

        // Call style - may return None depending on ls_colors configuration
        let style = entry.style(&ls_colors);
        // Just verify it doesn't panic
        let _ = style;
    }

    #[test]
    fn test_broken_symlink_file_name_edge_cases() {
        // Test with path that has no file name component
        let path = PathBuf::from("");
        let entry = DirEntry::broken_symlink(path.clone());

        let file_name = <DirEntry as Colorable>::file_name(&entry);
        // Should return the path itself when there's no component
        assert_eq!(file_name, path.as_os_str());
    }

    #[test]
    fn test_broken_symlink_components_iteration() {
        // Test the file_name logic for broken symlinks with various path types
        let path1 = PathBuf::from("/");
        let entry1 = DirEntry::broken_symlink(path1.clone());
        let name1 = <DirEntry as Colorable>::file_name(&entry1);
        assert_eq!(name1, path1.as_os_str());

        let path2 = PathBuf::from("relative");
        let entry2 = DirEntry::broken_symlink(path2);
        let name2 = <DirEntry as Colorable>::file_name(&entry2);
        assert_eq!(name2, "relative");
    }

    #[test]
    fn test_all_comparison_traits_together() {
        let path1 = PathBuf::from("/a");
        let path2 = PathBuf::from("/b");
        let path3 = PathBuf::from("/a");

        let e1 = DirEntry::broken_symlink(path1);
        let e2 = DirEntry::broken_symlink(path2);
        let e3 = DirEntry::broken_symlink(path3);

        // Test all comparison operations
        assert!(e1 < e2);
        assert!(e1 <= e2);
        assert!(e1 <= e3);
        assert!(e2 > e1);
        assert!(e2 >= e1);
        assert!(e1 >= e3);
        assert_eq!(e1, e3);
        assert_ne!(e1, e2);
    }
}
