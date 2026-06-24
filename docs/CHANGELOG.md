# [unreleased](https://github.com/typst-community/tytanic/releases/tag/)
## Highlights

## Changes
- Set the use of system fonts in the configuration file and not only as a CLI flag
- Added the `--no-user-config` flag to isolate the integration test suite
- The Typst testing extensions such as `catch` and `assert-panic` are now available as a library for other projects
- Tests are now run in parallel and reported in the order they finish in, use `--jobs 1` to run them one after another
- Update MSRV to `1.100`
- The `tests` field in the output of `tt status --json` has been renamed to `unit_tests` for forwards compatibility
- `tt new` now reports a parsing failure right away when given a template test identifier instead of an operation failure
- `tt list` now reports template tests after unit tests

## Fixes

---

# [v0.4.1](https://github.com/typst-community/tytanic/releases/tag/v0.4.1)
## Changes
- Emit hint to users about expensive reference optimization before optimizing
- Update Typst to `0.15.1`

---

# [v0.4.0](https://github.com/typst-community/tytanic/releases/tag/v0.4.0)
## Changes
- Update Typst to `0.15.0`
- The `tytanic-filter` crate is now no longer a dependency of `tytanic-core`, but the other way around
- Removed mercurial support
- `.gitignore` files are now created within the directories they ignore to avoid creating extra tracked files in the file tree
- Added `util vcs clear` to remove old tracked `.gitignore` files
- Removed `util vcs ignore`
- All features but `vendor-openssl` and `embedded-fonts` were removed from the Tytanic CLI crate

## Fixes
- Fix support for custom paths to local packages and package cache
- Fix build errors due to missing features of `typst-kit` in `tytanic-core`

---

# [v0.3.4](https://github.com/typst-community/tytanic/releases/tag/v0.3.4)
## Changes
- Added `input` annotation for configuring `sys.inputs` in tests

## Fixes
- Fixed panic on empty `ref` directory
- Fixed `tytanic util about`

---

# [v0.3.3](https://github.com/typst-community/tytanic/releases/tag/v0.3.3)
## Changes
- Update Typst to `0.14.2`

---

# [v0.3.2](https://github.com/typst-community/tytanic/releases/tag/v0.3.2)
## Changes
- Update MSRV to `1.89`
- Update Typst to `0.14.1`

---

# [v0.3.1](https://github.com/typst-community/tytanic/releases/tag/v0.3.1)
## Fixes
- Correctly resolve self-referential template paths.

---

# [v0.3.0](https://github.com/typst-community/tytanic/releases/tag/v0.3.0)
## Highlights
Tytanic now supports running templates as tests, these are available automatically as new test with the special `@template` identifier.
Static CLI completions and man-pages can now be generated using the appropriate `util` sub commands.
Finally, the project was entirely re-licensed under a dual licensing scheme and has been transferred to the typst-community organization.

## Changes
- Added template tests.
- Added `unit()` test set.
- Added `template()` test set.
- Added absolute paths to unit tests in `--json` output
- Added `template_test` to `status --json`
- Removed `is_template` form `status --json`
- `update` no longer updates all matching test, but only those which fail
- Added `--force` flag to `update` to force updating all matching tests
- Added `util completion` sub command for generating completions
- Added `util manpage` sub command for generating man pages
- Unhide non-default switches on short help
- Added `--include-persistent-references` to `util clean` sub command
- Added filter options to `util clean` sub command
- Added support for delimiters in testset raw patterns
- Re-licensed under `MIT OR Apache-2.0`
- Transferred repository to the typst-community organization
- Add support for detecting sapling as a git-compatible VCS
- Fixed panic on non-existent paths in the manifest.
- Update MSRV to `1.88`
- Update Typst to `0.14.0`
- Promote detection of nested tests to an error

## Fixes
- Don't panic when trying to update non-persistent tests
- Don't report old version of typst in `util about`
- Incorrect ignore patterns of tests
  - Use `tt util vcs ignore` to re-generate ignore files.

---

# [v0.2.2](https://github.com/typst-community/tytanic/releases/tag/v0.2.2)
## Changes
- Update MSRV to `1.84`
- Update dependencies
- Update Typst to `0.13.1`

---

# [v0.2.1](https://github.com/typst-community/tytanic/releases/tag/v0.2.1)
## Fixes
- Do not ignore critical error paths

---

# [v0.2.0](https://github.com/typst-community/tytanic/releases/tag/v0.2.0)
## Highlights
This release bumps Typst to `0.13.0` and brings plenty of improvements like annotations and config options for various export and comparison settings.
Among other things this release focuses on improved reproducibility by no longer reading system fonts by default.

> [!important]
> This release was yanked, see v0.2.1.

## Changes
- Updated to Typst `0.13.0`
- Added `--[no-]use-embedded-fonts`
- Renamed `--ignore-system-fonts` to `--no-use-system-fonts`
- Added `--use-system-fonts`
- **BREAKING CHANGE**: `--no-use-system-fonts` is now the default
- Renamed `--creation-timestamp` to `--timestamp`
- **BREAKING CHANGE**: `--timestamp` now defaults to `0`
- Wraps the help message according to the terminal width
- Renamed regression tests to unit tests
- **BREAKING CHANGE**: broken manifests will cause a hard error again
- Added `tool.tytanic.tests` manifest config option for configuring the unit test root
- Added `tool.tytanic.default` manifest config section for configuring defaults, contains options for `ppi`, `dir`, `max-deviations` and `max-delta`.
- Added `ppi`, `dir`, `max-deviations` and `max-delta` annotations.
- Raw patterns in test set expressions no longer parse `,`, `(` or `)`

## Fixes
- Don't remove references of persistent tests on `tt util clean`
- Register `compile-only()` not `compile_only()`

---

# [v0.1.3](https://github.com/typst-community/tytanic/releases/tag/v0.1.3)
## Fixes
- Don't delete persistent references on `tt run`

---

# [v0.1.2](https://github.com/typst-community/tytanic/releases/tag/v0.1.2)
## Highlights
This release adds a workflow for releasing Docker containers to `ghcr.io/typst-community/tytanic` for each subsequent.

> [!important]
> This release was yanked, see v0.1.3.

## Changes
- Added `--compare` (as inverse of `--no-compare`)
- Added `--fail-fast` (as inverse of `--no-fail-fast`)
- Renamed `--no-implicit-skip` to `--no-skip`, added `--skip`
- Renamed `--no-optimize-references` to `--no-optimize-refs`, added `--optimize-refs`
- Renamed `--no-export` to `--no-export-ephemeral`, added `--export-ephemeral`
- Removed `--promote-warnings`
- Added `--warnings`
- Added `--type`
- Added `--persistent`
- Added docker release workflow and dockerfile
- Deprecated `tt add` in favor of `tt new`
- Deprecated `tt remove` in favor of `tt delete`
- Made migration of nested tests optional

## Fixes
- Don't ignore single explicit test arguments
- Don't create default test with incorrect reference
- Fix detection of git repository
- Don't create persistent references for non-persistent tests
- Don't panic with empty annotations
- Don't panic if `tests` doesn't exist
- Don't discard warnings
- Don't panic if manifest is invalid
- Ensure commands which receive explicitly passed tests fail when a test is missing

---

# [v0.1.1](https://github.com/typst-community/tytanic/releases/tag/v0.1.1)
## Changes
- Added `tt util vcs ignore` to regenerate ignore files
- Show if template is detected in `tt status`
- Changed location of ignore files to be in the test directory itself

## Fixes
- Write correct header for mercurial ignore files
- Removed a dead asset path from the `flake.nix`
- Don't panic when optimizing reference documents
- Don't panic when running `tt add` with faulty template
- Respect `--no-fail-fast` for test failures
- Don't comparison early if `--no-fail-fast` is not used

---

# [v0.1.0](https://github.com/typst-community/tytanic/releases/tag/v0.1.0)
## Highlights
This is the initial release of Tytanic, it now hosts an mdBook using GitHub pages and contains many new features:
- test sets
- more granular comparison
- ephemeral and compile-only tests
- an augmented library
- a built-in Typst compiler

## Changes
- Added a test set DSL for filtering tests
- Added compile-only tests which only compiled
- Added ephemeral tests which create references on the go
- Added support for skipping tests using in-source annotations
- Added test templates using `tests/template.typ`
- Added an augmented standard library with special helpers for regression test
- Added `--font-path` for adding additional font search paths
- Added `--ignore-system-fonts` for disabling system fonts
- Added `--creation-timestamp` for configuring the `datetime.now()` timestamp
- Added `--max-deviations` `--min-delta` options for configuring comparison thresholds
- Added `--json` to print the output of some commands as JSON to stdout
- Added an mdBook containing various guides and reference documents
- Removed `tt config`
- Removed `tt init`
- Removed `tt uninit`
- Removed `--format`
- Changed the default test structure
- Added `tt util migrate` to migrate to the new directory structure

## Fixed
- Don't panic on `tt add` with non-default test template
- Ensure VCS ignore files are not removed when running tests
- Compress test references when running `tt update`
