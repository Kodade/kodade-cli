# DRAFT. The release workflow cross-compiles Intel macOS on an arm64 runner

- Status: Accepted
- Date: 2026-11-29
- Code: `.github/workflows/release.yml` (build matrix)

## Context
GitHub retired `macos-13`, the last Intel macOS runner.

## Decision
The `x86_64-apple-darwin` target builds on `macos-14` (arm64) by cross-compiling.

## Consequences
The Intel macOS artifact is built but not natively tested in the release job.
