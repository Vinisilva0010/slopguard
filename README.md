<div align="center">

# SLOPGUARD

**Deterministic architecture guardrails, slop detection, and runtime invariant verification for AI-assisted repositories.**

[[https://img.shields.io/badge/Rust-1.80%2B-0B0F19?style=for-the-badge&logo=rust&logoColor=38BDF8]](https://www.rust-lang.org/)
[[https://img.shields.io/badge/License-MIT-10B981?style=for-the-badge]](LICENSE)
[[https://img.shields.io/badge/Verdicts-PASS%20%7C%20FAIL%20%7C%20BLOCKED-F59E0B?style=for-the-badge]](#exit-codes)
[[https://img.shields.io/badge/Docs-Website-38BDF8?style=for-the-badge]](https://vinisilva0010.github.io/slopguard/)

</div>

---

## Why `slopguard`?

AI coding agents write code fast, but prompts alone do not enforce quality. A rule in a Markdown file is a polite request; a deterministic check in code is a fact.

`slopguard` turns repeated agent corrections into a single, fast Rust binary that enforces:

1. **Architecture Boundaries** — Block forbidden imports between layers, crates, and directories (Rust, TypeScript/JS, Python, Go, and `Cargo.toml`).
2. **Slop & Escape-Hatch Detection** — Ban risky patterns (like `.unwrap()` or `setTimeout` hacks), cap comment noise, and block workaround comments (`TODO`, `FIXME`, `hack`, `quick fix`) that agents copy and spread.
3. **Runtime Invariants** — Run your real CLI commands and HTTP endpoints, checking exit codes, stdout/stderr, JSON keys, latency budgets, and idempotency.
4. **Honest Verdicts & Evidence Bundles** — Generate structured `evidence.json` and PR-ready `evidence.md` files so humans review **proof that it works**, not just line-by-line diffs.

---

## 60-Second Quickstart

### 1. Build or install the binary

```bash
git clone [https://github.com/Vinisilva0010/slopguard.git](https://github.com/Vinisilva0010/slopguard.git)
cd slopguard
cargo install --path crates/slopguard-cli
```

### 2. Initialize your repository

```bash
slopguard init
```

This creates a ready-to-edit `slopguard.toml` file in your project root.

### 3. Run everything and generate PR evidence

```bash
slopguard all
```

`slopguard` runs static architecture checks, slop detection, and runtime invariants, then writes:
- `.slopguard/evidence/evidence.json` (for CI and AI agents)
- `.slopguard/evidence/evidence.md` (ready to paste into your Pull Request)

---

## Commands

| Command | What it does |
| --- | --- |
| `slopguard init` | Generates a starter `slopguard.toml` in the current directory (`--force` to overwrite). |
| `slopguard check` | Runs architecture boundary rules, banned pattern rules, and comment-slop checks. |
| `slopguard verify` | Runs runtime invariants for CLI commands and HTTP services. |
| `slopguard all` | Runs both `check` and `verify`, and writes the Evidence Bundle (`JSON` + `Markdown`). |
| `slopguard map` | Prints a compact Architecture & Feature Map for humans and AI agents. |

Add `--json` to `check`, `verify`, or `all` for machine-readable output.

---

## Exit Codes

`slopguard` uses three honest, deterministic verdicts:

| Verdict | Exit Code | Meaning |
| --- | :---: | --- |
| `PASS` | `0` | Every rule and runtime invariant succeeded. |
| `FAIL` | `1` | One or more rules or invariants failed. Every failure includes a `fix_hint` pointing to the root cause. |
| `BLOCKED` | `2` | A required environment variable or local service was unavailable. Missing access is never silently treated as `PASS`. |

---

## Example `slopguard.toml`

```toml
[project]
name = "my-service"
ignore_dirs = [".git", "target", "node_modules", "dist", ".slopguard"]

[[architecture.rules]]
id = "domain-is-pure"
from = "src/domain"
forbid_import = "infrastructure"
fix_hint = "Keep domain logic pure; inject infrastructure through a trait/interface."

[slop]
max_comment_ratio = 0.25
forbid_workaround_comments = true

[[slop.banned_patterns]]
id = "no-unwrap-in-prod"
pattern = ".unwrap()"
include_extensions = ["rs"]
message = "Avoid .unwrap() in production code."
fix_hint = "Propagate the error with '?' or handle it explicitly."

[[runtime.checks]]
id = "cli-help"
feature = "CLI Help"
command = "cargo run --quiet -- --help"
expect_exit_code = 0
expect_stdout_contains = ["Usage:"]
max_duration_ms = 5000
idempotent = true

[[runtime.http_checks]]
id = "api-health"
feature = "Health Endpoint"
url = "[http://127.0.0.1:8080/health](http://127.0.0.1:8080/health)"
method = "GET"
expect_status = 200
expect_json_keys = ["status"]
max_duration_ms = 500
```

---

## Workspace Architecture

`slopguard` enforces its own boundaries (*dogfooding*):

```text
slopguard-cli      --> orchestrates commands and terminal/JSON output
  ├── slopguard-arch     --> static dependency graph & slop detector (depends only on core)
  ├── slopguard-runtime  --> CLI & HTTP invariant runner (depends only on core)
  └── slopguard-core     --> pure domain types, config parser, and EvidenceBundle
```

---

## Design System

Both this `README.md` and the documentation site (`docs/index.html`) follow the **Industrial Verification** visual language:

| Token | Value | Usage |
| --- | --- | --- |
| `Canvas Dark` | `#0B0F19` | Primary docs background and hero surfaces |
| `Surface Elevated` | `#111827` | Cards, sidebar, and code blocks |
| `Border Subtle` | `#1F2937` | Structural dividers and tables |
| `Accent Signal` | `#38BDF8` | Links, active navigation, and interactive highlights |
| `Status PASS` | `#10B981` | Passing checks, exit code `0` |
| `Status FAIL` | `#EF4444` | Failed invariants, exit code `1` |
| `Status BLOCKED` | `#F59E0B` | Missing env/service, exit code `2` |
| `UI Font` | `Inter, system-ui, sans-serif` | Readable prose and headings |
| `Code Font` | `JetBrains Mono, ui-monospace, monospace` | CLI commands, TOML, and verdicts |

---

## Documentation Website

Open `docs/index.html` locally in your browser or publish it with **GitHub Pages** (`Settings -> Pages -> Deploy from a branch -> main / docs`).
