# slopguard

`slopguard` is a command-line tool written in Rust that checks your repository using rules you write in a single file (`slopguard.toml`).

It does three concrete jobs:
1. **Checks imports between folders or crates** so one part of your code does not accidentally import another part it should stay separated from.
2. **Scans source files for banned patterns and workaround comments** (for example `.unwrap()`, `setTimeout(`, `TODO`, `FIXME`, `hack`).
3. **Runs your real CLI commands and HTTP endpoints** to confirm they return the expected exit code, output text, JSON fields, and response time.

At the end, it returns a clear exit code (`0` = Pass, `1` = Fail, `2` = Blocked) and saves a report in `.slopguard/evidence/evidence.md` and `.slopguard/evidence/evidence.json`.

Live documentation: **https://vinisilva0010.github.io/slopguard/**

---

## 1. Installation

**Option A — Pre-built binary (Linux / macOS):**
```bash
curl -fsSL [https://raw.githubusercontent.com/Vinisilva0010/slopguard/main/install.sh](https://raw.githubusercontent.com/Vinisilva0010/slopguard/main/install.sh) | sh
```

**Option B — Build from source with Cargo (any OS):**
```bash
cargo install --git [https://github.com/Vinisilva0010/slopguard.git](https://github.com/Vinisilva0010/slopguard.git) slopguard-cli
```

Confirm it works:
```bash
slopguard --help
```

---

## 2. Step-by-Step Example (From Zero to First Run)

### Step 1: Create `slopguard.toml` in your project
Go to your project folder and run:
```bash
slopguard init
```
`slopguard` looks for `Cargo.toml`, `package.json`, or `pyproject.toml` and generates a starter `slopguard.toml` matching your language.

### Step 2: Run all checks
```bash
slopguard all
```

### What a PASS looks like in the terminal
```text
[FINAL: Pass] projeto: slopguard
[Pass] suite: architecture-and-slop
[Pass] suite: runtime-invariants
  * [Pass] CLI Help (cli) - Passou (exit=0, 120ms).
  * [Pass] Contrato JSON do check arquitetural (cli) - Passou (exit=0, 60ms).
Evidencias geradas:
  - JSON: .slopguard/evidence/evidence.json
  - Markdown (PR): .slopguard/evidence/evidence.md
```

### What a FAIL looks like in the terminal
If someone adds `.unwrap()` or a forbidden import, `slopguard` stops with exit code `1`, shows the exact file and line, and prints the `fix_hint` you wrote:
```text
[Fail] suite: architecture-and-slop
  - (no-unwrap-in-prod) [src/parser.rs:42]: Avoid .unwrap() in production code.
    como corrigir: Propagate the error with '?' or handle it with match.
```

### What BLOCKED looks like (exit code `2`)
If a runtime check needs an environment variable (like `DATABASE_URL`) that is not set, or an HTTP server that is turned off, `slopguard` does **not** pretend the check passed and does **not** call it a code bug. It exits with code `2` (`BLOCKED`) and tells you what is missing:
```text
[Blocked] suite: runtime-invariants
  * [Blocked] Health Endpoint (http) - Bloqueado: servico inacessivel (2ms).
  - (api-health) [[http://127.0.0.1:8080/health](http://127.0.0.1:8080/health)]: Servico indisponivel ou erro de transporte
    como corrigir: Suba o servico em '[http://127.0.0.1:8080/health](http://127.0.0.1:8080/health)' antes de rodar slopguard verify.
```

---

## 3. All Commands Explained

| Command | What it reads | What it does | Exit code |
| --- | --- | --- | --- |
| `slopguard init` | Project files (`Cargo.toml`, `package.json`, `pyproject.toml`) | Creates `slopguard.toml` automatically. Use `--force` to overwrite. | `0` |
| `slopguard check` | `slopguard.toml` + source files | Checks import rules, banned patterns, and comments. Add `--json` for JSON output. | `0` or `1` |
| `slopguard verify` | `slopguard.toml` | Runs CLI commands and HTTP requests and validates their output. Add `--json` for JSON output. | `0`, `1`, or `2` |
| `slopguard all` | `slopguard.toml` + source files | Runs `check` + `verify` and writes `.slopguard/evidence/evidence.json` and `evidence.md`. | `0`, `1`, or `2` |
| `slopguard map` | `slopguard.toml` | Prints a short summary of your architecture rules and runtime checks. | `0` |
| `slopguard graph` | `crates/*/Cargo.toml` or `src/*` | Builds the real dependency graph. Use `--mermaid` for a Mermaid diagram, `--json` for JSON, or `--out file.mmd` to save it. | `0` (clean) or `1` (forbidden edge found) |
| `slopguard diff a.json b.json` | Two `evidence.json` files | Compares an older run (`a.json`) with a newer run (`b.json`) and fails if verdicts got worse or latency increased past `--max-latency-increase-pct` (default `50`). | `0` or `1` |

---

## 4. How `slopguard.toml` Works (Field by Field)

You only need to include the sections you want to use.

### Project settings
```toml
[project]
name = "my-app"
ignore_dirs = [".git", "target", "node_modules", "dist", ".slopguard"]
```
- `name`: project name shown in reports.
- `ignore_dirs`: folders skipped when scanning files.

### Architecture rules (block forbidden imports)
```toml
[[architecture.rules]]
id = "domain-no-infra"
from = "src/domain"
forbid_import = "infrastructure"
fix_hint = "Move shared types to domain; do not import infrastructure from domain."
```
- `from`: folder prefix to watch.
- `forbid_import`: module, crate, or folder name that files inside `from` are not allowed to import.
- `fix_hint`: exact instruction printed when the rule fails.

Supported languages: Rust (`use`, `extern crate`, `Cargo.toml`), TypeScript/JavaScript (`import`, `require`), Python (`import`, `from`), and Go.

### Code slop and banned pattern rules
```toml
[slop]
max_comment_ratio = 0.25
forbid_workaround_comments = true

[[slop.banned_patterns]]
id = "no-unwrap"
pattern = ".unwrap()"
is_regex = false
include_extensions = ["rs"]
exclude_files = ["src/test_helpers.rs"]
message = "Do not use .unwrap() in production code."
fix_hint = "Return a Result and use '?' or handle None/Err explicitly."
```
- `max_comment_ratio`: fails if regular comments exceed this fraction of non-empty lines (ignores Rust doc-comments `///` and `//!`, and skips files shorter than 10 lines).
- `forbid_workaround_comments`: flags comments containing `workaround`, `quick fix`, `temporary fix`, `hack`, `gambiarra`, `FIXME`, or `TODO`.
- `is_regex`: `false` matches plain text; `true` compiles `pattern` as a regular expression.

### Runtime CLI checks
```toml
[[runtime.checks]]
id = "cli-help"
feature = "CLI Help"
command = "cargo run --quiet -- --help"
require_env = []
expect_exit_code = 0
expect_stdout_contains = ["Usage:"]
forbid_stderr_contains = ["panicked at"]
expect_json_keys = []
max_duration_ms = 5000
timeout_ms = 30000
idempotent = true
```
- `require_env`: env vars that must exist; if any is missing, returns `BLOCKED`.
- `expect_json_keys`: parses `stdout` as JSON and checks that every listed key exists.
- `max_duration_ms`: fails if the command finishes slower than this budget.
- `timeout_ms`: kills the command if it hangs longer than this limit (default `30000` ms).
- `idempotent`: if `true`, runs the command twice and fails if the two runs return different exit codes or stdout.

### Runtime HTTP checks
```toml
[[runtime.http_checks]]
id = "api-health"
feature = "Health Endpoint"
url = "[http://127.0.0.1:8080/health](http://127.0.0.1:8080/health)"
method = "GET"
expect_status = 200
expect_body_contains = ["ok"]
expect_json_keys = ["status"]
max_duration_ms = 500
timeout_ms = 3000
```
If the server is offline or unreachable, `slopguard` returns `BLOCKED`. If the server responds with the wrong status code, missing text/JSON key, or slow latency, it returns `FAIL`.

---

## 5. System Design (How `slopguard` Works Inside)

`slopguard` is split into **4 Rust crates** inside one Cargo workspace. Each crate has one clear job and strict dependency rules:

```text
crates/
├── slopguard-core/     -> Shared data structures (Config, Verdict, Diagnostic, EvidenceBundle, diff)
│                          Depends on: NO internal crates
│
├── slopguard-arch/     -> Static analysis:
│                          - detect.rs: detects Rust / Node / Python for `slopguard init`
│                          - graph.rs:  reads Cargo.toml or src/* imports to build ASCII/Mermaid/JSON graphs
│                          - lib.rs:    scans files for boundary violations, banned patterns, and comments
│                          Depends on: slopguard-core ONLY
│
├── slopguard-runtime/  -> Dynamic execution:
│                          - spawns shell commands with piped stdout/stderr reader threads + try_wait() timeout
│                          - calls HTTP endpoints synchronously using ureq (no Tokio/async runtime needed)
│                          - checks exit codes, text, JSON keys, latency, and idempotency
│                          Depends on: slopguard-core ONLY
│
└── slopguard-cli/      -> Entrypoint binary (`slopguard`):
                           - parses CLI flags with clap
                           - calls arch and/or runtime
                           - writes .slopguard/evidence/evidence.json and evidence.md
                           - maps final Verdict to process exit code (0, 1, or 2)
                           Depends on: core, arch, runtime
```

### What happens step by step when you run `slopguard all`

1. **`slopguard-cli`** reads `slopguard.toml` using `Config::load` from `slopguard-core`.
2. **`slopguard-arch`** walks the repository (skipping `ignore_dirs`), checks architecture rules, banned patterns, and comments, and returns a `CheckReport`.
3. **`slopguard-runtime`** runs each CLI command (enforcing `timeout_ms`) and each HTTP check, recording an `EvidenceItem` (verdict + duration in ms + summary) for every check, and returns a second `CheckReport`.
4. **`EvidenceBundle::from_reports`** combines both reports using strict precedence:
   - If any report is `Fail` -> final verdict is **`Fail`** (exit `1`).
   - Else if any report is `Blocked` -> final verdict is **`Blocked`** (exit `2`).
   - Else -> final verdict is **`Pass`** (exit `0`).
5. **`EvidenceBundle::write_to_dir`** saves `.slopguard/evidence/evidence.json` and `.slopguard/evidence/evidence.md`.
6. **Compiler & CI guardrails:** The root `Cargo.toml` denies `clippy::unwrap_used`, `expect_used`, `panic`, `todo`, and `unimplemented` across the entire workspace. GitHub Actions (`.github/workflows/ci.yml`) runs `clippy`, `cargo test`, and `slopguard all` on every push and posts `evidence.md` as a Pull Request comment.

---

## 6. Using `slopguard` with AI Coding Agents

If you use Cursor, Claude Code, Codex, or another coding agent, copy [`skills/slopguard/SKILL.md`](skills/slopguard/SKILL.md) or [`AGENTS.md`](AGENTS.md) into your repository. The agent loop is simply:
1. Run `slopguard map` before editing to see the rules.
2. Make the code change.
3. Run `slopguard all --json` and fix any error using its `fix_hint`.
4. Attach `.slopguard/evidence/evidence.md` to the Pull Request.
