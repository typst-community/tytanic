//! The single integration test binary.
//!
//! All integration test modules are compiled into this one binary rather than
//! one binary per file (see `autotests = false` in the manifest). Every module
//! in the `tests` directory must be declared here, which is enforced by
//! `tests::test_no_module_missing`.

mod test_cmd_delete;
mod test_cmd_list;
mod test_cmd_new;
mod test_cmd_run;
mod test_cmd_status;
mod test_cmd_update;
mod test_fixture;
mod test_input_merge;
mod test_options;
mod test_validation_failure;

use std::ffi::OsStr;
use std::fmt::Display;
use std::path::Path;
use std::path::PathBuf;
use std::process;
use std::process::ExitStatus;

use assert_cmd::Command;
use assert_cmd::cargo::cargo_bin;
use temp_dir::TempDir;
use tytanic_utils::fs::TEMP_DIR_PREFIX;
use tytanic_utils::result::ResultEx;

// NOTE(tinger): We don't do any fancy error handling here because this is
// exclusively used for tests.

// TODO(tinger): Add configuration options and presets for project
// configurations such as tests and configurations.

/// The tests of the default package fixture in suite order.
pub const DEFAULT_PACKAGE_TESTS: [&str; 11] = [
    "@template",
    "failing/compile",
    "failing/ephemeral-compare-failure",
    "failing/ephemeral-compile-failure",
    "failing/persistent-compare-failure",
    "failing/persistent-compile-failure",
    "failing/persistent-empty",
    "passing/compile",
    "passing/ephemeral",
    "passing/input-merge",
    "passing/persistent",
];

/// A test environment in which to execute Tytanic.
#[derive(Debug)]
pub struct Environment {
    dir: TempDir,
}

impl Environment {
    /// Creates a new empty test environment.
    pub fn new() -> Self {
        Self {
            dir: TempDir::with_prefix(TEMP_DIR_PREFIX).unwrap(),
        }
    }

    /// Creates a new test environment with the default package fixture.
    ///
    /// The package fixture can be found in the repository assets.
    pub fn default_package() -> Self {
        let this = Self::new();
        let fixture = PathBuf::from_iter([
            std::env!("CARGO_MANIFEST_DIR"),
            "..",
            "..",
            "assets",
            "test-package",
        ]);
        copy_dir(&fixture, this.root()).unwrap();
        this
    }
}

impl Environment {
    /// The root of this environment.
    pub fn root(&self) -> &Path {
        self.dir.path()
    }

    /// Persists the temporary directory.
    pub fn persist(self) -> PathBuf {
        let path = self.dir.path().to_path_buf();
        self.dir.leak();
        path
    }
}

impl Environment {
    /// Runs Tytanic in the test environment.
    pub fn run_tytanic_with<F>(&self, f: F) -> Run
    where
        F: FnOnce(&mut Command) -> &mut Command,
    {
        let mut cmd = Command::new(cargo_bin!("tt"));
        cmd.current_dir(self.root()).arg("--no-user-config");

        f(&mut cmd);

        let output = cmd.output().unwrap();

        Run {
            cmd,
            output: Output::from_std_output(output, self.root()),
        }
    }

    /// Runs Tytanic in the test environment with the given args.
    pub fn run_tytanic<I, T>(&self, args: I) -> Run
    where
        I: IntoIterator<Item = T>,
        T: AsRef<OsStr>,
    {
        self.run_tytanic_with(|cmd| cmd.args(args))
    }

    /// Runs Tytanic in the sub directory of the test environment with the given
    /// args.
    pub fn run_tytanic_in<I, T, P>(&self, path: P, args: I) -> Run
    where
        P: AsRef<Path>,
        I: IntoIterator<Item = T>,
        T: AsRef<OsStr>,
    {
        self.run_tytanic_with(|cmd| cmd.current_dir(self.root().join(path)).args(args))
    }
}

impl Default for Environment {
    fn default() -> Self {
        Self::new()
    }
}

/// The result of a run.
#[derive(Debug)]
pub struct Run {
    cmd: Command,
    output: Output,
}

impl Run {
    /// The command used for this run.
    pub fn cmd(&self) -> &Command {
        &self.cmd
    }

    /// The output of this run.
    pub fn output(&self) -> &Output {
        &self.output
    }
}

/// The output of running Tytanic.
#[derive(Debug)]
pub struct Output {
    stdout: String,
    stderr: String,
    status: ExitStatus,
}

impl Output {
    /// Converts the output into UTF-8 and replaces
    /// - ASCII ESC bytes with `<ESC>` and
    /// - `dir` with `<TEMP_DIR>`.
    fn from_std_output(output: process::Output, dir: &Path) -> Self {
        fn convert_bytes(bytes: Vec<u8>, dir: &str) -> String {
            let res = String::from_utf8(bytes)
                .unwrap()
                .replace("\u{1b}", "<ESC>")
                .replace(r"C:\\", "/")
                .replace(r"\\", "/")
                .replace(r"C:\", "/")
                .replace(r"\", "/")
                .replace(dir, "<TEMP_DIR>");

            // It seems that on macos runners the path given to this via
            // `Environment::root()` is not fully canonicalized. Somehow the
            // `dir -> <TEMP_DIR>` produces `/private<TEMP_DIR>`, as if `dir` was
            // absolute, yet doesn't include `/private`. So on macos we strip this
            // as a stopgap implementation until we get a better path printing
            // mechanism.
            #[cfg(target_os = "macos")]
            let res = res.replace("/private", "");

            res
        }

        let dir = dir
            .as_os_str()
            .to_str()
            .unwrap()
            .replace(r"C:\\", "/")
            .replace(r"\\", "/")
            .replace(r"C:\", "/")
            .replace(r"\", "/");

        Output {
            stdout: convert_bytes(output.stdout, &dir),
            stderr: convert_bytes(output.stderr, &dir),
            status: output.status,
        }
    }
}

impl Output {
    /// The sanitized stdout of the run.
    pub fn stdout(&self) -> &str {
        &self.stdout
    }

    /// The sanitized stderr of the run.
    pub fn stderr(&self) -> &str {
        &self.stderr
    }

    /// The exit status of the run.
    pub fn status(&self) -> ExitStatus {
        self.status
    }
}

impl Display for Output {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.status.code() {
            Some(code) => writeln!(f, "--- CODE: {code}")?,
            None => writeln!(f, "--- SIGNALED: This is most likely a bug!")?,
        }
        writeln!(f, "--- STDOUT:")?;
        writeln!(f, "{}", self.stdout)?;
        writeln!(f, "--- STDERR:")?;
        writeln!(f, "{}", self.stderr)?;
        writeln!(f, "--- END")?;

        Ok(())
    }
}

/// This should only be used for copying the test package fixture into a
/// freshly created temporary directory. It assumes no symlinks are present, the
/// `src` exists and the `dst` does not exist, but its immediate parent does.
fn copy_dir(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir(dst).ignore(|e| e.kind() == std::io::ErrorKind::AlreadyExists)?;

    for entry in std::fs::read_dir(src)? {
        let entry = entry?;

        let src = entry.path();
        let dst = dst.join(entry.file_name());

        if entry.file_type()?.is_dir() {
            copy_dir(&src, &dst)?;
        } else {
            if !std::fs::exists(&dst)? {
                std::fs::write(&dst, "")?;
            }
            std::fs::copy(&src, &dst)?;
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::fs;
    use std::path::Path;

    /// The module names declared at the top level of this file starting with `test_`.
    fn declared_test_modules() -> BTreeSet<String> {
        include_str!("runner.rs")
            .lines()
            .filter_map(|line| {
                line.strip_prefix("mod ")?
                    .strip_suffix(';')
                    .filter(|name| name.starts_with("test_"))
            })
            .map(str::to_owned)
            .collect()
    }

    /// Modules next to this file that start with `test_`.
    fn found_test_modules() -> BTreeSet<String> {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");

        fs::read_dir(&dir)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter_map(|path| {
                if path.extension().is_none_or(|ext| ext != "rs") {
                    return None;
                }

                let name = path.file_stem()?.to_str()?;
                name.starts_with("test_").then(|| name.to_owned())
            })
            .collect()
    }

    // NOTE: The reverse direction, a declared module without a file, is already
    // a compile error, so only undeclared files need to be checked here.
    #[test]
    fn test_no_module_missing() {
        let declared = declared_test_modules();
        let missing: Vec<_> = found_test_modules()
            .difference(&declared)
            .cloned()
            .collect();

        assert!(
            missing.is_empty(),
            "integration test modules not declared in `tests/runner.rs`: {missing:?}",
        );
    }
}
