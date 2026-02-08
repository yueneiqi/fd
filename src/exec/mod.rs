mod command;
mod job;

use std::ffi::OsString;
use std::io;
use std::iter;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Mutex;

use anyhow::{bail, Result};
use argmax::Command;

use crate::exit_codes::{merge_exitcodes, ExitCode};
use crate::fmt::{FormatTemplate, Token};

use self::command::{execute_commands, handle_cmd_error};
pub use self::job::{batch, job};

/// Execution mode of the command
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExecutionMode {
    /// Command is executed for each search result
    OneByOne,
    /// Command is run for a batch of results at once
    Batch,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CommandSet {
    mode: ExecutionMode,
    commands: Vec<CommandTemplate>,
}

impl CommandSet {
    pub fn new<I, T, S>(input: I) -> Result<CommandSet>
    where
        I: IntoIterator<Item = T>,
        T: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        Ok(CommandSet {
            mode: ExecutionMode::OneByOne,
            commands: input
                .into_iter()
                .map(CommandTemplate::new)
                .collect::<Result<_>>()?,
        })
    }

    pub fn new_batch<I, T, S>(input: I) -> Result<CommandSet>
    where
        I: IntoIterator<Item = T>,
        T: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        Ok(CommandSet {
            mode: ExecutionMode::Batch,
            commands: input
                .into_iter()
                .map(|args| {
                    let cmd = CommandTemplate::new(args)?;
                    if cmd.number_of_tokens() > 1 {
                        bail!("Only one placeholder allowed for batch commands");
                    }
                    if cmd.args[0].has_tokens() {
                        bail!("First argument of exec-batch is expected to be a fixed executable");
                    }
                    Ok(cmd)
                })
                .collect::<Result<Vec<_>>>()?,
        })
    }

    pub fn in_batch_mode(&self) -> bool {
        self.mode == ExecutionMode::Batch
    }

    pub fn execute(
        &self,
        input: &Path,
        path_separator: Option<&str>,
        out_perm: &Mutex<()>,
        buffer_output: bool,
    ) -> ExitCode {
        let commands = self
            .commands
            .iter()
            .map(|c| c.generate(input, path_separator));
        execute_commands(commands, out_perm, buffer_output)
    }

    pub fn execute_batch<I>(&self, paths: I, limit: usize, path_separator: Option<&str>) -> ExitCode
    where
        I: Iterator<Item = PathBuf>,
    {
        let builders: io::Result<Vec<_>> = self
            .commands
            .iter()
            .map(|c| CommandBuilder::new(c, limit))
            .collect();

        match builders {
            Ok(mut builders) => {
                for path in paths {
                    for builder in &mut builders {
                        if let Err(e) = builder.push(&path, path_separator) {
                            return handle_cmd_error(Some(&builder.cmd), e);
                        }
                    }
                }

                for builder in &mut builders {
                    if let Err(e) = builder.finish() {
                        return handle_cmd_error(Some(&builder.cmd), e);
                    }
                }

                merge_exitcodes(builders.iter().map(|b| b.exit_code()))
            }
            Err(e) => handle_cmd_error(None, e),
        }
    }
}

/// Represents a multi-exec command as it is built.
#[derive(Debug)]
struct CommandBuilder {
    pre_args: Vec<OsString>,
    path_arg: FormatTemplate,
    post_args: Vec<OsString>,
    cmd: Command,
    count: usize,
    limit: usize,
    exit_code: ExitCode,
}

impl CommandBuilder {
    fn new(template: &CommandTemplate, limit: usize) -> io::Result<Self> {
        let mut pre_args = vec![];
        let mut path_arg = None;
        let mut post_args = vec![];

        for arg in &template.args {
            if arg.has_tokens() {
                path_arg = Some(arg.clone());
            } else if path_arg.is_none() {
                pre_args.push(arg.generate("", None));
            } else {
                post_args.push(arg.generate("", None));
            }
        }

        let cmd = Self::new_command(&pre_args)?;

        Ok(Self {
            pre_args,
            path_arg: path_arg.unwrap(),
            post_args,
            cmd,
            count: 0,
            limit,
            exit_code: ExitCode::Success,
        })
    }

    fn new_command(pre_args: &[OsString]) -> io::Result<Command> {
        let mut cmd = Command::new(&pre_args[0]);
        cmd.stdin(Stdio::inherit());
        cmd.stdout(Stdio::inherit());
        cmd.stderr(Stdio::inherit());
        cmd.try_args(&pre_args[1..])?;
        Ok(cmd)
    }

    fn push(&mut self, path: &Path, separator: Option<&str>) -> io::Result<()> {
        if self.limit > 0 && self.count >= self.limit {
            self.finish()?;
        }

        let arg = self.path_arg.generate(path, separator);
        if !self
            .cmd
            .args_would_fit(iter::once(&arg).chain(&self.post_args))
        {
            self.finish()?;
        }

        self.cmd.try_arg(arg)?;
        self.count += 1;
        Ok(())
    }

    fn finish(&mut self) -> io::Result<()> {
        if self.count > 0 {
            self.cmd.try_args(&self.post_args)?;
            if !self.cmd.status()?.success() {
                self.exit_code = ExitCode::GeneralError;
            }

            self.cmd = Self::new_command(&self.pre_args)?;
            self.count = 0;
        }

        Ok(())
    }

    fn exit_code(&self) -> ExitCode {
        self.exit_code
    }
}

/// Represents a template that is utilized to generate command strings.
///
/// The template is meant to be coupled with an input in order to generate a command. The
/// `generate_and_execute()` method will be used to generate a command and execute it.
#[derive(Debug, Clone, PartialEq)]
struct CommandTemplate {
    args: Vec<FormatTemplate>,
}

impl CommandTemplate {
    fn new<I, S>(input: I) -> Result<CommandTemplate>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let mut args = Vec::new();
        let mut has_placeholder = false;

        for arg in input {
            let arg = arg.as_ref();

            let tmpl = FormatTemplate::parse(arg);
            has_placeholder |= tmpl.has_tokens();
            args.push(tmpl);
        }

        // We need to check that we have at least one argument, because if not
        // it will try to execute each file and directory it finds.
        //
        // Sadly, clap can't currently handle this for us, see
        // https://github.com/clap-rs/clap/issues/3542
        if args.is_empty() {
            bail!("No executable provided for --exec or --exec-batch");
        }

        // If a placeholder token was not supplied, append one at the end of the command.
        if !has_placeholder {
            args.push(FormatTemplate::Tokens(vec![Token::Placeholder]));
        }

        Ok(CommandTemplate { args })
    }

    fn number_of_tokens(&self) -> usize {
        self.args.iter().filter(|arg| arg.has_tokens()).count()
    }

    /// Generates and executes a command.
    ///
    /// Using the internal `args` field, and a supplied `input` variable, a `Command` will be
    /// build.
    fn generate(&self, input: &Path, path_separator: Option<&str>) -> io::Result<Command> {
        let mut cmd = Command::new(self.args[0].generate(input, path_separator));
        for arg in &self.args[1..] {
            cmd.try_arg(arg.generate(input, path_separator))?;
        }
        Ok(cmd)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn generate_str(template: &CommandTemplate, input: &str) -> Vec<String> {
        template
            .args
            .iter()
            .map(|arg| arg.generate(input, None).into_string().unwrap())
            .collect()
    }

    #[test]
    fn tokens_with_placeholder() {
        assert_eq!(
            CommandSet::new(vec![vec![&"echo", &"${SHELL}:"]]).unwrap(),
            CommandSet {
                commands: vec![CommandTemplate {
                    args: vec![
                        FormatTemplate::Text("echo".into()),
                        FormatTemplate::Text("${SHELL}:".into()),
                        FormatTemplate::Tokens(vec![Token::Placeholder]),
                    ]
                }],
                mode: ExecutionMode::OneByOne,
            }
        );
    }

    #[test]
    fn tokens_with_no_extension() {
        assert_eq!(
            CommandSet::new(vec![vec!["echo", "{.}"]]).unwrap(),
            CommandSet {
                commands: vec![CommandTemplate {
                    args: vec![
                        FormatTemplate::Text("echo".into()),
                        FormatTemplate::Tokens(vec![Token::NoExt]),
                    ],
                }],
                mode: ExecutionMode::OneByOne,
            }
        );
    }

    #[test]
    fn tokens_with_basename() {
        assert_eq!(
            CommandSet::new(vec![vec!["echo", "{/}"]]).unwrap(),
            CommandSet {
                commands: vec![CommandTemplate {
                    args: vec![
                        FormatTemplate::Text("echo".into()),
                        FormatTemplate::Tokens(vec![Token::Basename]),
                    ],
                }],
                mode: ExecutionMode::OneByOne,
            }
        );
    }

    #[test]
    fn tokens_with_parent() {
        assert_eq!(
            CommandSet::new(vec![vec!["echo", "{//}"]]).unwrap(),
            CommandSet {
                commands: vec![CommandTemplate {
                    args: vec![
                        FormatTemplate::Text("echo".into()),
                        FormatTemplate::Tokens(vec![Token::Parent]),
                    ],
                }],
                mode: ExecutionMode::OneByOne,
            }
        );
    }

    #[test]
    fn tokens_with_basename_no_extension() {
        assert_eq!(
            CommandSet::new(vec![vec!["echo", "{/.}"]]).unwrap(),
            CommandSet {
                commands: vec![CommandTemplate {
                    args: vec![
                        FormatTemplate::Text("echo".into()),
                        FormatTemplate::Tokens(vec![Token::BasenameNoExt]),
                    ],
                }],
                mode: ExecutionMode::OneByOne,
            }
        );
    }

    #[test]
    fn tokens_with_literal_braces() {
        let template = CommandTemplate::new(vec!["{{}}", "{{", "{.}}"]).unwrap();
        assert_eq!(
            generate_str(&template, "foo"),
            vec!["{}", "{", "{.}", "foo"]
        );
    }

    #[test]
    fn tokens_with_literal_braces_and_placeholder() {
        let template = CommandTemplate::new(vec!["{{{},end}"]).unwrap();
        assert_eq!(generate_str(&template, "foo"), vec!["{foo,end}"]);
    }

    #[test]
    fn tokens_multiple() {
        assert_eq!(
            CommandSet::new(vec![vec!["cp", "{}", "{/.}.ext"]]).unwrap(),
            CommandSet {
                commands: vec![CommandTemplate {
                    args: vec![
                        FormatTemplate::Text("cp".into()),
                        FormatTemplate::Tokens(vec![Token::Placeholder]),
                        FormatTemplate::Tokens(vec![
                            Token::BasenameNoExt,
                            Token::Text(".ext".into())
                        ]),
                    ],
                }],
                mode: ExecutionMode::OneByOne,
            }
        );
    }

    #[test]
    fn tokens_single_batch() {
        assert_eq!(
            CommandSet::new_batch(vec![vec!["echo", "{.}"]]).unwrap(),
            CommandSet {
                commands: vec![CommandTemplate {
                    args: vec![
                        FormatTemplate::Text("echo".into()),
                        FormatTemplate::Tokens(vec![Token::NoExt]),
                    ],
                }],
                mode: ExecutionMode::Batch,
            }
        );
    }

    #[test]
    fn tokens_multiple_batch() {
        assert!(CommandSet::new_batch(vec![vec!["echo", "{.}", "{}"]]).is_err());
    }

    #[test]
    fn template_no_args() {
        assert!(CommandTemplate::new::<Vec<_>, &'static str>(vec![]).is_err());
    }

    #[test]
    fn command_set_no_args() {
        assert!(CommandSet::new(vec![vec!["echo"], vec![]]).is_err());
    }

    #[test]
    fn generate_custom_path_separator() {
        let arg = FormatTemplate::Tokens(vec![Token::Placeholder]);
        macro_rules! check {
            ($input:expr, $expected:expr) => {
                assert_eq!(arg.generate($input, Some("#")), OsString::from($expected));
            };
        }

        check!("foo", "foo");
        check!("foo/bar", "foo#bar");
        check!("/foo/bar/baz", "#foo#bar#baz");
    }

    #[cfg(windows)]
    #[test]
    fn generate_custom_path_separator_windows() {
        let arg = FormatTemplate::Tokens(vec![Token::Placeholder]);
        macro_rules! check {
            ($input:expr, $expected:expr) => {
                assert_eq!(arg.generate($input, Some("#")), OsString::from($expected));
            };
        }

        // path starting with a drive letter
        check!(r"C:\foo\bar", "C:#foo#bar");
        // UNC path
        check!(r"\\server\share\path", "##server#share#path");
        // Drive Relative path - no separator after the colon omits the RootDir path component.
        // This is uncommon, but valid
        check!(r"C:foo\bar", "C:foo#bar");

        // forward slashes should get normalized and interpreted as separators
        check!("C:/foo/bar", "C:#foo#bar");
        check!("C:foo/bar", "C:foo#bar");

        // Rust does not interpret "//server/share" as a UNC path, but rather as a normal
        // absolute path that begins with RootDir, and the two slashes get combined together as
        // a single path separator during normalization.
        //check!("//server/share/path", "##server#share#path");
    }
}

#[cfg(test)]
mod utgen_tests {
    use super::*;
    use std::path::PathBuf;

    // ExecutionMode tests
    #[test]
    fn test_execution_mode_equality() {
        assert_eq!(ExecutionMode::OneByOne, ExecutionMode::OneByOne);
        assert_eq!(ExecutionMode::Batch, ExecutionMode::Batch);
        assert_ne!(ExecutionMode::OneByOne, ExecutionMode::Batch);
    }

    #[test]
    fn test_execution_mode_debug() {
        let mode = ExecutionMode::OneByOne;
        assert_eq!(format!("{:?}", mode), "OneByOne");
        let mode = ExecutionMode::Batch;
        assert_eq!(format!("{:?}", mode), "Batch");
    }

    #[test]
    fn test_execution_mode_clone_copy() {
        let mode1 = ExecutionMode::OneByOne;
        let mode2 = mode1;
        assert_eq!(mode1, mode2);
    }

    // CommandSet tests
    #[test]
    fn test_commandset_new_simple() {
        let result = CommandSet::new(vec![vec!["echo", "test"]]);
        assert!(result.is_ok());
        let cmd_set = result.unwrap();
        assert_eq!(cmd_set.mode, ExecutionMode::OneByOne);
        assert_eq!(cmd_set.commands.len(), 1);
    }

    #[test]
    fn test_commandset_new_multiple_commands() {
        let result = CommandSet::new(vec![vec!["echo", "test"], vec!["cat", "file"]]);
        assert!(result.is_ok());
        let cmd_set = result.unwrap();
        assert_eq!(cmd_set.commands.len(), 2);
    }

    #[test]
    fn test_commandset_new_with_placeholder() {
        let result = CommandSet::new(vec![vec!["echo", "{}"]]);
        assert!(result.is_ok());
        let cmd_set = result.unwrap();
        assert_eq!(cmd_set.mode, ExecutionMode::OneByOne);
    }

    #[test]
    fn test_commandset_new_batch_simple() {
        let result = CommandSet::new_batch(vec![vec!["echo", "{}"]]);
        assert!(result.is_ok());
        let cmd_set = result.unwrap();
        assert_eq!(cmd_set.mode, ExecutionMode::Batch);
    }

    #[test]
    fn test_commandset_new_batch_with_placeholder_in_first_arg() {
        let result = CommandSet::new_batch(vec![vec!["{}", "arg"]]);
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("First argument"));
    }

    #[test]
    fn test_commandset_new_batch_multiple_placeholders() {
        let result = CommandSet::new_batch(vec![vec!["echo", "{}", "{}"]]);
        assert!(result.is_err());
        assert!(result
            .unwrap_err()
            .to_string()
            .contains("Only one placeholder"));
    }

    #[test]
    fn test_commandset_new_batch_multiple_token_types() {
        let result = CommandSet::new_batch(vec![vec!["echo", "{}", "{.}"]]);
        assert!(result.is_err());
    }

    #[test]
    fn test_commandset_in_batch_mode_true() {
        let cmd_set = CommandSet::new_batch(vec![vec!["echo", "{}"]]).unwrap();
        assert!(cmd_set.in_batch_mode());
    }

    #[test]
    fn test_commandset_in_batch_mode_false() {
        let cmd_set = CommandSet::new(vec![vec!["echo", "test"]]).unwrap();
        assert!(!cmd_set.in_batch_mode());
    }

    #[test]
    fn test_commandset_equality() {
        let cmd1 = CommandSet::new(vec![vec!["echo", "test"]]).unwrap();
        let cmd2 = CommandSet::new(vec![vec!["echo", "test"]]).unwrap();
        assert_eq!(cmd1, cmd2);
    }

    #[test]
    fn test_commandset_debug() {
        let cmd_set = CommandSet::new(vec![vec!["echo"]]).unwrap();
        let debug_str = format!("{:?}", cmd_set);
        assert!(debug_str.contains("CommandSet"));
    }

    // CommandTemplate tests
    #[test]
    fn test_commandtemplate_new_single_arg() {
        let result = CommandTemplate::new(vec!["echo"]);
        assert!(result.is_ok());
        let template = result.unwrap();
        assert_eq!(template.args.len(), 2); // echo + implicit placeholder
    }

    #[test]
    fn test_commandtemplate_new_with_explicit_placeholder() {
        let result = CommandTemplate::new(vec!["echo", "{}"]);
        assert!(result.is_ok());
        let template = result.unwrap();
        assert_eq!(template.args.len(), 2);
    }

    #[test]
    fn test_commandtemplate_new_empty_args() {
        let result = CommandTemplate::new::<Vec<&str>, &str>(vec![]);
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("No executable"));
    }

    #[test]
    fn test_commandtemplate_number_of_tokens_none() {
        let template = CommandTemplate {
            args: vec![
                FormatTemplate::Text("echo".into()),
                FormatTemplate::Text("hello".into()),
            ],
        };
        assert_eq!(template.number_of_tokens(), 0);
    }

    #[test]
    fn test_commandtemplate_number_of_tokens_one() {
        let template = CommandTemplate {
            args: vec![
                FormatTemplate::Text("echo".into()),
                FormatTemplate::Tokens(vec![Token::Placeholder]),
            ],
        };
        assert_eq!(template.number_of_tokens(), 1);
    }

    #[test]
    fn test_commandtemplate_number_of_tokens_multiple() {
        let template = CommandTemplate {
            args: vec![
                FormatTemplate::Text("cp".into()),
                FormatTemplate::Tokens(vec![Token::Placeholder]),
                FormatTemplate::Tokens(vec![Token::Basename]),
            ],
        };
        assert_eq!(template.number_of_tokens(), 2);
    }

    #[test]
    fn test_commandtemplate_number_of_tokens_mixed() {
        let template = CommandTemplate {
            args: vec![
                FormatTemplate::Text("echo".into()),
                FormatTemplate::Tokens(vec![Token::Placeholder]),
                FormatTemplate::Text("text".into()),
                FormatTemplate::Tokens(vec![Token::NoExt]),
            ],
        };
        assert_eq!(template.number_of_tokens(), 2);
    }

    #[test]
    fn test_commandtemplate_generate_simple() {
        let template = CommandTemplate::new(vec!["echo", "test"]).unwrap();
        let path = Path::new("file.txt");
        let result = template.generate(path, None);
        assert!(result.is_ok());
    }

    #[test]
    fn test_commandtemplate_generate_with_placeholder() {
        let template = CommandTemplate::new(vec!["echo", "{}"]).unwrap();
        let path = Path::new("file.txt");
        let result = template.generate(path, None);
        assert!(result.is_ok());
    }

    #[test]
    fn test_commandtemplate_generate_with_separator() {
        let template = CommandTemplate::new(vec!["echo", "{}"]).unwrap();
        let path = Path::new("dir/file.txt");
        let result = template.generate(path, Some("#"));
        assert!(result.is_ok());
    }

    #[test]
    fn test_commandtemplate_equality() {
        let t1 = CommandTemplate::new(vec!["echo", "test"]).unwrap();
        let t2 = CommandTemplate::new(vec!["echo", "test"]).unwrap();
        assert_eq!(t1, t2);
    }

    #[test]
    fn test_commandtemplate_inequality() {
        let t1 = CommandTemplate::new(vec!["echo", "test1"]).unwrap();
        let t2 = CommandTemplate::new(vec!["echo", "test2"]).unwrap();
        assert_ne!(t1, t2);
    }

    #[test]
    fn test_commandtemplate_clone() {
        let t1 = CommandTemplate::new(vec!["echo", "test"]).unwrap();
        let t2 = t1.clone();
        assert_eq!(t1, t2);
    }

    #[test]
    fn test_commandtemplate_debug() {
        let template = CommandTemplate::new(vec!["echo"]).unwrap();
        let debug_str = format!("{:?}", template);
        assert!(debug_str.contains("CommandTemplate"));
    }

    // CommandBuilder tests
    #[test]
    fn test_commandbuilder_new() {
        let template = CommandTemplate::new(vec!["echo", "{}"]).unwrap();
        let result = CommandBuilder::new(&template, 100);
        assert!(result.is_ok());
    }

    #[test]
    fn test_commandbuilder_new_with_limit() {
        let template = CommandTemplate::new(vec!["echo", "{}"]).unwrap();
        let result = CommandBuilder::new(&template, 10);
        assert!(result.is_ok());
        let builder = result.unwrap();
        assert_eq!(builder.limit, 10);
        assert_eq!(builder.count, 0);
    }

    #[test]
    fn test_commandbuilder_exit_code_initial() {
        let template = CommandTemplate::new(vec!["echo", "{}"]).unwrap();
        let builder = CommandBuilder::new(&template, 100).unwrap();
        assert_eq!(builder.exit_code(), ExitCode::Success);
    }

    #[test]
    fn test_commandbuilder_new_with_post_args() {
        let template = CommandTemplate::new(vec!["echo", "{}", "suffix"]).unwrap();
        let result = CommandBuilder::new(&template, 100);
        assert!(result.is_ok());
        let builder = result.unwrap();
        assert_eq!(builder.post_args.len(), 1);
    }

    #[test]
    fn test_commandbuilder_new_with_pre_args() {
        let template = CommandTemplate::new(vec!["echo", "-n", "{}"]).unwrap();
        let result = CommandBuilder::new(&template, 100);
        assert!(result.is_ok());
        let builder = result.unwrap();
        assert_eq!(builder.pre_args.len(), 2); // echo, -n
    }

    #[test]
    fn test_commandbuilder_new_command() {
        let args = vec![OsString::from("echo")];
        let result = CommandBuilder::new_command(&args);
        assert!(result.is_ok());
    }

    #[test]
    fn test_commandbuilder_new_command_with_args() {
        let args = vec![OsString::from("echo"), OsString::from("-n")];
        let result = CommandBuilder::new_command(&args);
        assert!(result.is_ok());
    }

    // Edge case tests
    #[test]
    fn test_commandset_new_with_mixed_tokens() {
        let result = CommandSet::new(vec![vec!["echo", "{}", "{.}", "{/}"]]);
        assert!(result.is_ok());
    }

    #[test]
    fn test_commandset_clone() {
        let cmd1 = CommandSet::new(vec![vec!["echo", "test"]]).unwrap();
        let cmd2 = cmd1.clone();
        assert_eq!(cmd1, cmd2);
    }

    #[test]
    fn test_commandtemplate_new_with_all_token_types() {
        let result = CommandTemplate::new(vec!["echo", "{}", "{.}", "{/}", "{//}", "{/.}"]);
        assert!(result.is_ok());
        let template = result.unwrap();
        assert_eq!(template.number_of_tokens(), 5);
    }

    #[test]
    fn test_commandtemplate_new_text_only() {
        let result = CommandTemplate::new(vec!["echo", "plain", "text"]);
        assert!(result.is_ok());
        let template = result.unwrap();
        assert_eq!(template.args.len(), 4); // echo, plain, text, implicit placeholder
    }

    #[test]
    fn test_commandset_execute_batch_empty_paths() {
        let cmd_set = CommandSet::new_batch(vec![vec!["echo", "{}"]]).unwrap();
        let paths: Vec<PathBuf> = vec![];
        let exit_code = cmd_set.execute_batch(paths.into_iter(), 100, None);
        assert_eq!(exit_code, ExitCode::Success);
    }

    #[test]
    fn test_commandset_new_batch_no_placeholder() {
        let result = CommandSet::new_batch(vec![vec!["echo", "test"]]);
        assert!(result.is_ok()); // Should add implicit placeholder
    }

    #[test]
    fn test_commandtemplate_with_escaped_braces() {
        let result = CommandTemplate::new(vec!["echo", "{{}}"]);
        assert!(result.is_ok());
    }

    #[test]
    fn test_commandbuilder_with_zero_limit() {
        let template = CommandTemplate::new(vec!["echo", "{}"]).unwrap();
        let result = CommandBuilder::new(&template, 0);
        assert!(result.is_ok());
        let builder = result.unwrap();
        assert_eq!(builder.limit, 0);
    }

    #[test]
    fn test_commandset_new_multiple_empty_check() {
        let result = CommandSet::new(vec![vec!["echo"], vec!["cat"], vec!["ls"]]);
        assert!(result.is_ok());
        let cmd_set = result.unwrap();
        assert_eq!(cmd_set.commands.len(), 3);
    }
}
