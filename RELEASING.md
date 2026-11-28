# Releasing sml-kit

A release is the maintainer's act; this is the checklist.

1. **Gates green**: `just ci` locally and the CI workflow on `main`, including the corpus
   job.
2. **Changelog**: every public change is in it; move *Unreleased* to the new version with
   the date. After the first release, also run `cargo semver-checks`.
3. **Version**: bump `Cargo.toml`; check the README's install snippet and the site.
4. **Package**: `cargo package --list` holds `src/`, `examples/`, README, CHANGELOG and
   the licences, and no corpus file; `cargo publish --dry-run`.
5. **Docs**: `RUSTDOCFLAGS="--cfg docsrs" cargo +nightly doc --all-features` renders without
   warnings; the front page has no repository-relative links.
6. **Tag**: `git tag vX.Y.Z && git push --tags`. The *Release* workflow
   (`.github/workflows/release.yml`) checks the tag against `Cargo.toml`, runs the tests,
   publishes to crates.io with trusted publishing (environment `crates-io`; a version
   already on crates.io is skipped) and creates the GitHub release from the CHANGELOG section. The
   *Pages* workflow rebuilds the site on every push to `main`.
