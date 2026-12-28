use std::fmt::Display;
use std::path::PathBuf;

use camino::Utf8PathBuf;
use clap::Args;
use clap::ColorChoice;
use clap::Parser;
use clap::ValueEnum;
use color_eyre::eyre;
use time::UtcDateTime;
use tytanic_core::config::Direction;
use tytanic_core::doc::compile::Warnings;
use tytanic_core::test::Id;
use tytanic_core::test::UnitKind;

use super::Context;

pub mod delete;
pub mod list;
pub mod new;
pub mod run;
pub mod status;
pub mod update;
pub mod util;

// TODO(tinger): Use built in negation once in clap.
// See: https://github.com/clap-rs/clap/issues/815

// TODO(tinger): Remove rustdoc attributes once markdown support is in clap
// stable.

/// The separator used for multiple paths.
const ENV_PATH_SEP: char = if cfg!(windows) { ';' } else { ':' };

/// A trait types which are delegates for CLI parsing other internal types.
pub trait OptionDelegate: Sized {
    /// The type this is an option for.
    type Native;

    /// Convert this into its native type.
    fn into_native(self) -> Self::Native;
}

/// Which format to use for diagnostics.
#[derive(ValueEnum, Debug, Default, Copy, Clone, Eq, PartialEq, Ord, PartialOrd)]
pub enum DiagnosticFormat {
    /// Display richly formatted messages showing the source code and context.
    #[default]
    Human,

    /// Display short single-line diagnostics.
    Short,
}

impl Display for DiagnosticFormat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DiagnosticFormat::Human => f.write_str("human"),
            DiagnosticFormat::Short => f.write_str("short"),
        }
    }
}

/// The kind of a unit test.
#[derive(ValueEnum, Debug, Clone, Copy)]
pub enum KindOption {
    /// Create a persistent test.
    Persistent,

    /// Create an ephemeral test.
    Ephemeral,

    /// Create a compile-only test.
    CompileOnly,
}

impl OptionDelegate for KindOption {
    type Native = UnitKind;

    fn into_native(self) -> Self::Native {
        match self {
            Self::Persistent => UnitKind::Persistent,
            Self::Ephemeral => UnitKind::Ephemeral,
            Self::CompileOnly => UnitKind::CompileOnly,
        }
    }
}

/// How to handle warnings.
#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum WarningsOption {
    /// Ignore warnings.
    Ignore,

    /// Emit warnings.
    #[default]
    Emit,

    /// Promote warnings to errors.
    Promote,
}

impl OptionDelegate for WarningsOption {
    type Native = Warnings;

    fn into_native(self) -> Self::Native {
        match self {
            Self::Ignore => Warnings::Ignore,
            Self::Emit => Warnings::Emit,
            Self::Promote => Warnings::Promote,
        }
    }
}

/// A trait for switches, i.e. options which come in pairs of flags and inverse
/// flags.
pub trait Switch: Sized {
    /// The default value, if no flag was used.
    const DEFAULT: bool;

    /// Return whichever flag was last set.
    fn get(self) -> Option<bool>;

    /// Return whichever flag was last set or the default.
    fn get_or_default(self) -> bool {
        self.get().unwrap_or(Self::DEFAULT)
    }
}

macro_rules! impl_switch {
    (
        $(#[$switch_meta:meta])*
        $switch:ident($default:literal) {
            $(#[$field_meta:meta])*
            $field:ident $(= $field_short:literal)?,

            $(#[$no_field_meta:meta])*
            $no_field:ident $(= $no_field_short:literal)?,
        }
    ) => {
        $(#[$switch_meta])*
        #[derive(Args,  Clone, Copy, Default)]
        pub struct $switch {
            $(#[$field_meta])*
            #[arg(long, global = true)]
            $(#[arg(short = $field_short)])?
            $field: bool,

            $(#[$no_field_meta])*
            #[arg(long, overrides_with = stringify!($field), global = true)]
            $(#[arg(short = $no_field_short)])?
            $no_field: bool,
        }

        impl std::fmt::Debug for $switch {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.debug_tuple(stringify!($switch)).field(&self.get_or_default()).finish()
            }
        }

        impl Switch for $switch {
            const DEFAULT: bool = $default;

            fn get(self) -> Option<bool> {
                if self.$field {
                    Some(true)
                } else if self.$no_field {
                    Some(false)
                } else {
                    None
                }
            }
        }
    };
}

impl_switch! {
    /// The `--[no-]use-embedded-fonts` switch.
    UseEmbeddedFontsSwitch(true) {
        /// Use embedded fonts (default).
        #[cfg_attr(not(feature = "embedded-fonts"), clap(hide = true))]
        use_embedded_fonts,
        /// Don't use embedded fonts.
        #[cfg_attr(not(feature = "embedded-fonts"), clap(hide = true))]
        no_use_embedded_fonts,
    }
}

impl_switch! {
    /// The `--[no-]use-system-fonts` switch.
    UseSystemFontsSwitch(false) {
        /// Use system fonts.
        use_system_fonts,
        /// Don't use system fonts (default).
        no_use_system_fonts,
    }
}

impl_switch! {
    /// The `--[no-]template` switch.
    TemplateSwitch(true) {
        /// Use the template (default).
        template,
        /// Don't use the template.
        no_template,
    }
}

impl_switch! {
    /// The `--[no-]compare` switch.
    CompareSwitch(true) {
        /// Compare tests if they have references (default).
        compare,
        /// Don't compare tests.
        no_compare,
    }
}

impl_switch! {
    /// The `--[no-]export-ephemeral` switch.
    ExportEphemeralSwitch(true) {
        /// Export ephemeral documents (default).
        ///
        /// Ephemeral documents are those which are created for each test run,
        /// i.e. non-persistent ones.
        export_ephemeral,
        /// Don't export temporaries.
        no_export_ephemeral,
    }
}

impl_switch! {
    /// The `--[no-]fail-fast` switch.
    FailFastSwitch(true) {
        /// Abort after the first test failure (default).
        ///
        /// Tests which are already running are not aborted.
        fail_fast = 'f',
        /// Don't abort after the first test failure.
        no_fail_fast = 'F',
    }
}

impl_switch! {
    /// The `--[no-]skip` switch.
    SkipSwitch(true) {
        /// Automatically remove skipped tests from test sets (default).
        ///
        /// Equivalent to wrapping the test set expression in `(...) ~ skip()`.
        skip = 's',

        /// Don't automatically remove skipped tests from test sets.
        no_skip = 'S',
    }
}

impl_switch! {
    /// The `--[no-]optimize-refs` switch.
    OptimizeRefsSwitch(true) {
        /// Optimize persistent references (default).
        optimize_refs,

        /// Don't optimize persistent references.
        no_optimize_refs,
    }
}

macro_rules! ansi {
    ($s:expr; b) => {
        concat!("\x1B[1m", $s, "\x1B[0m")
    };
    ($s:expr; u) => {
        concat!("\x1B[4m", $s, "\x1B[0m")
    };
    ($s:expr;) => {
        $s
    };
    ($s:expr; $first:ident $( + $rest:tt)*) => {
        ansi!(ansi!($s; $($rest)*); $first)
    };
}

// NOTE(tinger): We use clap style formatting here and keep it simple to avoid a
// proc macro dependency for a single use of static ansi formatting.
#[rustfmt::skip]
static AFTER_LONG_ABOUT: &str = concat!(
    ansi!("Exit Codes:\n"; u + b),
    "  ", ansi!("0"; b), "  Success\n",
    "  ", ansi!("1"; b), "  At least one test failed\n",
    "  ", ansi!("2"; b), "  The requested operation failed\n",
    "  ", ansi!("3"; b), "  An unexpected error occurred",
);

/// Run and manage tests for Typst projects.
#[derive(Parser, Debug, Clone)]
#[command(version, after_long_help = AFTER_LONG_ABOUT)]
pub struct CliArguments {
    /// The command to run.
    #[command(subcommand)]
    pub cmd: Command,

    // TODO: The whole accessing the environment thing should probably be
    // abstracted in some fashion to allow us to more tightly control which
    // things are accessed from the environment. Something akin to `HGPLAIN` but
    // only for isolation.
    /// Do not load the user configuration.
    #[arg(long, global = true)]
    pub no_user_config: bool,

    /// The project root directory.
    ///
    /// If none is given, then the first ancestor with a `typst.toml` is used.
    #[arg(long, short, env = "TYPST_ROOT", global = true)]
    pub root: Option<Utf8PathBuf>,

    /// The number of threads to use for running tests and compilation.
    ///
    /// Tests are run in parallel and reported in the order they finish in, use
    /// `--jobs 1` to run them one after another.
    #[arg(long, short, global = true)]
    pub jobs: Option<usize>,

    /// The version control system to use.
    #[arg(long, value_enum, default_value = "auto", global = true)]
    pub vcs: Vcs,

    #[command(flatten, next_help_heading = "Font Options")]
    pub font: FontOptions,

    #[command(flatten, next_help_heading = "Package Options")]
    pub package: PackageOptions,

    #[command(flatten, next_help_heading = "Output Options")]
    pub output: OutputArgs,
}

/// The VCS to use.
#[derive(ValueEnum, Debug, Default, Clone, Copy)]
pub enum Vcs {
    #[default]
    /// Auto detect the VCS from the current directory.
    Auto,

    /// Git.
    Git,

    /// A git-compatible VCS developed at Meta.
    Sapling,

    /// A git-compatible VCS.
    Jujutsu,
}

/// Options for configuring how to load fonts.
///
/// These options are global.
#[derive(Args, Debug, Clone, Default)]
pub struct FontOptions {
    #[command(flatten)]
    pub use_embedded_fonts: UseEmbeddedFontsSwitch,

    #[command(flatten)]
    pub use_system_fonts: UseSystemFontsSwitch,

    /// Add a directory to read fonts from (can be repeated).
    #[arg(
        long = "font-path",
        env = "TYPST_FONT_PATHS",
        value_name = "DIR",
        value_delimiter = ENV_PATH_SEP,
        global = true,
    )]
    pub font_paths: Vec<PathBuf>,
}

/// Options for configuring how to store and load packages.
///
/// These options are global.
#[derive(Args, Debug, Clone, Default)]
pub struct PackageOptions {
    /// Custom path to local packages, defaults to system-dependent location.
    #[clap(long, env = "TYPST_PACKAGE_PATH", value_name = "DIR", global = true)]
    pub package_path: Option<PathBuf>,

    /// Custom path to package cache, defaults to system-dependent location.
    #[clap(
        long,
        env = "TYPST_PACKAGE_CACHE_PATH",
        value_name = "DIR",
        global = true
    )]
    pub package_cache_path: Option<PathBuf>,

    /// Path to a custom CA certificate to use when making network requests.
    #[clap(long, visible_alias = "cert", env = "TYPST_CERT", global = true)]
    pub certificate: Option<PathBuf>,
}

/// Options for filtering/selecting tests.
#[derive(Args, Debug, Clone, Default)]
pub struct FilterOptions {
    #[allow(rustdoc::bare_urls)]
    /// A test set expression for filtering tests.
    ///
    /// See the language reference and guide at
    /// https://typst-community.github.io/tytanic/index.html
    /// for more info.
    #[arg(short, long, value_name = "EXPR")]
    pub expression: Option<String>,

    #[command(flatten)]
    pub skip: SkipSwitch,

    /// The tests to operate on.
    ///
    /// This will always ignore the `[skip]` annotation and fail if a test can't
    /// be found.
    #[arg(required = false, value_name = "TEST")]
    pub tests: Vec<Id>,
}

fn parse_source_date_epoch(raw: &str) -> Result<UtcDateTime, String> {
    if raw.eq_ignore_ascii_case("now") {
        return Ok(UtcDateTime::now());
    }

    let timestamp: i64 = raw.parse().map_err(|err| {
        format!("timestamp must be decimal integer or the literal string `now` ({err})")
    })?;

    UtcDateTime::from_unix_timestamp(timestamp).map_err(|err| err.to_string())
}

/// Options for document compilation.
#[derive(Args, Debug, Clone)]
pub struct CompileOptions {
    /// The timestamp used for compilation.
    ///
    /// For more information, see
    /// <https://reproducible-builds.org/specs/source-date-epoch/>.
    #[arg(
        long,
        env = "SOURCE_DATE_EPOCH",
        value_name = "now|<UNIX_TIMESTAMP>",
        default_value = "0",
        value_parser = parse_source_date_epoch,
        global = true,
    )]
    pub timestamp: UtcDateTime,

    /// How to handle warnings.
    #[arg(long, default_value = "emit", value_name = "WHAT")]
    pub warnings: WarningsOption,

    /// The diagnostic format to use.
    #[arg(long, default_value_t, value_name = "FORMAT")]
    pub diagnostic_format: DiagnosticFormat,
}

impl Default for CompileOptions {
    fn default() -> Self {
        Self {
            timestamp: parse_source_date_epoch("0").expect("0 is unix epoch"),
            warnings: Default::default(),
            diagnostic_format: Default::default(),
        }
    }
}

/// Options for document rendering and export.
#[derive(Args, Debug, Clone, Default)]
pub struct ExportOptions {
    /// The document direction.
    ///
    /// This is used to correctly align images with different dimensions when
    /// generating diff images.
    ///
    /// Defaults to `ltr`, can be configured in the manifest.
    #[arg(long)]
    pub dir: Option<DirectionOption>,

    /// The pixel-per-inch value to use for export.
    ///
    /// Defaults to `144.0`, can be configured in the manifest.
    #[arg(long)]
    pub ppi: Option<f64>,

    /// Whether the rendered export should have it's bleed regions rendered.
    ///
    /// Defaults to `false`, can be configured in the manifest.
    #[arg(long)]
    pub render_bleed: Option<bool>,

    #[command(flatten)]
    pub export_ephemeral: ExportEphemeralSwitch,

    #[command(flatten)]
    pub optimize_refs: OptimizeRefsSwitch,
}

/// The reading direction of a document.
#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DirectionOption {
    /// The document is read left-to-right.
    Ltr,

    /// The document is read right-to-left.
    Rtl,
}

impl OptionDelegate for DirectionOption {
    type Native = Direction;

    fn into_native(self) -> Self::Native {
        match self {
            DirectionOption::Ltr => Direction::Ltr,
            DirectionOption::Rtl => Direction::Rtl,
        }
    }
}

/// Options for configuring how to compare output to references.
#[derive(Args, Debug, Clone, Default)]
pub struct CompareOptions {
    #[command(flatten)]
    pub compare: CompareSwitch,

    /// The maximum allowed delta per pixel.
    ///
    /// If a single channel (red/green/blue/alpha component) of a pixel differs
    /// by more than this much between reference and output the pixel is counted
    /// as a deviation.
    ///
    /// Defaults to `1`, can be configured in the manifest.
    #[arg(long)]
    pub max_delta: Option<u8>,

    /// The maximum allowed deviations per comparison.
    ///
    /// If a reference and output image have more than this, then it is
    /// counted as a comparison failure.
    ///
    /// Defaults to `0`, can be configured in the manifest.
    #[arg(long)]
    pub max_deviations: Option<usize>,
}

/// Options for configuring the test runner.
#[derive(Args, Debug, Clone)]
pub struct RunnerOptions {
    #[command(flatten)]
    pub fail_fast: FailFastSwitch,
}

/// Options for configuring the CLI output.
///
/// These options are global.
#[derive(Args, Debug, Clone, Default)]
pub struct OutputArgs {
    /// When to use colorful output.
    ///
    /// If set to auto, color will only be enabled if a capable terminal is
    /// detected.
    #[clap(
        long,
        value_name = "WHEN",
        require_equals = true,
        num_args = 0..=1,
        default_value = "auto",
        default_missing_value = "always",
        global = true,
    )]
    pub color: ColorChoice,

    /// Produce more logging output [-v ... -vvvvv].
    ///
    /// Logs are written to stderr, the increasing number of verbose flags
    /// corresponds to the log levels ERROR, WARN, INFO, DEBUG, TRACE.
    #[arg(long, short, action = clap::ArgAction::Count, global = true)]
    pub verbose: u8,
}

#[derive(clap::Subcommand, Debug, Clone)]
pub enum Command {
    /// Show information about the current project.
    #[command(visible_alias = "st")]
    Status(status::Args),

    /// List the tests in the current project.
    #[command(visible_alias = "ls")]
    List(list::Args),

    /// Compile and compare tests.
    #[command(visible_alias = "r")]
    Run(run::Args),

    /// Compile and update tests.
    #[command()]
    Update(update::Args),

    /// Create a new test.
    #[command(alias = "add")]
    New(new::Args),

    /// Remove tests.
    #[command(alias = "remove", alias = "rm")]
    Delete(delete::Args),

    /// Utility commands.
    #[command()]
    Util(util::Args),
}

impl Command {
    pub fn run(&self, ctx: &mut Context<'_>) -> eyre::Result<()> {
        match self {
            Command::New(args) => new::run(ctx, args),
            Command::Delete(args) => delete::run(ctx, args),
            Command::Status(args) => status::run(ctx, args),
            Command::List(args) => list::run(ctx, args),
            Command::Update(args) => update::run(ctx, args),
            Command::Run(args) => run::run(ctx, args),
            Command::Util(args) => args.cmd.run(ctx),
        }
    }
}
