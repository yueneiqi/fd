use crate::dir_entry;
use crate::filesystem;

use faccess::PathExt;

/// Whether or not to show
#[derive(Default)]
pub struct FileTypes {
    pub files: bool,
    pub directories: bool,
    pub symlinks: bool,
    pub block_devices: bool,
    pub char_devices: bool,
    pub sockets: bool,
    pub pipes: bool,
    pub executables_only: bool,
    pub empty_only: bool,
}

impl FileTypes {
    pub fn should_ignore(&self, entry: &dir_entry::DirEntry) -> bool {
        if let Some(ref entry_type) = entry.file_type() {
            (!self.files && entry_type.is_file())
                || (!self.directories && entry_type.is_dir())
                || (!self.symlinks && entry_type.is_symlink())
                || (!self.block_devices && filesystem::is_block_device(*entry_type))
                || (!self.char_devices && filesystem::is_char_device(*entry_type))
                || (!self.sockets && filesystem::is_socket(*entry_type))
                || (!self.pipes && filesystem::is_pipe(*entry_type))
                || (self.executables_only && !entry.path().executable())
                || (self.empty_only && !filesystem::is_empty(entry))
                || !(entry_type.is_file()
                    || entry_type.is_dir()
                    || entry_type.is_symlink()
                    || filesystem::is_block_device(*entry_type)
                    || filesystem::is_char_device(*entry_type)
                    || filesystem::is_socket(*entry_type)
                    || filesystem::is_pipe(*entry_type))
        } else {
            true
        }
    }
}

#[cfg(test)]
mod utgen_tests {
    use super::*;
    use std::fs;
    use std::io::Write;
    use std::path::PathBuf;
    use tempfile::TempDir;

    // Helper function to create a test directory structure
    fn setup_test_dir() -> TempDir {
        let temp_dir = TempDir::new().unwrap();

        // Create a regular file
        let file_path = temp_dir.path().join("regular_file.txt");
        let mut file = fs::File::create(&file_path).unwrap();
        writeln!(file, "test content").unwrap();

        // Create an empty file
        fs::File::create(temp_dir.path().join("empty_file.txt")).unwrap();

        // Create a directory
        fs::create_dir(temp_dir.path().join("test_dir")).unwrap();

        // Create an empty directory
        fs::create_dir(temp_dir.path().join("empty_dir")).unwrap();

        // Create a non-empty directory
        let non_empty_dir = temp_dir.path().join("non_empty_dir");
        fs::create_dir(&non_empty_dir).unwrap();
        fs::File::create(non_empty_dir.join("file.txt")).unwrap();

        temp_dir
    }

    // Helper to create a DirEntry from a path
    fn create_dir_entry(path: PathBuf) -> dir_entry::DirEntry {
        // Use broken_symlink constructor as a simple way to create test entries
        dir_entry::DirEntry::broken_symlink(path)
    }

    #[test]
    fn test_default_filetypes() {
        let ft = FileTypes::default();
        assert!(!ft.files);
        assert!(!ft.directories);
        assert!(!ft.symlinks);
        assert!(!ft.block_devices);
        assert!(!ft.char_devices);
        assert!(!ft.sockets);
        assert!(!ft.pipes);
        assert!(!ft.executables_only);
        assert!(!ft.empty_only);
    }

    #[test]
    fn test_should_ignore_with_default_settings() {
        let temp_dir = setup_test_dir();
        let ft = FileTypes::default();

        let file_entry = create_dir_entry(temp_dir.path().join("regular_file.txt"));
        let dir_entry = create_dir_entry(temp_dir.path().join("test_dir"));

        // With default settings (all false), files and directories should be ignored
        assert!(ft.should_ignore(&file_entry));
        assert!(ft.should_ignore(&dir_entry));
    }

    #[test]
    fn test_should_ignore_files_enabled() {
        let temp_dir = setup_test_dir();
        let mut ft = FileTypes::default();
        ft.files = true;

        let file_entry = create_dir_entry(temp_dir.path().join("regular_file.txt"));
        let dir_entry = create_dir_entry(temp_dir.path().join("test_dir"));

        // Files should not be ignored, directories should be ignored
        assert!(!ft.should_ignore(&file_entry));
        assert!(ft.should_ignore(&dir_entry));
    }

    #[test]
    fn test_should_ignore_directories_enabled() {
        let temp_dir = setup_test_dir();
        let mut ft = FileTypes::default();
        ft.directories = true;

        let file_entry = create_dir_entry(temp_dir.path().join("regular_file.txt"));
        let dir_entry = create_dir_entry(temp_dir.path().join("test_dir"));

        // Directories should not be ignored, files should be ignored
        assert!(ft.should_ignore(&file_entry));
        assert!(!ft.should_ignore(&dir_entry));
    }

    #[test]
    fn test_should_ignore_both_files_and_directories_enabled() {
        let temp_dir = setup_test_dir();
        let mut ft = FileTypes::default();
        ft.files = true;
        ft.directories = true;

        let file_entry = create_dir_entry(temp_dir.path().join("regular_file.txt"));
        let dir_entry = create_dir_entry(temp_dir.path().join("test_dir"));

        // Both should not be ignored
        assert!(!ft.should_ignore(&file_entry));
        assert!(!ft.should_ignore(&dir_entry));
    }

    #[test]
    fn test_should_ignore_empty_only_with_empty_file() {
        let temp_dir = setup_test_dir();
        let mut ft = FileTypes::default();
        ft.files = true;
        ft.empty_only = true;

        let empty_file_entry = create_dir_entry(temp_dir.path().join("empty_file.txt"));
        let non_empty_file_entry = create_dir_entry(temp_dir.path().join("regular_file.txt"));

        // Empty file should not be ignored, non-empty should be ignored
        assert!(!ft.should_ignore(&empty_file_entry));
        assert!(ft.should_ignore(&non_empty_file_entry));
    }

    #[test]
    fn test_should_ignore_empty_only_with_empty_directory() {
        let temp_dir = setup_test_dir();
        let mut ft = FileTypes::default();
        ft.directories = true;
        ft.empty_only = true;

        let empty_dir_entry = create_dir_entry(temp_dir.path().join("empty_dir"));
        let non_empty_dir_entry = create_dir_entry(temp_dir.path().join("non_empty_dir"));

        // Empty directory should not be ignored, non-empty should be ignored
        assert!(!ft.should_ignore(&empty_dir_entry));
        assert!(ft.should_ignore(&non_empty_dir_entry));
    }

    #[test]
    #[cfg(unix)]
    fn test_should_ignore_executables_only() {
        use std::os::unix::fs::PermissionsExt;

        let temp_dir = setup_test_dir();
        let mut ft = FileTypes::default();
        ft.files = true;
        ft.executables_only = true;

        // Create an executable file
        let exec_file_path = temp_dir.path().join("executable.sh");
        let mut exec_file = fs::File::create(&exec_file_path).unwrap();
        writeln!(exec_file, "#!/bin/bash\necho test").unwrap();
        let mut perms = fs::metadata(&exec_file_path).unwrap().permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&exec_file_path, perms).unwrap();

        let exec_entry = create_dir_entry(exec_file_path);
        let regular_entry = create_dir_entry(temp_dir.path().join("regular_file.txt"));

        // Executable should not be ignored, regular file should be ignored
        assert!(!ft.should_ignore(&exec_entry));
        assert!(ft.should_ignore(&regular_entry));
    }

    #[test]
    fn test_should_ignore_symlinks_enabled() {
        let temp_dir = setup_test_dir();
        let mut ft = FileTypes::default();
        ft.symlinks = true;

        // Create a symlink
        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            let target = temp_dir.path().join("regular_file.txt");
            let link = temp_dir.path().join("symlink");
            symlink(&target, &link).unwrap();

            let symlink_entry = create_dir_entry(link);
            let file_entry = create_dir_entry(temp_dir.path().join("regular_file.txt"));

            // Symlink should not be ignored (when symlinks are enabled)
            // Regular file should be ignored (when files are not enabled)
            assert!(!ft.should_ignore(&symlink_entry));
            assert!(ft.should_ignore(&file_entry));
        }

        #[cfg(windows)]
        {
            // On Windows, symlinks require admin privileges, so we skip this test
            // or use a different approach
        }
    }

    #[test]
    fn test_should_ignore_all_types_disabled() {
        let temp_dir = setup_test_dir();
        let ft = FileTypes {
            files: false,
            directories: false,
            symlinks: false,
            block_devices: false,
            char_devices: false,
            sockets: false,
            pipes: false,
            executables_only: false,
            empty_only: false,
        };

        let file_entry = create_dir_entry(temp_dir.path().join("regular_file.txt"));
        let dir_entry = create_dir_entry(temp_dir.path().join("test_dir"));

        // All entries should be ignored
        assert!(ft.should_ignore(&file_entry));
        assert!(ft.should_ignore(&dir_entry));
    }

    #[test]
    fn test_should_ignore_all_types_enabled() {
        let temp_dir = setup_test_dir();
        let ft = FileTypes {
            files: true,
            directories: true,
            symlinks: true,
            block_devices: true,
            char_devices: true,
            sockets: true,
            pipes: true,
            executables_only: false,
            empty_only: false,
        };

        let file_entry = create_dir_entry(temp_dir.path().join("regular_file.txt"));
        let dir_entry = create_dir_entry(temp_dir.path().join("test_dir"));

        // No entries should be ignored (files and dirs are accepted)
        assert!(!ft.should_ignore(&file_entry));
        assert!(!ft.should_ignore(&dir_entry));
    }

    #[test]
    fn test_should_ignore_nonexistent_path() {
        let ft = FileTypes {
            files: true,
            directories: true,
            symlinks: true,
            block_devices: true,
            char_devices: true,
            sockets: true,
            pipes: true,
            executables_only: false,
            empty_only: false,
        };

        let nonexistent = create_dir_entry(PathBuf::from("/nonexistent/path/to/file.txt"));

        // Entry with no file type should be ignored
        // This tests the case when file_type() returns None
        assert!(ft.should_ignore(&nonexistent));
    }

    #[test]
    fn test_should_ignore_empty_only_false() {
        let temp_dir = setup_test_dir();
        let mut ft = FileTypes::default();
        ft.files = true;
        ft.empty_only = false;

        let empty_file_entry = create_dir_entry(temp_dir.path().join("empty_file.txt"));
        let non_empty_file_entry = create_dir_entry(temp_dir.path().join("regular_file.txt"));

        // Both should not be ignored when empty_only is false and files is true
        assert!(!ft.should_ignore(&empty_file_entry));
        assert!(!ft.should_ignore(&non_empty_file_entry));
    }

    #[test]
    #[cfg(unix)]
    fn test_should_ignore_executables_only_false() {
        let temp_dir = setup_test_dir();
        let mut ft = FileTypes::default();
        ft.files = true;
        ft.executables_only = false;

        let regular_entry = create_dir_entry(temp_dir.path().join("regular_file.txt"));

        // Should not be ignored when executables_only is false and files is true
        assert!(!ft.should_ignore(&regular_entry));
    }

    #[test]
    fn test_filetypes_struct_creation() {
        let ft = FileTypes {
            files: true,
            directories: false,
            symlinks: true,
            block_devices: false,
            char_devices: true,
            sockets: false,
            pipes: true,
            executables_only: true,
            empty_only: false,
        };

        assert!(ft.files);
        assert!(!ft.directories);
        assert!(ft.symlinks);
        assert!(!ft.block_devices);
        assert!(ft.char_devices);
        assert!(!ft.sockets);
        assert!(ft.pipes);
        assert!(ft.executables_only);
        assert!(!ft.empty_only);
    }

    #[test]
    fn test_should_ignore_mixed_filters() {
        let temp_dir = setup_test_dir();

        // Test combination: files enabled, directories disabled, empty_only true
        let mut ft = FileTypes::default();
        ft.files = true;
        ft.directories = false;
        ft.empty_only = true;

        let empty_file_entry = create_dir_entry(temp_dir.path().join("empty_file.txt"));
        let non_empty_file_entry = create_dir_entry(temp_dir.path().join("regular_file.txt"));
        let dir_entry = create_dir_entry(temp_dir.path().join("test_dir"));

        // Empty file should pass (files enabled, is empty)
        assert!(!ft.should_ignore(&empty_file_entry));
        // Non-empty file should be ignored (files enabled, but not empty)
        assert!(ft.should_ignore(&non_empty_file_entry));
        // Directory should be ignored (directories disabled)
        assert!(ft.should_ignore(&dir_entry));
    }

    #[test]
    fn test_should_ignore_edge_case_all_false_with_empty() {
        let temp_dir = setup_test_dir();

        let mut ft = FileTypes::default();
        ft.empty_only = true;

        let empty_file_entry = create_dir_entry(temp_dir.path().join("empty_file.txt"));

        // Should be ignored because files is false, even though it's empty
        assert!(ft.should_ignore(&empty_file_entry));
    }

    #[test]
    #[cfg(unix)]
    fn test_should_ignore_edge_case_all_false_with_executable() {
        use std::os::unix::fs::PermissionsExt;

        let temp_dir = setup_test_dir();

        // Create an executable file
        let exec_file_path = temp_dir.path().join("executable2.sh");
        let mut exec_file = fs::File::create(&exec_file_path).unwrap();
        writeln!(exec_file, "#!/bin/bash\necho test").unwrap();
        let mut perms = fs::metadata(&exec_file_path).unwrap().permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&exec_file_path, perms).unwrap();

        let mut ft = FileTypes::default();
        ft.executables_only = true;

        let exec_entry = create_dir_entry(exec_file_path);

        // Should be ignored because files is false, even though it's executable
        assert!(ft.should_ignore(&exec_entry));
    }

    #[test]
    #[cfg(unix)]
    fn test_should_ignore_char_device() {
        // Test with /dev/null, a character device
        let ft = FileTypes {
            files: false,
            directories: false,
            symlinks: false,
            block_devices: false,
            char_devices: true,  // Enable char devices
            sockets: false,
            pipes: false,
            executables_only: false,
            empty_only: false,
        };

        let char_dev_entry = create_dir_entry(PathBuf::from("/dev/null"));

        // Should not be ignored when char_devices is enabled
        assert!(!ft.should_ignore(&char_dev_entry));
    }

    #[test]
    #[cfg(unix)]
    fn test_should_ignore_char_device_disabled() {
        // Test with /dev/null when char_devices filter is disabled
        let ft = FileTypes {
            files: false,
            directories: false,
            symlinks: false,
            block_devices: false,
            char_devices: false,  // Disable char devices
            sockets: false,
            pipes: false,
            executables_only: false,
            empty_only: false,
        };

        let char_dev_entry = create_dir_entry(PathBuf::from("/dev/null"));

        // Should be ignored when char_devices is disabled
        assert!(ft.should_ignore(&char_dev_entry));
    }

    #[test]
    #[cfg(unix)]
    fn test_should_ignore_socket() {
        use std::os::unix::net::UnixListener;

        let temp_dir = setup_test_dir();
        let socket_path = temp_dir.path().join("test.sock");

        // Create a Unix domain socket
        let _listener = UnixListener::bind(&socket_path).unwrap();

        let ft = FileTypes {
            files: false,
            directories: false,
            symlinks: false,
            block_devices: false,
            char_devices: false,
            sockets: true,  // Enable sockets
            pipes: false,
            executables_only: false,
            empty_only: false,
        };

        let socket_entry = create_dir_entry(socket_path);

        // Should not be ignored when sockets is enabled
        assert!(!ft.should_ignore(&socket_entry));
    }

    #[test]
    #[cfg(unix)]
    fn test_should_ignore_socket_disabled() {
        use std::os::unix::net::UnixListener;

        let temp_dir = setup_test_dir();
        let socket_path = temp_dir.path().join("test2.sock");

        // Create a Unix domain socket
        let _listener = UnixListener::bind(&socket_path).unwrap();

        let ft = FileTypes {
            files: false,
            directories: false,
            symlinks: false,
            block_devices: false,
            char_devices: false,
            sockets: false,  // Disable sockets
            pipes: false,
            executables_only: false,
            empty_only: false,
        };

        let socket_entry = create_dir_entry(socket_path);

        // Should be ignored when sockets is disabled
        assert!(ft.should_ignore(&socket_entry));
    }

    #[test]
    #[cfg(unix)]
    fn test_should_ignore_pipe() {
        let temp_dir = setup_test_dir();
        let pipe_path = temp_dir.path().join("test.pipe");

        // Create a named pipe (FIFO)
        let pipe_path_cstr = std::ffi::CString::new(pipe_path.to_str().unwrap()).unwrap();
        unsafe {
            libc::mkfifo(pipe_path_cstr.as_ptr(), 0o644);
        }

        let ft = FileTypes {
            files: false,
            directories: false,
            symlinks: false,
            block_devices: false,
            char_devices: false,
            sockets: false,
            pipes: true,  // Enable pipes
            executables_only: false,
            empty_only: false,
        };

        let pipe_entry = create_dir_entry(pipe_path);

        // Should not be ignored when pipes is enabled
        assert!(!ft.should_ignore(&pipe_entry));
    }

    #[test]
    #[cfg(unix)]
    fn test_should_ignore_pipe_disabled() {
        let temp_dir = setup_test_dir();
        let pipe_path = temp_dir.path().join("test2.pipe");

        // Create a named pipe (FIFO)
        let pipe_path_cstr = std::ffi::CString::new(pipe_path.to_str().unwrap()).unwrap();
        unsafe {
            libc::mkfifo(pipe_path_cstr.as_ptr(), 0o644);
        }

        let ft = FileTypes {
            files: false,
            directories: false,
            symlinks: false,
            block_devices: false,
            char_devices: false,
            sockets: false,
            pipes: false,  // Disable pipes
            executables_only: false,
            empty_only: false,
        };

        let pipe_entry = create_dir_entry(pipe_path);

        // Should be ignored when pipes is disabled
        assert!(ft.should_ignore(&pipe_entry));
    }

    #[test]
    #[cfg(unix)]
    fn test_should_ignore_block_device() {
        // Most systems won't allow creating block devices in tests,
        // so we try to use an existing one if available
        let possible_block_devices = vec![
            PathBuf::from("/dev/sda"),
            PathBuf::from("/dev/disk0"),
            PathBuf::from("/dev/loop0"),
        ];

        let block_dev_path = possible_block_devices
            .iter()
            .find(|p| p.exists())
            .map(|p| p.clone());

        if let Some(block_dev) = block_dev_path {
            let ft = FileTypes {
                files: false,
                directories: false,
                symlinks: false,
                block_devices: true,  // Enable block devices
                char_devices: false,
                sockets: false,
                pipes: false,
                executables_only: false,
                empty_only: false,
            };

            let block_dev_entry = create_dir_entry(block_dev);

            // Should not be ignored when block_devices is enabled
            assert!(!ft.should_ignore(&block_dev_entry));
        }
        // If no block device available, skip this test
    }

    #[test]
    #[cfg(unix)]
    fn test_should_ignore_all_special_types_enabled() {
        use std::os::unix::net::UnixListener;

        let temp_dir = setup_test_dir();

        // Create a socket
        let socket_path = temp_dir.path().join("special.sock");
        let _listener = UnixListener::bind(&socket_path).unwrap();

        // Create a pipe
        let pipe_path = temp_dir.path().join("special.pipe");
        let pipe_path_cstr = std::ffi::CString::new(pipe_path.to_str().unwrap()).unwrap();
        unsafe {
            libc::mkfifo(pipe_path_cstr.as_ptr(), 0o644);
        }

        // Test with all special types enabled
        let ft = FileTypes {
            files: true,
            directories: true,
            symlinks: true,
            block_devices: true,
            char_devices: true,
            sockets: true,
            pipes: true,
            executables_only: false,
            empty_only: false,
        };

        let socket_entry = create_dir_entry(socket_path);
        let pipe_entry = create_dir_entry(pipe_path);
        let char_dev_entry = create_dir_entry(PathBuf::from("/dev/null"));

        // None should be ignored when all types are enabled
        assert!(!ft.should_ignore(&socket_entry));
        assert!(!ft.should_ignore(&pipe_entry));
        assert!(!ft.should_ignore(&char_dev_entry));
    }
}
