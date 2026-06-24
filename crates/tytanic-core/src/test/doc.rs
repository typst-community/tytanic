//! Doc tests.

use ecow::EcoString;

use super::DocId;
use super::ParseIdError;

/// A doc test.
#[derive(Debug, Clone, PartialEq)]
pub struct DocTest {
    id: DocId,
}

impl DocTest {
    /// Creates a new doc test.
    pub fn new<I>(id: I) -> Self
    where
        I: Into<DocId>,
    {
        Self { id: id.into() }
    }

    /// Creates a new doc test from an untyped identifier.
    ///
    /// # Errors
    /// Returns an error if the identifier is invalid.
    pub fn try_new<S>(id: S) -> Result<Self, ParseIdError>
    where
        S: Into<EcoString> + AsRef<str>,
    {
        Ok(Self {
            id: DocId::new(id)?,
        })
    }
}

impl DocTest {
    /// The identifier of this test.
    pub fn id(&self) -> &DocId {
        &self.id
    }
}
