//! The core library of the Tytanic test runner.

pub mod config;
pub mod doc;
pub mod filter;
pub mod project;
pub mod suite;
pub mod test;
pub mod world_builder;

pub use project::Project;
pub use suite::FilteredSuite;
pub use suite::Suite;
pub use test::AsTestRef;
pub use test::DocId;
pub use test::DocTest;
pub use test::Id;
pub use test::IdRef;
pub use test::TemplateId;
pub use test::TemplateTest;
pub use test::Test;
pub use test::TestRef;
pub use test::UnitId;
pub use test::UnitTest;
pub use test::UnitTestRef;

/// The tool name, this is used in various places like config file directories,
/// manifest tool sections, and more.
pub const TOOL_NAME: &str = "tytanic";
