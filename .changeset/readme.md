# Changesets

Each Markdown file here holds one pending release note for the `stone` crate in `Cargo.toml`. Use `patch` for a fix or `minor` for a feature. Mark breaking changes explicitly and show the replacement syntax.

Read the other pending notes first. Update the same file for related changes. Check the latest GitHub issues and include `Fixes #123` when applicable.

At release time, combine the pending notes under `## X.Y.Z` in `CHANGELOG.md`, update the Cargo version and lockfile, then remove the consumed notes. Keep published sections intact. Stone uses Cargo, so no npm versioning step is required.
