// SPDX-License-Identifier: Apache-2.0
// Credits: The Typst Authors

#![allow(dead_code)]

// TODO(tinger): Upstream this to typst-kit.

use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;

use color_eyre::eyre;
use time::PrimitiveDateTime;
use time::UtcDateTime;
use typst::Library;
use typst::LibraryExt;
use typst::World;
use typst::comemo;
use typst::diag::FileResult;
use typst::foundations::Bytes;
use typst::foundations::Datetime;
use typst::foundations::Dict;
use typst::foundations::Duration;
use typst::syntax::FileId;
use typst::text::Font;
use typst::text::FontBook;
use typst::utils::LazyHash;
use typst_kit::datetime::Time;
use typst_kit::diagnostics::DiagnosticWorld;
use typst_kit::downloader::SystemDownloader;
use typst_kit::files::FsRoot;
use typst_kit::fonts;
use typst_kit::fonts::FontStore;
use typst_kit::packages::FsPackages;
use typst_kit::packages::SystemPackages;
use typst_kit::packages::UniversePackages;
use typst_syntax::Source;
use typst_syntax::package::PackageSpec;
use typst_syntax::package::PackageVersion;
use tytanic_core::Project;
use tytanic_core::TemplateTest;
use tytanic_core::UnitTestRef;
use tytanic_core::config::ProjectDefaults;
use tytanic_core::world_builder::ComposedWorld;
use tytanic_core::world_builder::ProvideFile;
use tytanic_core::world_builder::ProvideFont;
use tytanic_core::world_builder::file::FilesystemFileProvider;
use tytanic_library::augmented_default_library;
use tytanic_library::augmented_library;

use crate::cli::commands::CompileOptions;
use crate::cli::commands::FontOptions;
use crate::cli::commands::PackageOptions;
use crate::cli::commands::Switch;

#[tracing::instrument]
fn package_storage(
    package_path: Option<&Path>,
    package_cache_path: Option<&Path>,
    certificate: Option<&Path>,
) -> SystemPackages {
    let agent = format!("{}/{}", tytanic_core::TOOL_NAME, env!("CARGO_PKG_VERSION"));

    let downloader = match certificate {
        Some(path) => SystemDownloader::with_cert_path(agent, path.into()),
        None => SystemDownloader::new(agent),
    };
    let package_path = match package_path {
        Some(package_path) => Some(FsPackages::new(package_path)),
        None => FsPackages::system_data(),
    };
    let package_cache_path = match package_cache_path {
        Some(package_cache_path) => Some(FsPackages::new(package_cache_path)),
        None => FsPackages::system_cache(),
    };

    SystemPackages::from_parts(
        package_path,
        package_cache_path,
        UniversePackages::new(downloader),
    )
}

/// A file provider which is rooted at a project's root and provides access to
/// all files in that project as well as access to packages on demand.
#[tracing::instrument]
pub fn project_file_provider(
    project: &Project,
    package_opts: &PackageOptions,
) -> Arc<dyn ProvideFile> {
    #[comemo::memoize]
    pub fn inner(
        project_root: &Path,
        package_path: Option<&Path>,
        package_cache_path: Option<&Path>,
        certificate: Option<&Path>,
    ) -> Arc<dyn ProvideFile> {
        Arc::new(FilesystemFileProvider::new(
            project_root,
            Some(package_storage(
                package_path,
                package_cache_path,
                certificate,
            )),
        ))
    }

    inner(
        project.root().as_std_path(),
        package_opts.package_path.as_deref(),
        package_opts.package_cache_path.as_deref(),
        package_opts.certificate.as_deref(),
    )
}

/// Provides access as if in a freshly created template from the given template
/// package project.
///
/// This means that only files within the template root can be accessed, not
/// the whole project. Additionally, imports to packages matching the current
/// template project's version and name in the `preview` namespace are routed
/// to the current package and are subject to the same access rules as a normal
/// package.
///
/// Panics if the project has no manifest.
#[tracing::instrument]
pub fn template_file_provider(
    project: &Project,
    package_opts: &PackageOptions,
) -> Arc<dyn ProvideFile> {
    #[comemo::memoize]
    pub fn inner(
        project_name: &str,
        project_version: PackageVersion,
        project_root: &Path,
        template_root: &Path,
        package_path: Option<&Path>,
        package_cache_path: Option<&Path>,
        certificate: Option<&Path>,
    ) -> Arc<dyn ProvideFile> {
        let spec = PackageSpec {
            namespace: "preview".into(),
            name: project_name.into(),
            version: project_version,
        };

        Arc::new(FilesystemFileProvider::with_overrides(
            template_root,
            [(spec, FsRoot::new(project_root.to_path_buf()))],
            Some(package_storage(
                package_path,
                package_cache_path,
                certificate,
            )),
        ))
    }

    // TODO: Propagate errors properly here.
    let manifest = project.manifest().unwrap();
    let template_root = project.template_root().unwrap();

    inner(
        manifest.package.name.as_str(),
        manifest.package.version,
        project.root().as_std_path(),
        template_root.as_std_path(),
        package_opts.package_path.as_deref(),
        package_opts.package_cache_path.as_deref(),
        package_opts.certificate.as_deref(),
    )
}

/// A font provider that provides embedded and system fonts.
#[tracing::instrument]
pub fn font_provider(font_opts: &FontOptions, defaults: &ProjectDefaults) -> Arc<dyn ProvideFont> {
    #[comemo::memoize]
    fn inner(
        use_embedded_fonts: bool,
        use_system_fonts: bool,
        font_paths: &[PathBuf],
    ) -> Arc<dyn ProvideFont> {
        let mut store = FontStore::new();
        #[cfg(feature = "embedded-fonts")]
        if use_embedded_fonts {
            store.extend(fonts::embedded());
        }
        if use_system_fonts {
            store.extend(fonts::system());
        }
        store.extend(
            font_paths
                .iter()
                .map(PathBuf::as_path)
                .flat_map(fonts::scan),
        );
        tracing::debug!(fonts = ?store.book().families().count(), "collected font families");
        Arc::new(store)
    }

    inner(
        font_opts.use_embedded_fonts.get_or_default(),
        font_opts
            .use_system_fonts
            .get()
            .unwrap_or(defaults.use_system_fonts),
        font_opts.font_paths.as_slice(),
    )
}

/// A datetime provider that provides a fixed date.
#[tracing::instrument]
#[comemo::memoize]
pub fn datetime_provider(timestamp: UtcDateTime) -> Result<Arc<Time>, String> {
    Ok(Arc::new(
        Time::fixed(Datetime::Datetime(PrimitiveDateTime::new(
            timestamp.date(),
            timestamp.time(),
        )))
        .map_err(|err| format!("failed to create fixed compilation timestamp: {err}"))?,
    ))
}

/// Provides the library with additional inputs and test augmentations.
///
/// Inputs are exposed to the world/test via `sys.inputs`, augmentations are
/// exposed as additional functions and modules.
///
/// See [`tytanic_library`] for information regarding augmentation.
#[tracing::instrument]
#[comemo::memoize]
pub fn library_provider(augment: bool, inputs: Option<Dict>) -> Arc<LazyHash<Library>> {
    Arc::new(LazyHash::new(match (augment, inputs) {
        (true, Some(inputs)) => augmented_library(|builder| builder.with_inputs(inputs)),
        (true, None) => augmented_default_library(),
        (false, Some(inputs)) => Library::builder().with_inputs(inputs).build(),
        (false, None) => Library::default(),
    }))
}

/// A set of providers used to construct worlds.
pub struct Providers {
    project_files: Arc<dyn ProvideFile>,
    template_files: Option<Arc<dyn ProvideFile>>,
    fonts: Arc<dyn ProvideFont>,
    datetime: Arc<Time>,
}

impl Providers {
    pub fn new(
        project: &Project,
        package_opts: &PackageOptions,
        font_opts: &FontOptions,
        compile_opts: &CompileOptions,
    ) -> eyre::Result<Providers> {
        Ok(Self {
            project_files: project_file_provider(project, package_opts),
            template_files: project.manifest().and_then(|m| {
                m.template
                    .is_some()
                    .then(|| template_file_provider(project, package_opts))
            }),
            fonts: font_provider(font_opts, &project.project_config().defaults),
            datetime: datetime_provider(compile_opts.timestamp)
                .map_err(|error| eyre::eyre!(error))?,
        })
    }
}

impl Providers {
    /// Constructs a world for unit test creation.
    pub fn system_world(&self, source: Source) -> NewTestWorld {
        NewTestWorld(
            ComposedWorld::builder()
                // BUG: This is wrong for tests that get created with annotations.
                .library_provider(library_provider(true, None))
                .file_provider(self.project_files.clone())
                .font_provider(self.fonts.clone())
                .datetime_provider(self.datetime.clone())
                .build(source.id()),
            source,
        )
    }

    /// Constructs a world for unit tests.
    ///
    /// The `alternative_library` argument can be assembled by test code to e.g. provide additional
    /// system inputs.
    pub fn unit_world(
        &self,
        project: &Project,
        test: UnitTestRef<'_>,
        is_ref: bool,
    ) -> ComposedWorld {
        let id = if is_ref {
            project.unit_test_ref_script_id(test.id())
        } else {
            project.unit_test_script_id(test.id())
        };

        ComposedWorld::builder()
            .library_provider(library_provider(true, Some(test.inputs(project))))
            .file_provider(self.project_files.clone())
            .font_provider(self.fonts.clone())
            .datetime_provider(self.datetime.clone())
            .build(id)
    }

    /// Constructs a world for template tests.
    ///
    /// Panics if the project has no manifest.
    pub fn template_world<'w>(
        &'w self,
        project: &Project,
        _test: &'w TemplateTest,
    ) -> ComposedWorld {
        let id = project
            .template_entrypoint_id()
            .expect("Providers::template_world must not be called without template test");

        ComposedWorld::builder()
            .library_provider(library_provider(false, None))
            .file_provider(self.template_files.as_ref().unwrap().clone())
            .font_provider(self.fonts.clone())
            .datetime_provider(self.datetime.clone())
            .build(id)
    }
}

pub struct NewTestWorld(ComposedWorld, Source);

impl World for NewTestWorld {
    fn library(&self) -> &LazyHash<Library> {
        self.0.library()
    }

    fn book(&self) -> &LazyHash<FontBook> {
        self.0.book()
    }

    fn main(&self) -> FileId {
        self.1.id()
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        if id == self.1.id() {
            Ok(self.1.clone())
        } else {
            self.0.source(id)
        }
    }

    fn file(&self, id: FileId) -> FileResult<Bytes> {
        if id == self.1.id() {
            Ok(Bytes::new(self.1.text().to_owned()))
        } else {
            self.0.file(id)
        }
    }

    fn font(&self, index: usize) -> Option<Font> {
        self.0.font(index)
    }

    fn today(&self, offset: Option<Duration>) -> Option<Datetime> {
        self.0.today(offset)
    }
}

impl DiagnosticWorld for NewTestWorld {
    fn name(&self, id: FileId) -> String {
        format!("{id:?}")
    }
}

#[cfg(test)]
mod tests {
    use clap::Parser;
    use typst::foundations::Value;
    use tytanic_core::UnitId;
    use tytanic_core::UnitTest;
    use tytanic_core::project::ShallowProject;
    use tytanic_core::test::AsUnitTestRef;
    use tytanic_utils::fs::TempTestEnv;

    use super::*;

    const MANIFEST: &str = r#"
        [package]
        name = "test-package"
        version = "0.1.0"
        entrypoint = "lib.typ"

        [template]
        path = "template"
        entrypoint = "main.typ"

        [tool.tytanic.default]
        inputs = { default = "project", overridden = "project" }
    "#;

    #[derive(Parser)]
    struct Options {
        #[command(flatten)]
        package: PackageOptions,

        #[command(flatten)]
        font: FontOptions,

        #[command(flatten)]
        compile: CompileOptions,
    }

    fn make_inputs(pairs: &[(&str, &str)]) -> Dict {
        pairs
            .iter()
            .map(|&(k, v)| (k.into(), Value::Str(v.into())))
            .collect()
    }

    fn get_global(library: &Library, name: &str) -> Option<Value> {
        library
            .global
            .scope()
            .get(name)
            .map(|binding| binding.read().clone())
    }

    fn get_sys_inputs(library: &Library) -> Dict {
        let Some(Value::Module(sys)) = get_global(library, "sys") else {
            panic!("library must contain the `sys` module");
        };

        match sys.scope().get("inputs").map(|binding| binding.read()) {
            Some(Value::Dict(dict)) => dict.clone(),
            other => panic!("`sys.inputs` must be a dictionary, got {other:?}"),
        }
    }

    fn assert_augmented(library: &Library) {
        assert!(matches!(
            get_global(library, "test"),
            Some(Value::Module(_))
        ));
        assert!(matches!(get_global(library, "catch"), Some(Value::Func(_))));
        assert!(matches!(
            get_global(library, "assert-panic"),
            Some(Value::Func(_))
        ));
    }

    fn assert_not_augmented(library: &Library) {
        assert!(get_global(library, "test").is_none());
        assert!(get_global(library, "catch").is_none());
        assert!(get_global(library, "assert-panic").is_none());
    }

    fn run_with_providers(f: impl FnOnce(&Project, &Providers)) {
        TempTestEnv::run_no_check(
            |root| {
                root.setup_file("typst.toml", MANIFEST)
                    .setup_file("lib.typ", "")
                    .setup_file("template/main.typ", "")
                    .setup_file("tests/plain/test.typ", "Hello World")
                    .setup_file(
                        "tests/annotated/test.typ",
                        "/// [input: overridden=annotation]\n\
                         /// [input: extra=annotation]\n\
                         Hello World",
                    )
            },
            |root| {
                let project = ShallowProject::new(root, None).load().unwrap();
                let package = PackageOptions::default();
                let font = FontOptions::default();
                let compile = CompileOptions::default();
                let providers = Providers::new(&project, &package, &font, &compile).unwrap();

                f(&project, &providers);
            },
        );
    }

    fn unit_test(project: &Project, id: &str) -> UnitTest {
        UnitTest::load(project, UnitId::new(id).unwrap()).expect("test must exist")
    }

    #[test]
    fn test_library_provider_augmented() {
        for inputs in [None, Some(make_inputs(&[("key", "value")]))] {
            assert_augmented(&library_provider(true, inputs));
        }
    }

    #[test]
    fn test_library_provider_not_augmented() {
        for inputs in [None, Some(make_inputs(&[("key", "value")]))] {
            assert_not_augmented(&library_provider(false, inputs));
        }
    }

    #[test]
    fn test_library_provider_inputs() {
        let expected = make_inputs(&[("foo", "bar"), ("baz", "qux")]);

        for augment in [true, false] {
            let library = library_provider(augment, Some(expected.clone()));
            assert_eq!(get_sys_inputs(&library), expected, "augment: {augment}");
        }
    }

    #[test]
    fn test_library_provider_no_inputs() {
        for augment in [true, false] {
            let library = library_provider(augment, None);
            assert_eq!(get_sys_inputs(&library), Dict::new(), "augment: {augment}");
        }
    }

    #[test]
    fn test_unit_world_uses_project_default_inputs() {
        run_with_providers(|project, providers| {
            let test = unit_test(project, "plain");
            let expected = make_inputs(&[("default", "project"), ("overridden", "project")]);

            for is_ref in [false, true] {
                let world = providers.unit_world(project, test.as_unit_test_ref(), is_ref);
                assert_augmented(world.library());
                assert_eq!(
                    get_sys_inputs(world.library()),
                    expected,
                    "is_ref: {is_ref}"
                );
            }
        });
    }

    #[test]
    fn test_unit_world_uses_annotated_inputs() {
        run_with_providers(|project, providers| {
            let test = unit_test(project, "annotated");
            let expected = make_inputs(&[
                ("default", "project"),
                ("overridden", "annotation"),
                ("extra", "annotation"),
            ]);

            for is_ref in [false, true] {
                let world = providers.unit_world(project, test.as_unit_test_ref(), is_ref);
                assert_augmented(world.library());
                assert_eq!(
                    get_sys_inputs(world.library()),
                    expected,
                    "is_ref: {is_ref}"
                );
            }
        });
    }

    #[test]
    fn test_template_world_uses_default_library() {
        run_with_providers(|project, providers| {
            let test = TemplateTest::load(project).expect("template test must exist");
            let world = providers.template_world(project, &test);

            assert_not_augmented(world.library());
            assert_eq!(get_sys_inputs(world.library()), Dict::new());
        });
    }

    #[test]
    fn test_system_world_uses_augmented_library() {
        run_with_providers(|_, providers| {
            let world = providers.system_world(Source::detached("Hello World"));

            assert_augmented(world.library());
            assert_eq!(get_sys_inputs(world.library()), Dict::new());
        });
    }
}
