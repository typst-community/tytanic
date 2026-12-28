//! Test identifier and related types.
//!
//! # Test Identifiers
//!
//! There are three kinds of test identifiers:
//! ```ebnf
//! test_id ::= template_test_id | doc_test_id | unit_test_id;
//!
//! template_test_id ::= '@', keyword;
//! unit_test_id ::= path;
//! doc_test_id ::= path, '#', fragment, [ ':', fragment ];
//!
//! path ::= fragment, { '/', item };
//! fragment ::= (XID_START | '_'), { (XID_CONTINUE | '-' | '_') };
//! keyword ::= ASCII_ALPHA, { ASCII_ALPHA };
//! ```
//!
//! Where `XID_START` and `XID_CONTINUE` are equivalent to `XID_Start` and
//! `XID_Continue` respectively according to [Unicode Standard Annex #31][tr31].
//!
//! **Template test identifiers**
//! Template tests have unique keyword identifiers indicated by a leading `@`
//! followed by a unique keyword. At the moment, template tests are identified
//! as `@template` because there is always just a single template test.
//!
//! **Unit test identifiers** are simple paths, as they refer to unit test
//! directories within the project test root. A unit test defined in
//! `foo/bar/test.typ` would be identified by `foo/bar`.
//!
//! **Doc test identifiers** are similar to unit test identifiers with
//! additional fragments to refer to the item and example block the test is
//! located in. For a function `raw-to-xy` in `core/coords.typ` with an example
//! block named `ex1` the doc test identifier would be
//! `core/coords#raw-to-xy:ex1`
//!
//! # Tests
//! **Template tests**
//! Template tests are special tests which are compiled in the context of a
//! freshly initialized template project.
//!
//! **Unit tests**
//! Unit tests are standalone Typst documents which are compiled and optionally
//! compared to references.
//!
//! **Doc tests are not yet supported.**
//! Doc tests are example snippets in Typst documentation which are executed in
//! the context of a document that imported the package.
//!
//! [tr31]: https://www.unicode.org/reports/tr31/

use std::fmt::Display;

use ecow::EcoString;
use time::Duration;
use time::UtcDateTime;

use ecow::EcoVec;
use ecow::eco_vec;
use typst::diag::SourceDiagnostic;

use crate::doc::compare;
use crate::doc::compile;

mod annotation;
mod doc;
mod id;
mod template;
mod unit;

pub use crate::test::annotation::Annotation;
pub use crate::test::annotation::ParseAnnotationError;
pub use crate::test::doc::DocTest;
pub use crate::test::id::DocId;
pub use crate::test::id::Id;
pub use crate::test::id::IdRef;
pub use crate::test::id::Kind as IdKind;
pub use crate::test::id::Lexer as IdLexer;
pub use crate::test::id::ParseIdError;
pub use crate::test::id::TEMPLATE_ID;
pub use crate::test::id::TemplateId;
pub use crate::test::id::TokenKind as IdTokenKind;
pub use crate::test::id::UnitId;
pub use crate::test::id::try_lex_id;
pub use crate::test::template::TemplateTest;
pub use crate::test::template::TemplateTestLoadError;
pub use crate::test::unit::AsUnitTestRef;
pub use crate::test::unit::CompileOnlyUnitTest;
pub use crate::test::unit::CreateError;
pub use crate::test::unit::EphemeralUnitTest;
pub use crate::test::unit::PersistentUnitTest;
pub use crate::test::unit::UnitKind;
pub use crate::test::unit::UnitReference;
pub use crate::test::unit::UnitTest;
pub use crate::test::unit::UnitTestLoadError;
pub use crate::test::unit::UnitTestRef;

/// The default test input as source code.
pub const DEFAULT_TEST_INPUT: &str = include_str!("default-test.typ");

/// The default test output as an encoded PNG.
pub const DEFAULT_TEST_OUTPUT: &[u8] = include_bytes!("default-test.png");
/// A test.
#[derive(Debug, Clone)]
pub enum Test {
    /// A template test.
    Template(TemplateTest),

    /// A unit test.
    Unit(UnitTest),

    /// A doc test.
    Doc(DocTest),
}

impl Test {
    /// Creates a new template test.
    pub fn new_template<I>(id: I) -> Self
    where
        I: Into<TemplateId>,
    {
        Self::Template(TemplateTest::new(id))
    }

    /// Creates a new template test from an untyped identifier.
    ///
    /// # Errors
    /// Returns an error if the identifier is invalid.
    pub fn try_new_template<S>(id: S) -> Result<Self, ParseIdError>
    where
        S: Into<EcoString> + AsRef<str>,
    {
        TemplateTest::try_new(id).map(Self::Template)
    }

    /// Creates a new unit test.
    pub fn new_unit<I>(id: I, kind: UnitKind) -> Self
    where
        I: Into<UnitId>,
    {
        Self::Unit(UnitTest::new(id, kind))
    }

    /// Creates a new unit test from an untyped identifier.
    ///
    /// # Errors
    /// Returns an error if the identifier is invalid.
    pub fn try_new_unit<S>(id: S, kind: UnitKind) -> Result<Self, ParseIdError>
    where
        S: Into<EcoString> + AsRef<str>,
    {
        UnitTest::try_new(id, kind).map(Self::Unit)
    }

    /// Creates a new doc test.
    pub fn new_doc<I>(id: I) -> Self
    where
        I: Into<DocId>,
    {
        Self::Doc(DocTest::new(id))
    }

    /// Creates a new doc test from an untyped identifier.
    ///
    /// # Errors
    /// Returns an error if the identifier is invalid.
    pub fn try_new_doc<S>(id: S) -> Result<Self, ParseIdError>
    where
        S: Into<EcoString> + AsRef<str>,
    {
        DocTest::try_new(id).map(Self::Doc)
    }
}

impl Test {
    /// The identifier of this test.
    pub fn id(&self) -> IdRef<'_> {
        match self {
            Self::Doc(test) => test.id().into(),
            Self::Template(test) => test.id().into(),
            Self::Unit(test) => test.id().into(),
        }
    }
}

impl Test {
    /// The kind of this test.
    pub fn kind(&self) -> Kind {
        match self {
            Self::Template(_) => Kind::Template,
            Self::Unit(unit) => Kind::Unit(unit.kind()),
            Self::Doc(_) => Kind::Doc,
        }
    }

    /// Whether this is a valid [`TemplateTest`].
    pub fn is_template(&self) -> bool {
        self.kind().is_template()
    }

    /// Returns the inner [`TemplateTest`] or `None` if its a different kind.
    pub fn as_template(&self) -> Option<&TemplateTest> {
        match self {
            Self::Template(test) => Some(test),
            _ => None,
        }
    }

    /// Whether this is a valid [`UnitTest`].
    pub fn is_unit(&self) -> bool {
        self.kind().is_unit()
    }

    /// Returns the inner [`UnitTest`] or `None` if its a different kind.
    pub fn as_unit(&self) -> Option<&UnitTest> {
        match self {
            Self::Unit(test) => Some(test),
            _ => None,
        }
    }

    /// Whether this is a valid [`DocTest`].
    pub fn is_doc(&self) -> bool {
        self.kind().is_doc()
    }

    /// Returns the inner [`DocTest`] or `None` if its a different kind.
    pub fn as_doc(&self) -> Option<&DocTest> {
        match self {
            Self::Doc(test) => Some(test),
            _ => None,
        }
    }
}

impl From<TestRef<'_>> for Test {
    fn from(value: TestRef<'_>) -> Self {
        match value {
            TestRef::Template(test) => Self::Template(test.clone()),
            TestRef::Unit(test) => Self::Unit(test.into()),
            TestRef::Doc(test) => Self::Doc(test.clone()),
        }
    }
}

/// A cheap conversion into a [`TestRef`], similar to [`AsRef`].
///
/// This allows accepting [`Test`], [`TestRef`], [`TemplateTest`],
/// [`UnitTest`], [`UnitTestRef`], [`CompileOnlyUnitTest`],
/// [`EphemeralUnitTest`], [`PersistentUnitTest`], [`DocTest`] or references
/// thereof uniformly.
pub trait AsTestRef {
    /// Returns a [`TestRef`] borrowing the test.
    fn as_test_ref(&self) -> TestRef<'_>;
}

impl<T> AsTestRef for &T
where
    T: AsTestRef + ?Sized,
{
    fn as_test_ref(&self) -> TestRef<'_> {
        T::as_test_ref(self)
    }
}

impl<T> AsTestRef for &mut T
where
    T: AsTestRef + ?Sized,
{
    fn as_test_ref(&self) -> TestRef<'_> {
        T::as_test_ref(self)
    }
}

impl AsTestRef for Test {
    fn as_test_ref(&self) -> TestRef<'_> {
        match self {
            Self::Template(test) => TestRef::Template(test),
            Self::Unit(test) => TestRef::Unit(test.as_unit_test_ref()),
            Self::Doc(test) => TestRef::Doc(test),
        }
    }
}

impl AsTestRef for TestRef<'_> {
    fn as_test_ref(&self) -> TestRef<'_> {
        *self
    }
}

impl AsTestRef for TemplateTest {
    fn as_test_ref(&self) -> TestRef<'_> {
        TestRef::Template(self)
    }
}

impl AsTestRef for UnitTest {
    fn as_test_ref(&self) -> TestRef<'_> {
        TestRef::Unit(self.as_unit_test_ref())
    }
}

impl AsTestRef for UnitTestRef<'_> {
    fn as_test_ref(&self) -> TestRef<'_> {
        TestRef::Unit(*self)
    }
}

impl AsTestRef for CompileOnlyUnitTest {
    fn as_test_ref(&self) -> TestRef<'_> {
        TestRef::Unit(self.as_unit_test_ref())
    }
}

impl AsTestRef for EphemeralUnitTest {
    fn as_test_ref(&self) -> TestRef<'_> {
        TestRef::Unit(self.as_unit_test_ref())
    }
}

impl AsTestRef for PersistentUnitTest {
    fn as_test_ref(&self) -> TestRef<'_> {
        TestRef::Unit(self.as_unit_test_ref())
    }
}

impl AsTestRef for DocTest {
    fn as_test_ref(&self) -> TestRef<'_> {
        TestRef::Doc(self)
    }
}

/// The reference version of [`Test`].
#[derive(Debug, Clone, Copy)]
pub enum TestRef<'t> {
    /// A template test.
    Template(&'t TemplateTest),

    /// A unit test.
    Unit(UnitTestRef<'t>),

    /// A doc test.
    Doc(&'t DocTest),
}

impl<'t> TestRef<'t> {
    /// The identifier of this test.
    pub fn id(self) -> IdRef<'t> {
        match self {
            Self::Doc(test) => test.id().into(),
            Self::Template(test) => test.id().into(),
            Self::Unit(test) => test.id().into(),
        }
    }
}

impl<'t> TestRef<'t> {
    /// The kind of this test.
    pub fn kind(self) -> Kind {
        match self {
            Self::Template(_) => Kind::Template,
            Self::Unit(unit) => Kind::Unit(unit.kind()),
            Self::Doc(_) => Kind::Doc,
        }
    }

    /// Whether this is a valid [`TemplateTest`].
    pub fn is_template(self) -> bool {
        self.kind().is_template()
    }

    /// Returns the inner [`TemplateTest`] or `None` if its a different kind.
    pub fn as_template(self) -> Option<&'t TemplateTest> {
        match self {
            Self::Template(test) => Some(test),
            _ => None,
        }
    }

    /// Whether this is a valid [`UnitTest`].
    pub fn is_unit(self) -> bool {
        self.kind().is_unit()
    }

    /// Returns the inner [`UnitTestRef`] or `None` if its a different kind.
    pub fn as_unit(self) -> Option<UnitTestRef<'t>> {
        match self {
            Self::Unit(test) => Some(test),
            _ => None,
        }
    }

    /// Whether this is a valid [`DocTest`].
    pub fn is_doc(self) -> bool {
        self.kind().is_doc()
    }

    /// Returns the inner [`DocTest`] or `None` if its a different kind.
    pub fn as_doc(self) -> Option<&'t DocTest> {
        match self {
            Self::Doc(test) => Some(test),
            _ => None,
        }
    }
}

impl<'t> From<&'t Test> for TestRef<'t> {
    fn from(value: &'t Test) -> Self {
        match value {
            Test::Template(t) => Self::Template(t),
            Test::Unit(t) => Self::Unit(t.as_unit_test_ref()),
            Test::Doc(t) => Self::Doc(t),
        }
    }
}

impl<'t> From<&'t TemplateTest> for TestRef<'t> {
    fn from(value: &'t TemplateTest) -> Self {
        Self::Template(value)
    }
}

impl<'t> From<&'t UnitTest> for TestRef<'t> {
    fn from(value: &'t UnitTest) -> Self {
        Self::Unit(value.as_unit_test_ref())
    }
}

impl<'t> From<UnitTestRef<'t>> for TestRef<'t> {
    fn from(value: UnitTestRef<'t>) -> Self {
        Self::Unit(value)
    }
}

impl<'t> From<&'t CompileOnlyUnitTest> for TestRef<'t> {
    fn from(value: &'t CompileOnlyUnitTest) -> Self {
        Self::Unit(value.into())
    }
}

impl<'t> From<&'t EphemeralUnitTest> for TestRef<'t> {
    fn from(value: &'t EphemeralUnitTest) -> Self {
        Self::Unit(value.into())
    }
}

impl<'t> From<&'t PersistentUnitTest> for TestRef<'t> {
    fn from(value: &'t PersistentUnitTest) -> Self {
        Self::Unit(value.into())
    }
}

impl<'t> From<&'t DocTest> for TestRef<'t> {
    fn from(value: &'t DocTest) -> Self {
        Self::Doc(value)
    }
}

/// The kind of a test.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Kind {
    /// A template test.
    Template,

    /// A unit test.
    Unit(UnitKind),

    /// A doc test.
    Doc,
}

impl Kind {
    /// A string representing the test kind.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Template => "template",
            Self::Unit(_) => "unit",
            Self::Doc => "doc",
        }
    }

    /// Whether this is [`Kind::Template`].
    pub fn is_template(&self) -> bool {
        matches!(self, Self::Template)
    }

    /// Whether this is [`Kind::Unit`].
    pub fn is_unit(&self) -> bool {
        matches!(self, Self::Unit(_))
    }

    /// Whether this is [`Kind::Doc`].
    pub fn is_doc(&self) -> bool {
        matches!(self, Self::Doc)
    }
}

impl Display for Kind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.as_str().fmt(f)
    }
}

/// The stage of a single test run.
#[derive(Debug, Clone, Default)]
pub enum Stage {
    /// The test was canceled or not started in the first place.
    #[default]
    Skipped,

    /// The test was filtered out by a [`Filter`].
    ///
    /// [`Filter`]: crate::filter::Filter
    Filtered,

    /// The test failed compilation.
    FailedCompilation {
        /// The inner error.
        error: compile::Error,

        /// Whether this was a compilation failure of the reference.
        reference: bool,
    },

    /// The test passed compilation, but failed comparison.
    FailedComparison(compare::Error),

    /// The test passed compilation, but did not run comparison.
    PassedCompilation,

    /// The test passed compilation and comparison.
    PassedComparison,

    /// The test passed compilation and updated its references.
    Updated {
        /// Whether the references were optimized.
        optimized: bool,
    },
}

/// The result of a single test run.
#[derive(Debug, Clone)]
pub struct TestResult {
    stage: Stage,
    warnings: EcoVec<SourceDiagnostic>,
    timestamp: UtcDateTime,
    duration: Duration,
}

impl TestResult {
    /// Create a result for a test for a skipped test. This will set the
    /// starting time to now, the duration to zero and the result to `None`.
    ///
    /// This can be used for constructing test results in advance to ensure an
    /// aborted test run contains a skip result for all yet-to-be-run tests.
    pub fn skipped() -> Self {
        Self {
            stage: Stage::Skipped,
            warnings: eco_vec![],
            timestamp: UtcDateTime::now(),
            duration: Duration::ZERO,
        }
    }

    /// Create a result for a test for a filtered test. This will set the
    /// starting time to now, the duration to zero and the result to filtered.
    pub fn filtered() -> Self {
        Self {
            stage: Stage::Filtered,
            warnings: eco_vec![],
            timestamp: UtcDateTime::now(),
            duration: Duration::ZERO,
        }
    }
}

impl TestResult {
    /// The stage of this rest result, if it was started.
    pub fn stage(&self) -> &Stage {
        &self.stage
    }

    /// The warnings of the test emitted by the compiler.
    pub fn warnings(&self) -> &[SourceDiagnostic] {
        &self.warnings
    }

    /// The timestamp at which the suite run started.
    pub fn timestamp(&self) -> UtcDateTime {
        self.timestamp
    }

    /// The duration of the test, this a zero if this test wasn't started.
    pub fn duration(&self) -> Duration {
        self.duration
    }

    /// Whether the test was not started.
    pub fn is_skipped(&self) -> bool {
        matches!(&self.stage, Stage::Skipped)
    }

    /// Whether the test was filtered out.
    pub fn is_filtered(&self) -> bool {
        matches!(&self.stage, Stage::Filtered)
    }

    /// Whether the test passed compilation and/or comparison/update.
    pub fn is_pass(&self) -> bool {
        matches!(
            &self.stage,
            Stage::PassedCompilation | Stage::PassedComparison | Stage::Updated { .. }
        )
    }

    /// Whether the test failed compilation or comparison.
    pub fn is_fail(&self) -> bool {
        matches!(
            &self.stage,
            Stage::FailedCompilation { .. } | Stage::FailedComparison(..),
        )
    }

    /// The errors emitted by the compiler if compilation failed.
    pub fn errors(&self) -> Option<&[SourceDiagnostic]> {
        match &self.stage {
            Stage::FailedCompilation { error, .. } => Some(&error.0),
            _ => None,
        }
    }
}

impl TestResult {
    /// Sets the timestamp to [`UtcDateTime::now`].
    ///
    /// See [`TestResult::end`].
    pub fn start(&mut self) {
        self.timestamp = UtcDateTime::now();
    }

    /// Sets the duration to the time elapsed since [`TestResult::start`] was
    /// called.
    pub fn end(&mut self) {
        self.duration = UtcDateTime::now() - self.timestamp;
    }

    /// Sets the kind for this test to a compilation pass.
    pub fn set_passed_compilation(&mut self) {
        self.stage = Stage::PassedCompilation;
    }

    /// Sets the kind for this test to a reference compilation failure.
    pub fn set_failed_reference_compilation(&mut self, error: compile::Error) {
        self.stage = Stage::FailedCompilation {
            error,
            reference: true,
        };
    }

    /// Sets the kind for this test to a test compilation failure.
    pub fn set_failed_test_compilation(&mut self, error: compile::Error) {
        self.stage = Stage::FailedCompilation {
            error,
            reference: false,
        };
    }

    /// Sets the kind for this test to a test comparison pass.
    pub fn set_passed_comparison(&mut self) {
        self.stage = Stage::PassedComparison;
    }

    /// Sets the kind for this test to a comparison failure.
    pub fn set_failed_comparison(&mut self, error: compare::Error) {
        self.stage = Stage::FailedComparison(error);
    }

    /// Sets the kind for this test to a test update.
    pub fn set_updated(&mut self, optimized: bool) {
        self.stage = Stage::Updated { optimized };
    }

    /// Sets the warnings for this test.
    pub fn set_warnings<I>(&mut self, warnings: I)
    where
        I: Into<EcoVec<SourceDiagnostic>>,
    {
        self.warnings = warnings.into();
    }
}

impl Default for TestResult {
    fn default() -> Self {
        Self::skipped()
    }
}
