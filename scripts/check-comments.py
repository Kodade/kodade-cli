#!/usr/bin/env python3
import argparse
import ast
import io
import json
import re
import subprocess
import sys
import tokenize
from pathlib import Path

BASELINE = Path("scripts/comment-baseline.json")
SCANNED = re.compile(r"\.(rs|py|sh|ya?ml|toml)$")
SKIPPED = re.compile(r"^(docs|target)/|^\.agents/")
ALLOWED = [
    re.compile(r"^#\s*-\*-.*coding"),
    re.compile(r"^#\s*(noqa|type:\s*ignore)\b"),
    re.compile(r"^#\s*shellcheck\s"),
]


def rust_comments(text):
    out = []
    i, n, line = 0, len(text), 1

    def advance(to):
        nonlocal i, line
        line += text.count("\n", i, to)
        i = to

    while i < n:
        c, nxt = text[i], text[i + 1 : i + 2]
        if c == "/" and nxt == "/":
            end = text.find("\n", i)
            end = n if end == -1 else end
            out.append((line, line, text[i:end]))
            advance(end)
        elif c == "/" and nxt == "*":
            start, start_line, depth = i, line, 0
            j = i
            while j < n:
                if text.startswith("/*", j):
                    depth += 1
                    j += 2
                elif text.startswith("*/", j):
                    depth -= 1
                    j += 2
                    if depth == 0:
                        break
                else:
                    j += 1
            end_line = start_line + text.count("\n", start, j)
            out.append((start_line, end_line, text[start:j]))
            advance(j)
        elif c in "rb" and not (i and (text[i - 1].isalnum() or text[i - 1] == "_")):
            m = re.match(r"(br|r|b)(#*)\"", text[i : i + 300])
            if m and (m.group(1) != "b" or not m.group(2)):
                if "r" in m.group(1):
                    close = text.find('"' + m.group(2), i + m.end())
                    advance(n if close == -1 else close + 1 + len(m.group(2)))
                else:
                    advance(skip_string(text, i + m.end() - 1))
            elif text.startswith("b'", i):
                advance(skip_char(text, i + 1))
            else:
                advance(i + 1)
        elif c == '"':
            advance(skip_string(text, i))
        elif c == "'":
            advance(skip_char(text, i))
        else:
            advance(i + 1)
    return out


def skip_string(text, i):
    j = i + 1
    while j < len(text) and text[j] != '"':
        j += 2 if text[j] == "\\" else 1
    return j + 1


def skip_char(text, i):
    m = re.match(r"'(\\(x[0-9a-fA-F]{2}|u\{[0-9a-fA-F]+\}|.)|[^\\'\n])'", text[i : i + 16])
    return i + (m.end() if m else 1)


def python_comments(text):
    out = []
    try:
        for tok in tokenize.generate_tokens(io.StringIO(text).readline):
            if tok.type == tokenize.COMMENT:
                out.append((tok.start[0], tok.start[0], tok.string))
        tree = ast.parse(text)
    except (SyntaxError, tokenize.TokenError):
        return out
    for node in ast.walk(tree):
        if isinstance(node, (ast.Module, ast.ClassDef, ast.FunctionDef, ast.AsyncFunctionDef)):
            body = node.body
            if body and isinstance(body[0], ast.Expr) and isinstance(getattr(body[0], "value", None), ast.Constant):
                if isinstance(body[0].value.value, str):
                    out.append((body[0].lineno, body[0].end_lineno, "docstring"))
    return out


def hash_comments(text):
    out = []
    for idx, src in enumerate(text.split("\n"), 1):
        quote = None
        k = 0
        while k < len(src):
            c = src[k]
            if quote:
                if c == "\\" and quote == '"':
                    k += 1
                elif c == quote:
                    quote = None
            elif c in "\"'":
                quote = c
            elif c == "#" and (k == 0 or src[k - 1] in " \t"):
                out.append((idx, idx, src[k:].rstrip()))
                break
            k += 1
    return out


def comments_in(path, text):
    if path.endswith(".rs"):
        found = rust_comments(text)
    elif path.endswith(".py"):
        found = python_comments(text)
    else:
        found = hash_comments(text)
    return [
        c
        for c in found
        if not (c[0] == 1 and c[2].startswith("#!"))
        and not any(rx.match(c[2].strip()) for rx in ALLOWED)
    ]


def tracked_files():
    names = subprocess.run(
        ["git", "ls-files", "-co", "--exclude-standard"], capture_output=True, text=True, check=True
    ).stdout.split("\n")
    return sorted(f for f in names if SCANNED.search(f) and not SKIPPED.search(f) and Path(f).is_file())


def scan():
    result = {}
    for f in tracked_files():
        found = comments_in(f, Path(f).read_text(encoding="utf-8"))
        if found:
            result[f] = found
    return result


def base_baseline(ref):
    shown = subprocess.run(["git", "show", f"{ref}:{BASELINE}"], capture_output=True, text=True)
    return json.loads(shown.stdout) if shown.returncode == 0 else None


def main():
    parser = argparse.ArgumentParser(description="Ban code comments with a shrinking per-file baseline.")
    parser.add_argument("--update", action="store_true", help="rewrite the baseline from current counts")
    parser.add_argument("--list", action="store_true", help="print every comment found")
    parser.add_argument("--stats", action="store_true", help="print comment and line totals")
    parser.add_argument("--base", help="git ref whose baseline this one may not exceed")
    args = parser.parse_args()

    found = scan()
    counts = {f: len(c) for f, c in found.items()}

    if args.list:
        for f, cs in found.items():
            for start, end, body in cs:
                print(f"{f}:{start}: {body.splitlines()[0] if body else ''}")
        return 0
    if args.stats:
        lines = sum(e - s + 1 for cs in found.values() for s, e, _ in cs)
        print(f"files={len(found)} comments={sum(counts.values())} comment_lines={lines}")
        return 0
    if args.update:
        old = json.loads(BASELINE.read_text()) if BASELINE.exists() else {}
        grown = [f for f, n in counts.items() if n > old.get(f, 0)]
        if old and grown:
            print("refusing to raise the baseline for: " + ", ".join(grown), file=sys.stderr)
            return 1
        BASELINE.write_text(json.dumps(counts, indent=2, sort_keys=True) + "\n")
        print(f"baseline: {sum(counts.values())} comments in {len(counts)} files")
        return 0

    baseline = json.loads(BASELINE.read_text()) if BASELINE.exists() else {}
    failures = []
    for f, cs in found.items():
        allowed = baseline.get(f, 0)
        if len(cs) > allowed:
            failures.append(f"{f}: {len(cs)} comments, baseline allows {allowed}")
            if allowed == 0:
                failures.extend(f"  {f}:{s}: {b.splitlines()[0]}" for s, _, b in cs)
    stale = [f for f, n in baseline.items() if counts.get(f, 0) < n]
    if args.base:
        base = base_baseline(args.base)
        if base is not None and sum(baseline.values()) > sum(base.values()):
            failures.append(f"baseline grew from {sum(base.values())} to {sum(baseline.values())} against {args.base}")
        if base is not None:
            failures.extend(
                f"{f}: baseline raised from {base.get(f, 0)} to {n}" for f, n in baseline.items() if n > base.get(f, 0)
            )
    if stale:
        failures.append("baseline is higher than the code; run scripts/check-comments.py --update:")
        failures.extend(f"  {f}: {counts.get(f, 0)} < {baseline[f]}" for f in stale)
    if failures:
        print("Code comments are banned (see .agents/skills/delete-comment/SKILL.md):", file=sys.stderr)
        print("\n".join(failures), file=sys.stderr)
        return 1
    print(f"comments: {sum(counts.values())} remaining in baseline, none new")
    return 0


if __name__ == "__main__":
    sys.exit(main())
