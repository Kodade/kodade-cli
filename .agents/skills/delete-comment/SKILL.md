---
name: delete-comment
description: "Burn down code comments in kodade-cli: sort each comment into Tautology, Excuse, Stale or Decision Record, delete it, file an issue for every Excuse, move every Decision Record into docs/adr/, then lower the comment ratchet. Use for '/delete-comment', '/delete-comment <path>', 'burn down the comment baseline', or when scripts/check-comments.py fails CI."
---

# delete-comment — kodade-cli

Code in this repo carries no comments. `scripts/check-comments.py` bans them in
Rust (`//`, `///`, `//!`, `/* */`), Python (`#` and docstrings), shell, YAML and
TOML. Comments that existed before the ban sit in `scripts/comment-baseline.json`,
the ratchet: a file may keep up to its baselined count, new comments fail, and
CI (`--base origin/main`) fails if any file's count goes up. Allowed: a `#!`
shebang on line 1, `# noqa`, `# type: ignore`, `# shellcheck` directives.

Argument: a path or glob. With no argument, work on every file in
`scripts/comment-baseline.json`. `python3 scripts/check-comments.py --list`
prints every remaining comment; `--stats` prints totals.

## 1. Find the comments

Run `--list` for the scope. Treat a run of adjacent comment lines as one
comment. An end-of-line comment counts too.

## 2. Sort each one

Decide by reading the code around it, not the comment alone.

| Category | Test | Action |
|---|---|---|
| **Tautology** | Says what the code already says: names, types, section headers, "returns the X", doc comments that restate the signature. | Delete. |
| **Stale** | Describes code, behaviour, files, flags or issues that no longer match (check with `grep` and `git log -S`). | Delete. |
| **Excuse** | Explains away a workaround, hack, magic number, duplication, sleep/retry, `unwrap`, "for now", "yet", "temporary", "until", "can't because": the code is wrong and the comment makes it acceptable. | Delete and file an issue (§4). |
| **Decision Record** | Records a non-obvious, still-true decision whose reason the code cannot show: a platform or terminal quirk, a protocol compatibility rule, a security choice, an `unsafe` invariant (`// SAFETY:`), a reverted approach, an issue number explaining why not the obvious way. | Delete, and move the decision into an ADR (§3). |

Excuse or Decision Record? It is an Excuse if fixing the code would let the
comment go, a Decision Record if the reason holds whatever the code looks like.
If both, file the issue and write the ADR.

## 3. Decision Records into ADRs

ADRs live in `docs/adr/NNNN-<slug>.md`, numbered in order, listed in
`docs/adr/README.md`. One ADR per decision, not per comment: group comments that
state the same decision. Check for an existing ADR first and extend it.

```markdown
# NNNN. <Decision as a short statement>

- Status: Accepted
- Date: <YYYY-MM-DD the comment was removed>
- Code: `<path>` (`<type or function>`), …

## Context
<The forces: terminal or platform behaviour, issue numbers (#NNN), what went wrong before.>

## Decision
<What the code does and must keep doing.>

## Consequences
<What breaks if someone "simplifies" it; tests that guard it.>
```

Keep the original facts (issue numbers, limits, API names, escape sequences);
rewrite the sentences to make sense away from the code. Point at a type or
function, never a line number.

## 4. Excuses into issues

One issue per hack (group comments for the same hack), label `comment-debt`:

```bash
gh issue create --repo Kodade/kodade-cli --label comment-debt \
  --title "<imperative fix>" --body-file <file>
```

Body: **Where** (path and symbol), **The hack** (what the code does now),
**The removed comment** (quoted), **Fix** (what correct looks like), **Done
when** (a test or check). Write the body to a file first.

## 5. Delete cleanly

- Remove only comment text. No code, name or behaviour changes in the same
  change; a rename that makes a comment unnecessary is its own commit.
- Remove the whole line for a full-line comment. Leave at most one blank line in
  a row; `cargo fmt` cleans the rest.
- End-of-line comment: delete from the marker to end of line, plus the spaces before it.
- `//` inside string literals, raw strings (`r#"…"#`) and URLs is not a comment.
- **clap doc comments are help text.** In `crates/kodade-cli/src/cli.rs` a `///`
  on a `Parser`/`Subcommand`/`Args`/`ValueEnum` item or field becomes `--help`
  output. Convert it to `#[command(about = "…")]` / `#[arg(help = "…")]` /
  `#[value(help = "…")]` (and `long_about`/`long_help` for multi-paragraph
  ones). Clap drops a single-sentence summary's trailing period, so match the
  old output, not the old text: capture `--help` for the binary and every
  subcommand before and after, and diff them. They must be identical.
- A Python docstring that is a function's only statement must become `pass`.

## 6. Lower the ratchet and verify

```bash
python3 scripts/check-comments.py --update   # refuses to raise any count
python3 scripts/check-comments.py --base origin/main
cargo fmt --check && cargo clippy --all-targets -- -D warnings
cargo build && python3 scripts/test-with-diagnostics.py
```

Commit as `chore: delete comments in <scope>` (ADRs and baseline in the same
commit). The PR body gives the totals per category, the ADRs added, and the
issues filed.

## Worker mode

When an orchestrator splits the run, a worker does §1–§3 and §5 for its own
paths only. It writes ADR drafts to `docs/adr/drafts/<worker>-<slug>.md` (no
number), does not touch the baseline, and instead of filing issues records each
Excuse in its report. The orchestrator numbers the ADRs, files the issues and
lowers the ratchet.
