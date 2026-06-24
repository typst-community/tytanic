//! Unit tests.

use std::fs;
use std::fs::File;
use std::io;
use std::io::Write;

use ecow::EcoString;
use ecow::EcoVec;
use ecow::eco_vec;
use thiserror::Error;
use typst::foundations::Dict;
use typst::foundations::Str;
use typst::foundations::Value;
use typst::syntax::FileId;
use typst::syntax::RootedPath;
use typst::syntax::Source;
use typst::syntax::VirtualPath;
use typst::syntax::VirtualRoot;

use super::Annotation;
use super::ParseAnnotationError;
use super::ParseIdError;
use super::UnitId;
use crate::Project;
use crate::doc;
use crate::doc::Document;
use crate::doc::SaveError;
use crate::project::vcs;

// NOTE(tinger): The order of ignoring and deleting/creating documents is not
// random, this is specifically for VCS like jj with active watchman triggers
// and auto snapshotting.
//
// This is currently untested though.
/// References for a unit test.
#[derive(Debug, Clone)]
pub enum UnitReference {
    /// An ephemeral reference script used to compile the reference document on
    /// the fly.
    Ephemeral(EcoString),

    /// Persistent references which are stored on disk.
    Persistent {
        /// The reference document.
        doc: Document,

        /// The optimization options to use when storing the document, `None`
        /// disables optimization.
        opt: Option<Box<oxipng::Options>>,
    },
}

impl UnitReference {
    /// The kind of this reference.
    pub fn kind(&self) -> UnitKind {
        match self {
            Self::Ephemeral(_) => UnitKind::Ephemeral,
            Self::Persistent { .. } => UnitKind::Persistent,
        }
    }
}
/// A unit test.
#[derive(Clone)]
pub enum UnitTest {
    /// A compile-only unit test.
    CompileOnly(CompileOnlyUnitTest),

    /// An ephemeral unit test.
    Ephemeral(EphemeralUnitTest),

    /// A persistent unit test.
    Persistent(PersistentUnitTest),
}

impl UnitTest {
    /// Creates a new unit test.
    pub fn new<I>(id: I, kind: UnitKind) -> Self
    where
        I: Into<UnitId>,
    {
        match kind {
            UnitKind::CompileOnly => UnitTest::CompileOnly(CompileOnlyUnitTest::new(id)),
            UnitKind::Ephemeral => UnitTest::Ephemeral(EphemeralUnitTest::new(id)),
            UnitKind::Persistent => UnitTest::Persistent(PersistentUnitTest::new(id)),
        }
    }

    /// Creates a new unit test from an untyped identifier.
    ///
    /// # Errors
    /// Returns an error if the identifier is invalid.
    pub fn try_new<S>(id: S, kind: UnitKind) -> Result<Self, ParseIdError>
    where
        S: Into<EcoString> + AsRef<str>,
    {
        Ok(match kind {
            UnitKind::CompileOnly => UnitTest::CompileOnly(CompileOnlyUnitTest::try_new(id)?),
            UnitKind::Ephemeral => UnitTest::Ephemeral(EphemeralUnitTest::try_new(id)?),
            UnitKind::Persistent => UnitTest::Persistent(PersistentUnitTest::try_new(id)?),
        })
    }

    /// Creates a new compile-only unit test.
    pub fn new_compile_only<I>(id: I) -> Self
    where
        I: Into<UnitId>,
    {
        Self::new(id, UnitKind::CompileOnly)
    }
    /// Creates a new compile-only unit test from an untyped identifier.
    ///
    /// # Errors
    /// Returns an error if the identifier is invalid.
    pub fn try_new_compile_only<S>(id: S) -> Result<Self, ParseIdError>
    where
        S: Into<EcoString> + AsRef<str>,
    {
        Self::try_new(id, UnitKind::CompileOnly)
    }

    /// Creates a new ephemeral unit test.
    pub fn new_ephemeral<I>(id: I) -> Self
    where
        I: Into<UnitId>,
    {
        Self::new(id, UnitKind::Ephemeral)
    }
    /// Creates a new ephemeral unit test from an untyped identifier.
    ///
    /// # Errors
    /// Returns an error if the identifier is invalid.
    pub fn try_new_ephemeral<S>(id: S) -> Result<Self, ParseIdError>
    where
        S: Into<EcoString> + AsRef<str>,
    {
        Self::try_new(id, UnitKind::Ephemeral)
    }

    /// Creates a new persistent unit test.
    pub fn new_persistent<I>(id: I) -> Self
    where
        I: Into<UnitId>,
    {
        Self::new(id, UnitKind::Persistent)
    }

    /// Creates a new persistent unit test from an untyped identifier.
    ///
    /// # Errors
    /// Returns an error if the identifier is invalid.
    pub fn try_new_persistent<S>(id: S) -> Result<Self, ParseIdError>
    where
        S: Into<EcoString> + AsRef<str>,
    {
        Self::try_new(id, UnitKind::Persistent)
    }

    /// Attempts to load the unit test for the given project.
    #[tracing::instrument(skip(project))]
    pub fn load<I>(project: &Project, id: I) -> Result<Self, UnitTestLoadError>
    where
        I: Into<UnitId> + std::fmt::Debug,
    {
        let id = id.into();
        let test_script = project.unit_test_script(&id);

        if !test_script.try_exists()? {
            return Err(UnitTestLoadError::NotFound(id));
        }

        let kind = if project.unit_test_ref_script(&id).try_exists()? {
            UnitKind::Ephemeral
        } else if project.unit_test_ref_dir(&id).try_exists()? {
            UnitKind::Persistent
        } else {
            UnitKind::CompileOnly
        };

        let annotations = Annotation::collect(&fs::read_to_string(test_script)?)?;

        Ok(match kind {
            UnitKind::CompileOnly => Self::CompileOnly(CompileOnlyUnitTest { id, annotations }),
            UnitKind::Ephemeral => Self::Ephemeral(EphemeralUnitTest { id, annotations }),
            UnitKind::Persistent => Self::Persistent(PersistentUnitTest { id, annotations }),
        })
    }

    /// Creates a new test on disk, the kind is inferred from the passed
    /// reference and annotations are parsed from the test script.
    ///
    /// # Panics
    /// Panics if the given id is the template test id.
    #[tracing::instrument(skip(project, source, reference))]
    pub fn create<I>(
        project: &Project,
        id: I,
        source: &str,
        reference: Option<UnitReference>,
    ) -> Result<Self, CreateError>
    where
        I: Into<UnitId> + std::fmt::Debug,
    {
        let id = id.into();
        let test_dir = project.unit_test_dir(&id);
        tytanic_utils::fs::create_dir(test_dir, true)?;

        let mut file = File::options()
            .write(true)
            .create_new(true)
            .open(project.unit_test_script(&id))?;

        file.write_all(source.as_bytes())?;

        let annotations = Annotation::collect(source)?;

        let this = match reference.as_ref().map(UnitReference::kind) {
            None | Some(UnitKind::CompileOnly) => {
                Self::CompileOnly(CompileOnlyUnitTest { id, annotations })
            }
            Some(UnitKind::Ephemeral) => Self::Ephemeral(EphemeralUnitTest { id, annotations }),
            Some(UnitKind::Persistent) => Self::Persistent(PersistentUnitTest { id, annotations }),
        };

        match reference {
            Some(UnitReference::Ephemeral(reference)) => {
                this.create_reference_script(project, reference.as_str())?;
            }
            Some(UnitReference::Persistent {
                doc: reference,
                opt: options,
            }) => {
                this.create_reference_document(project, &reference, options.as_deref())?;
            }
            None => {}
        }

        Ok(this)
    }
}

impl UnitTest {
    /// The identifier of this test.
    pub fn id(&self) -> &UnitId {
        self.as_unit_test_ref().id()
    }

    /// The unit test kind.
    pub fn kind(&self) -> UnitKind {
        self.as_unit_test_ref().kind()
    }

    /// This test's annotations.
    pub fn annotations(&self) -> &[Annotation] {
        self.as_unit_test_ref().annotations()
    }

    /// Whether this test has a skip annotation.
    pub fn is_skip(&self) -> bool {
        self.as_unit_test_ref().is_skip()
    }

    /// The additional inputs for this unit test.
    pub fn inputs(&self, project: &Project) -> Dict {
        self.as_unit_test_ref().inputs(project)
    }
}

impl UnitTest {
    /// Creates the temporary directories of this test.
    ///
    /// See [`UnitTestRef::create_temporary_directories`].
    pub fn create_temporary_directories(
        &self,
        project: &Project,
    ) -> Result<(), vcs::IgnoreDirectoryError> {
        self.as_unit_test_ref()
            .create_temporary_directories(project)
    }

    /// Creates the test script of this test, this will truncate the file if it
    /// already exists.
    pub fn create_script(&self, project: &Project, source: &str) -> io::Result<()> {
        self.as_unit_test_ref().create_script(project, source)
    }

    /// Creates reference script of this test, this will truncate the file if it
    /// already exists.
    pub fn create_reference_script(&self, project: &Project, source: &str) -> io::Result<()> {
        self.as_unit_test_ref()
            .create_reference_script(project, source)
    }

    /// Creates the persistent reference document of this test.
    pub fn create_reference_document(
        &self,
        project: &Project,
        reference: &Document,
        optimize_options: Option<&oxipng::Options>,
    ) -> Result<(), SaveError> {
        self.as_unit_test_ref()
            .create_reference_document(project, reference, optimize_options)
    }

    /// Deletes all directories and scripts of this test.
    pub fn delete(&self, project: &Project) -> io::Result<()> {
        self.as_unit_test_ref().delete(project)
    }

    /// Deletes the temporary directories of this test.
    pub fn delete_temporary_directories(&self, project: &Project) -> io::Result<()> {
        self.as_unit_test_ref()
            .delete_temporary_directories(project)
    }

    /// Deletes the test script of this test.
    pub fn delete_script(&self, project: &Project) -> io::Result<()> {
        self.as_unit_test_ref().delete_script(project)
    }

    /// Deletes reference script of this test.
    pub fn delete_reference_script(&self, project: &Project) -> io::Result<()> {
        self.as_unit_test_ref().delete_reference_script(project)
    }

    /// Deletes persistent reference document of this test.
    pub fn delete_reference_document(&self, project: &Project) -> io::Result<()> {
        self.as_unit_test_ref().delete_reference_document(project)
    }
}

impl UnitTest {
    /// Removes any previous references, if they exist and creates a reference
    /// script by copying the test script. The variant is changed to
    /// [`UnitTest::Ephemeral`].
    #[tracing::instrument(skip(project))]
    pub fn make_ephemeral(&mut self, project: &Project) -> io::Result<()> {
        let id = self.id().clone();

        // Ensure deletion is recorded before ignore file is updated.
        self.delete_reference_script(project)?;
        self.delete_reference_document(project)?;

        // Copy references after ignore file is updated.
        std::fs::copy(
            project.unit_test_script(&id),
            project.unit_test_ref_script(&id),
        )?;

        let annotations = self.annotations_owned();
        *self = Self::Ephemeral(EphemeralUnitTest { id, annotations });

        Ok(())
    }

    /// Removes any previous references, if they exist and creates persistent
    /// references from the given pages. The variant is changed to
    /// [`UnitTest::Persistent`].
    #[tracing::instrument(skip(project, reference, optimize_options))]
    pub fn make_persistent(
        &mut self,
        project: &Project,
        reference: &Document,
        optimize_options: Option<&oxipng::Options>,
    ) -> Result<(), SaveError> {
        let id = self.id().clone();

        // Ensure deletion/creation is recorded before ignore file is updated.
        self.delete_reference_script(project)?;

        let annotations = self.annotations_owned();
        *self = Self::Persistent(PersistentUnitTest { id, annotations });

        self.create_reference_document(project, reference, optimize_options)?;

        Ok(())
    }

    /// Removes any previous references, if they exist. The variant is changed
    /// to [`UnitTest::CompileOnly`].
    #[tracing::instrument(skip(project))]
    pub fn make_compile_only(&mut self, project: &Project) -> io::Result<()> {
        let id = self.id().clone();

        // Ensure deletion is recorded before ignore file is updated.
        self.delete_reference_document(project)?;
        self.delete_reference_script(project)?;

        let annotations = self.annotations_owned();
        *self = Self::CompileOnly(CompileOnlyUnitTest { id, annotations });

        Ok(())
    }

    fn annotations_owned(&self) -> EcoVec<Annotation> {
        match self {
            Self::CompileOnly(test) => test.annotations.clone(),
            Self::Ephemeral(test) => test.annotations.clone(),
            Self::Persistent(test) => test.annotations.clone(),
        }
    }
}

impl UnitTest {
    /// Loads the test script source of this test.
    pub fn load_source(&self, project: &Project) -> io::Result<Source> {
        self.as_unit_test_ref().load_source(project)
    }

    /// Loads the reference test script source of this test, if this test is
    /// ephemeral.
    pub fn load_reference_source(&self, project: &Project) -> io::Result<Option<Source>> {
        self.as_unit_test_ref().load_reference_source(project)
    }

    /// Loads the test document of this test.
    pub fn load_document(&self, project: &Project) -> Result<Document, doc::LoadError> {
        self.as_unit_test_ref().load_document(project)
    }

    /// Loads the persistent reference document of this test.
    pub fn load_reference_document(&self, project: &Project) -> Result<Document, doc::LoadError> {
        self.as_unit_test_ref().load_reference_document(project)
    }
}

impl UnitTest {
    /// Returns the inner compile-only test or `None` if this is another
    /// variant.
    pub fn as_compile_only(&self) -> Option<&CompileOnlyUnitTest> {
        match self {
            Self::CompileOnly(test) => Some(test),
            _ => None,
        }
    }

    /// Whether the inner test is a compile-only test.
    pub fn is_compile_only(&self) -> bool {
        self.as_compile_only().is_some()
    }

    /// Returns the inner ephemeral test or `None` if this is another variant.
    pub fn as_ephemeral(&self) -> Option<&EphemeralUnitTest> {
        match self {
            Self::Ephemeral(test) => Some(test),
            _ => None,
        }
    }

    /// Whether the inner test is a ephemeral test.
    pub fn is_ephemeral(&self) -> bool {
        self.as_ephemeral().is_some()
    }

    /// Returns the inner persistent test or `None` if this is another variant.
    pub fn as_persistent(&self) -> Option<&PersistentUnitTest> {
        match self {
            Self::Persistent(test) => Some(test),
            _ => None,
        }
    }

    /// Whether the inner test is a persistent test.
    pub fn is_persistent(&self) -> bool {
        self.as_persistent().is_some()
    }
}

impl std::fmt::Debug for UnitTest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::CompileOnly(test) => std::fmt::Debug::fmt(&test, f),
            Self::Ephemeral(test) => std::fmt::Debug::fmt(&test, f),
            Self::Persistent(test) => std::fmt::Debug::fmt(&test, f),
        }
    }
}

impl From<UnitTestRef<'_>> for UnitTest {
    fn from(value: UnitTestRef<'_>) -> Self {
        match value {
            UnitTestRef::CompileOnly(test) => Self::CompileOnly(test.clone()),
            UnitTestRef::Ephemeral(test) => Self::Ephemeral(test.clone()),
            UnitTestRef::Persistent(test) => Self::Persistent(test.clone()),
        }
    }
}

/// A cheap conversion into a [`UnitTestRef`], similar to [`AsRef`].
///
/// This allows accepting [`UnitTest`], [`UnitTestRef`],
/// [`CompileOnlyUnitTest`], [`EphemeralUnitTest`], [`PersistentUnitTest`] or
/// references thereof uniformly.
pub trait AsUnitTestRef {
    /// Returns a [`UnitTestRef`] borrowing the test.
    fn as_unit_test_ref(&self) -> UnitTestRef<'_>;
}

impl<T> AsUnitTestRef for &T
where
    T: AsUnitTestRef + ?Sized,
{
    fn as_unit_test_ref(&self) -> UnitTestRef<'_> {
        T::as_unit_test_ref(self)
    }
}

impl<T> AsUnitTestRef for &mut T
where
    T: AsUnitTestRef + ?Sized,
{
    fn as_unit_test_ref(&self) -> UnitTestRef<'_> {
        T::as_unit_test_ref(self)
    }
}

impl AsUnitTestRef for UnitTest {
    fn as_unit_test_ref(&self) -> UnitTestRef<'_> {
        match self {
            Self::CompileOnly(test) => UnitTestRef::CompileOnly(test),
            Self::Ephemeral(test) => UnitTestRef::Ephemeral(test),
            Self::Persistent(test) => UnitTestRef::Persistent(test),
        }
    }
}

impl AsUnitTestRef for UnitTestRef<'_> {
    fn as_unit_test_ref(&self) -> UnitTestRef<'_> {
        *self
    }
}

impl AsUnitTestRef for CompileOnlyUnitTest {
    fn as_unit_test_ref(&self) -> UnitTestRef<'_> {
        UnitTestRef::CompileOnly(self)
    }
}

impl AsUnitTestRef for EphemeralUnitTest {
    fn as_unit_test_ref(&self) -> UnitTestRef<'_> {
        UnitTestRef::Ephemeral(self)
    }
}

impl AsUnitTestRef for PersistentUnitTest {
    fn as_unit_test_ref(&self) -> UnitTestRef<'_> {
        UnitTestRef::Persistent(self)
    }
}

/// The reference version of [`UnitTest`].
#[derive(Debug, Clone, Copy)]
pub enum UnitTestRef<'t> {
    /// A compile-only unit test.
    CompileOnly(&'t CompileOnlyUnitTest),

    /// An ephemeral unit test.
    Ephemeral(&'t EphemeralUnitTest),

    /// A persistent unit test.
    Persistent(&'t PersistentUnitTest),
}

impl<'t> UnitTestRef<'t> {
    /// The identifier of this test.
    pub fn id(self) -> &'t UnitId {
        match self {
            Self::CompileOnly(test) => test.id(),
            Self::Ephemeral(test) => test.id(),
            Self::Persistent(test) => test.id(),
        }
    }

    /// The unit test kind.
    pub fn kind(self) -> UnitKind {
        match self {
            Self::CompileOnly(_) => UnitKind::CompileOnly,
            Self::Ephemeral(_) => UnitKind::Ephemeral,
            Self::Persistent(_) => UnitKind::Persistent,
        }
    }

    /// This test's annotations.
    pub fn annotations(self) -> &'t [Annotation] {
        match self {
            Self::CompileOnly(test) => test.annotations(),
            Self::Ephemeral(test) => test.annotations(),
            Self::Persistent(test) => test.annotations(),
        }
    }

    /// Whether this test has a skip annotation.
    pub fn is_skip(self) -> bool {
        self.annotations().contains(&Annotation::Skip)
    }

    /// The additional inputs for this unit test.
    pub fn inputs(self, project: &Project) -> Dict {
        let mut inputs = project.default_unit_test_inputs();

        for annotation in self.annotations() {
            if let Annotation::Input { key, value } = annotation {
                inputs.insert(
                    Str::from(key.as_str()),
                    Value::Str(Str::from(value.as_str())),
                );
            }
        }

        inputs
    }
}

impl<'t> UnitTestRef<'t> {
    /// Returns the inner compile-only test or `None` if this is another
    /// variant.
    pub fn as_compile_only(self) -> Option<&'t CompileOnlyUnitTest> {
        match self {
            Self::CompileOnly(test) => Some(test),
            _ => None,
        }
    }

    /// Whether the inner test is a compile-only test.
    pub fn is_compile_only(self) -> bool {
        self.kind().is_compile_only()
    }

    /// Returns the inner ephemeral test or `None` if this is another variant.
    pub fn as_ephemeral(self) -> Option<&'t EphemeralUnitTest> {
        match self {
            Self::Ephemeral(test) => Some(test),
            _ => None,
        }
    }

    /// Whether the inner test is a ephemeral test.
    pub fn is_ephemeral(self) -> bool {
        self.kind().is_ephemeral()
    }

    /// Returns the inner persistent test or `None` if this is another variant.
    pub fn as_persistent(self) -> Option<&'t PersistentUnitTest> {
        match self {
            Self::Persistent(test) => Some(test),
            _ => None,
        }
    }

    /// Whether the inner test is a persistent test.
    pub fn is_persistent(self) -> bool {
        self.kind().is_persistent()
    }
}

impl<'t> UnitTestRef<'t> {
    /// Creates the temporary directories of this test.
    ///
    /// If the project has a VCS, then the directories are ignored using
    /// [`Vcs::ignore_directory`].
    ///
    /// [`Vcs::ignore_directory`]: crate::project::vcs::Vcs::ignore_directory
    #[tracing::instrument(skip(project))]
    pub fn create_temporary_directories(
        self,
        project: &Project,
    ) -> Result<(), vcs::IgnoreDirectoryError> {
        let id = self.id();
        let vcs = project.vcs();

        if self.kind().is_ephemeral() {
            let ref_dir = project.unit_test_ref_dir(id);
            tytanic_utils::fs::remove_dir(&ref_dir, true)?;
            tytanic_utils::fs::create_dir(&ref_dir, true)?;
            if let Some(vcs) = vcs {
                vcs.ignore_directory(&ref_dir)?;
            }
        }

        let out_dir = project.unit_test_out_dir(id);
        tytanic_utils::fs::create_dir(&out_dir, true)?;
        if let Some(vcs) = vcs {
            vcs.ignore_directory(&out_dir)?;
        }

        if !self.kind().is_compile_only() {
            let diff_dir = project.unit_test_diff_dir(id);
            tytanic_utils::fs::create_dir(&diff_dir, true)?;
            if let Some(vcs) = vcs {
                vcs.ignore_directory(&diff_dir)?;
            }
        }

        Ok(())
    }

    /// Creates the test script of this test, this will truncate the file if it
    /// already exists.
    #[tracing::instrument(skip(project, source))]
    pub fn create_script(self, project: &Project, source: &str) -> io::Result<()> {
        std::fs::write(project.unit_test_script(self.id()), source)?;
        Ok(())
    }

    /// Creates reference script of this test, this will truncate the file if it
    /// already exists.
    #[tracing::instrument(skip(project, source))]
    pub fn create_reference_script(self, project: &Project, source: &str) -> io::Result<()> {
        std::fs::write(project.unit_test_ref_script(self.id()), source)?;
        Ok(())
    }

    /// Creates the persistent reference document of this test.
    #[tracing::instrument(skip(project, reference, optimize_options))]
    pub fn create_reference_document(
        self,
        project: &Project,
        reference: &Document,
        optimize_options: Option<&oxipng::Options>,
    ) -> Result<(), SaveError> {
        // NOTE(tinger): if there are already more pages than we want to create,
        // the surplus pages would persist and make every comparison fail due to
        // a page count mismatch, so we clear them to be sure.
        self.delete_reference_document(project)?;

        let ref_dir = project.unit_test_ref_dir(self.id());
        tytanic_utils::fs::create_dir(&ref_dir, true)?;
        reference.save(&ref_dir, optimize_options)?;

        Ok(())
    }

    /// Deletes all directories and scripts of this test.
    #[tracing::instrument(skip(project))]
    pub fn delete(self, project: &Project) -> io::Result<()> {
        let id = self.id();
        self.delete_reference_document(project)?;
        self.delete_reference_script(project)?;
        self.delete_temporary_directories(project)?;

        tytanic_utils::fs::remove_file(project.unit_test_script(id))?;
        tytanic_utils::fs::remove_dir(project.unit_test_dir(id), true)?;

        Ok(())
    }

    /// Deletes the temporary directories of this test.
    #[tracing::instrument(skip(project))]
    pub fn delete_temporary_directories(self, project: &Project) -> io::Result<()> {
        let id = self.id();

        if self.kind().is_ephemeral() {
            tytanic_utils::fs::remove_dir(project.unit_test_ref_dir(id), true)?;
        }

        tytanic_utils::fs::remove_dir(project.unit_test_out_dir(id), true)?;
        tytanic_utils::fs::remove_dir(project.unit_test_diff_dir(id), true)?;
        Ok(())
    }

    /// Deletes the test script of this test.
    #[tracing::instrument(skip(project))]
    pub fn delete_script(self, project: &Project) -> io::Result<()> {
        tytanic_utils::fs::remove_file(project.unit_test_script(self.id()))?;
        Ok(())
    }

    /// Deletes reference script of this test.
    #[tracing::instrument(skip(project))]
    pub fn delete_reference_script(self, project: &Project) -> io::Result<()> {
        tytanic_utils::fs::remove_file(project.unit_test_ref_script(self.id()))?;
        Ok(())
    }

    /// Deletes persistent reference document of this test.
    #[tracing::instrument(skip(project))]
    pub fn delete_reference_document(self, project: &Project) -> io::Result<()> {
        tytanic_utils::fs::remove_dir(project.unit_test_ref_dir(self.id()), true)?;
        Ok(())
    }
}

impl<'t> UnitTestRef<'t> {
    /// Loads the test script source of this test.
    #[tracing::instrument(skip(project))]
    pub fn load_source(self, project: &Project) -> io::Result<Source> {
        let test_script = project.unit_test_script(self.id());

        Ok(Source::new(
            FileId::new(RootedPath::new(
                VirtualRoot::Project,
                VirtualPath::virtualize(project.root().as_std_path(), test_script.as_std_path())
                    .expect("Project and Test must never emit escaping or invalid paths"),
            )),
            std::fs::read_to_string(test_script)?,
        ))
    }

    /// Loads the reference test script source of this test, if this test is
    /// ephemeral.
    #[tracing::instrument(skip(project))]
    pub fn load_reference_source(self, project: &Project) -> io::Result<Option<Source>> {
        if !self.kind().is_ephemeral() {
            return Ok(None);
        }

        let ref_script = project.unit_test_ref_script(self.id());
        Ok(Some(Source::new(
            FileId::new(RootedPath::new(
                VirtualRoot::Project,
                VirtualPath::virtualize(project.root().as_std_path(), ref_script.as_std_path())
                    .expect("Project and Test must never emit escaping or invalid paths"),
            )),
            std::fs::read_to_string(ref_script)?,
        )))
    }

    /// Loads the test document of this test.
    #[tracing::instrument(skip(project))]
    pub fn load_document(self, project: &Project) -> Result<Document, doc::LoadError> {
        Document::load(project.unit_test_out_dir(self.id()))
    }

    /// Loads the persistent reference document of this test.
    #[tracing::instrument(skip(project))]
    pub fn load_reference_document(self, project: &Project) -> Result<Document, doc::LoadError> {
        Document::load(project.unit_test_ref_dir(self.id()))
    }
}

impl<'t> From<&'t UnitTest> for UnitTestRef<'t> {
    fn from(value: &'t UnitTest) -> Self {
        value.as_unit_test_ref()
    }
}

impl<'t> From<&'t CompileOnlyUnitTest> for UnitTestRef<'t> {
    fn from(value: &'t CompileOnlyUnitTest) -> Self {
        Self::CompileOnly(value)
    }
}

impl<'t> From<&'t EphemeralUnitTest> for UnitTestRef<'t> {
    fn from(value: &'t EphemeralUnitTest) -> Self {
        Self::Ephemeral(value)
    }
}

impl<'t> From<&'t PersistentUnitTest> for UnitTestRef<'t> {
    fn from(value: &'t PersistentUnitTest) -> Self {
        Self::Persistent(value)
    }
}

/// The kind of a unit test.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UnitKind {
    /// A test without references.
    CompileOnly,

    /// A test with on-the-fly references.
    Ephemeral,

    /// A test with on-disk references.
    Persistent,
}

impl UnitKind {
    /// A string representing the unit test kind.
    pub fn as_str(&self) -> &'static str {
        match self {
            UnitKind::CompileOnly => "compile-only",
            UnitKind::Ephemeral => "ephemeral",
            UnitKind::Persistent => "persistent",
        }
    }

    /// Whether this is [`UnitKind::CompileOnly`].
    pub fn is_compile_only(&self) -> bool {
        matches!(self, Self::CompileOnly)
    }

    /// Whether this is [`UnitKind::Ephemeral`].
    pub fn is_ephemeral(&self) -> bool {
        matches!(self, Self::Ephemeral)
    }

    /// Whether this is [`UnitKind::Persistent`].
    pub fn is_persistent(&self) -> bool {
        matches!(self, Self::Persistent)
    }
}

/// Returned by [`UnitTest::load`].
#[derive(Debug, Error)]
pub enum UnitTestLoadError {
    /// The test id was not found.
    #[error("could not find unit test {0}")]
    NotFound(UnitId),

    /// An error occurred while parsing a test annotation.
    #[error("an error occurred while parsing a test annotation")]
    Annotation(#[from] ParseAnnotationError),

    /// An io error occured.
    #[error("an io error occured")]
    Io(#[from] io::Error),
}

/// Returned by [`UnitTest::create`].
#[derive(Debug, Error)]
pub enum CreateError {
    /// An error occurred while parsing a test annotation.
    #[error("an error occurred while parsing a test annotation")]
    Annotation(#[from] ParseAnnotationError),

    /// An error occurred while saving test files.
    #[error("an error occurred while saving test files")]
    Save(#[from] doc::SaveError),

    /// An error occurred while updating the VCS ignore file.
    #[error("an error occurred while updating the VCS ignore file")]
    Vcs(#[from] vcs::IgnoreDirectoryError),

    /// An IO error occurred.
    #[error("an io error occurred")]
    Io(#[from] io::Error),
}

/// A compile-only unit test.
///
/// A unit test without references.
#[derive(Debug, Clone)]
pub struct CompileOnlyUnitTest {
    id: UnitId,
    annotations: EcoVec<Annotation>,
}

impl CompileOnlyUnitTest {
    /// Creates a new compile-only test.
    pub fn new<I>(id: I) -> Self
    where
        I: Into<UnitId>,
    {
        Self {
            id: id.into(),
            annotations: eco_vec![],
        }
    }

    /// Creates a new compile-only test from an untyped identifier.
    ///
    /// # Errors
    /// Returns an error if the identifier is invalid.
    pub fn try_new<S>(id: S) -> Result<Self, ParseIdError>
    where
        S: Into<EcoString> + AsRef<str>,
    {
        Ok(Self {
            id: UnitId::new(id)?,
            annotations: eco_vec![],
        })
    }
}

impl CompileOnlyUnitTest {
    /// The identifier of this unit test.
    pub fn id(&self) -> &UnitId {
        &self.id
    }

    /// This test's annotations.
    pub fn annotations(&self) -> &[Annotation] {
        &self.annotations
    }
}

/// An ephemeral unit test.
///
/// A unit test with on-the-fly references.
#[derive(Debug, Clone)]
pub struct EphemeralUnitTest {
    id: UnitId,
    annotations: EcoVec<Annotation>,
}

impl EphemeralUnitTest {
    /// Creates a new ephemeral test.
    pub fn new<I>(id: I) -> Self
    where
        I: Into<UnitId>,
    {
        Self {
            id: id.into(),
            annotations: eco_vec![],
        }
    }

    /// Creates a new ephemeral test from an untyped identifier.
    ///
    /// # Errors
    /// Returns an error if the identifier is invalid.
    pub fn try_new<S>(id: S) -> Result<Self, ParseIdError>
    where
        S: Into<EcoString> + AsRef<str>,
    {
        Ok(Self {
            id: UnitId::new(id)?,
            annotations: eco_vec![],
        })
    }
}

impl EphemeralUnitTest {
    /// The identifier of this unit test.
    pub fn id(&self) -> &UnitId {
        &self.id
    }

    /// This test's annotations.
    pub fn annotations(&self) -> &[Annotation] {
        &self.annotations
    }
}

/// A persistent unit test.
///
/// A unit test with on-disk references.
#[derive(Debug, Clone)]
pub struct PersistentUnitTest {
    id: UnitId,
    annotations: EcoVec<Annotation>,
}

impl PersistentUnitTest {
    /// Creates a new persistent test.
    pub fn new<I>(id: I) -> Self
    where
        I: Into<UnitId>,
    {
        Self {
            id: id.into(),
            annotations: eco_vec![],
        }
    }

    /// Creates a new persistent test from an untyped identifier.
    ///
    /// # Errors
    /// Returns an error if the identifier is invalid.
    pub fn try_new<S>(id: S) -> Result<Self, ParseIdError>
    where
        S: Into<EcoString> + AsRef<str>,
    {
        Ok(Self {
            id: UnitId::new(id)?,
            annotations: eco_vec![],
        })
    }
}

impl PersistentUnitTest {
    /// The identifier of this unit test.
    pub fn id(&self) -> &UnitId {
        &self.id
    }

    /// This test's annotations.
    pub fn annotations(&self) -> &[Annotation] {
        &self.annotations
    }
}
#[cfg(test)]
mod tests {
    use tytanic_utils::fs::TempTestEnv;

    use super::*;
    use crate::project::vcs::Kind as VcsKind;
    use crate::project::vcs::Vcs;

    #[test]
    fn test_unit_create_temporary_directories() {
        TempTestEnv::run(
            |root| {
                root.setup_file("tests/compile-only/test.typ", "Hello World")
                    .setup_file("tests/ephemeral/test.typ", "Hello World")
                    .setup_file("tests/ephemeral/ref.typ", "Hello\nWorld")
                    .setup_file("tests/persistent/test.typ", "Hello World")
                    .setup_dir("tests/persistent/ref")
            },
            |root| {
                let project = Project::new(root);

                for (id, kind) in [
                    ("compile-only", UnitKind::CompileOnly),
                    ("ephemeral", UnitKind::Ephemeral),
                    ("persistent", UnitKind::Persistent),
                ] {
                    UnitTest::try_new(id, kind)
                        .unwrap()
                        .create_temporary_directories(&project)
                        .unwrap();
                }
            },
            |root| {
                root.expect_file_content("tests/compile-only/test.typ", "Hello World")
                    .expect_dir("tests/compile-only/out")
                    .expect_file_content("tests/ephemeral/test.typ", "Hello World")
                    .expect_file_content("tests/ephemeral/ref.typ", "Hello\nWorld")
                    .expect_dir("tests/ephemeral/ref")
                    .expect_dir("tests/ephemeral/out")
                    .expect_dir("tests/ephemeral/diff")
                    .expect_file_content("tests/persistent/test.typ", "Hello World")
                    .expect_dir("tests/persistent/ref")
                    .expect_dir("tests/persistent/out")
                    .expect_dir("tests/persistent/diff")
            },
        );
    }

    #[test]
    fn test_unit_create_temporary_directories_vcs() {
        TempTestEnv::run(
            |root| {
                root.setup_file("tests/compile-only/test.typ", "Hello World")
                    .setup_file("tests/ephemeral/test.typ", "Hello World")
                    .setup_file("tests/ephemeral/ref.typ", "Hello\nWorld")
                    .setup_file("tests/persistent/test.typ", "Hello World")
                    .setup_dir("tests/persistent/ref")
            },
            |root| {
                let project = Project::new(root).with_vcs(Some(Vcs::new(root, VcsKind::Git)));

                for (id, kind) in [
                    ("compile-only", UnitKind::CompileOnly),
                    ("ephemeral", UnitKind::Ephemeral),
                    ("persistent", UnitKind::Persistent),
                ] {
                    UnitTest::try_new(id, kind)
                        .unwrap()
                        .create_temporary_directories(&project)
                        .unwrap();
                }
            },
            |root| {
                root.expect_file_content("tests/compile-only/test.typ", "Hello World")
                    .expect_file("tests/compile-only/out/.gitignore")
                    .expect_file_content("tests/ephemeral/test.typ", "Hello World")
                    .expect_file_content("tests/ephemeral/ref.typ", "Hello\nWorld")
                    .expect_file("tests/ephemeral/ref/.gitignore")
                    .expect_file("tests/ephemeral/out/.gitignore")
                    .expect_file("tests/ephemeral/diff/.gitignore")
                    .expect_file_content("tests/persistent/test.typ", "Hello World")
                    .expect_dir("tests/persistent/ref")
                    .expect_file("tests/persistent/out/.gitignore")
                    .expect_file("tests/persistent/diff/.gitignore")
            },
        );
    }
}
