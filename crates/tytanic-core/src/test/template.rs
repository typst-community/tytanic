//! Template tests.

use std::fs;
use std::io;

use ecow::EcoString;
use ecow::EcoVec;
use ecow::eco_vec;
use thiserror::Error;
use typst::syntax::FileId;
use typst::syntax::RootedPath;
use typst::syntax::Source;
use typst::syntax::VirtualPath;
use typst::syntax::VirtualRoot;

use super::Annotation;
use super::ParseIdError;
use super::TEMPLATE_ID;
use super::TemplateId;
use crate::Project;

/// A template test.
#[derive(Debug, Clone, PartialEq)]
pub struct TemplateTest {
    id: TemplateId,
    annotations: EcoVec<Annotation>,
}

impl TemplateTest {
    /// Creates a new template test.
    pub fn new<I>(id: I) -> Self
    where
        I: Into<TemplateId>,
    {
        Self {
            id: id.into(),
            annotations: eco_vec![],
        }
    }

    /// Creates a new template test from an untyped identifier.
    ///
    /// # Errors
    /// Returns an error if the identifier is invalid.
    pub fn try_new<S>(id: S) -> Result<Self, ParseIdError>
    where
        S: Into<EcoString> + AsRef<str>,
    {
        Ok(Self {
            id: TemplateId::new(id)?,
            annotations: eco_vec![],
        })
    }

    /// Attempts to load the template test for the given project.
    #[tracing::instrument(skip(project))]
    pub fn load(project: &Project) -> Result<Self, TemplateTestLoadError> {
        if project.template_entrypoint().is_none() {
            return Err(TemplateTestLoadError::NotFound);
        }

        Ok(Self {
            id: TEMPLATE_ID.clone(),
            annotations: eco_vec![],
        })
    }
}

impl TemplateTest {
    /// The identifier of this template test.
    pub fn id(&self) -> &TemplateId {
        &self.id
    }

    /// This test's annotations.
    pub fn annotations(&self) -> &[Annotation] {
        &self.annotations
    }
}

impl TemplateTest {
    /// Loads the template entrypoint source for this test.
    #[tracing::instrument(skip(project))]
    pub fn load_source(&self, project: &Project) -> io::Result<Source> {
        let test_script = project
            .template_entrypoint()
            .expect("existence of template test ensures existence of entrypoint");

        Ok(Source::new(
            FileId::new(RootedPath::new(
                VirtualRoot::Project,
                VirtualPath::virtualize(project.root().as_std_path(), test_script.as_std_path())
                    .expect(
                        "Project::root and Project::template_entrypoint must never emit \
                         escaping or invalid paths",
                    ),
            )),
            fs::read_to_string(test_script)?,
        ))
    }
}

/// Returned by [`TemplateTest::load`].
#[derive(Debug, Error)]
pub enum TemplateTestLoadError {
    /// The project has no template test.
    #[error("the project has no template test")]
    NotFound,

    /// An io error occured.
    #[error("an io error occured")]
    Io(#[from] io::Error),
}
