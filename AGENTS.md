# tempo Workspace Rules

## Versioning on Every Commit

Before creating any git commit in this repository, always bump the **patch** version (the lowest segment in `MAJOR.MINOR.PATCH`, e.g. `0.1.1` → `0.1.2`) unless the user explicitly requests a minor/major bump or tells you to skip bumping.

Keep all version declarations in sync in the same commit:
- `package.json` (`version`)
- `package-lock.json` (root `version` and `packages[""].version`)
- `Cargo.toml` (`[workspace.package].version`)
- `Cargo.lock` (`tempo-app` and `tempo-core` package `version` entries)
- `src-tauri/tauri.conf.json` (`version`)
