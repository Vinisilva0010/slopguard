<div align="center">

# SLOPGUARD

**Deterministic architecture guardrails, slop detection, and runtime invariant verification for AI-assisted repositories.**

[[https://img.shields.io/badge/Version-0.4.0-38BDF8?style=for-the-badge]](https://github.com/Vinisilva0010/slopguard/releases)
[[https://img.shields.io/badge/Rust-1.80%2B-0B0F19?style=for-the-badge&logo=rust&logoColor=38BDF8]](https://www.rust-lang.org/)
[[https://img.shields.io/badge/License-MIT-10B981?style=for-the-badge]](LICENSE)
[[https://img.shields.io/badge/Verdicts-PASS%20%7C%20FAIL%20%7C%20BLOCKED-F59E0B?style=for-the-badge]](#exit-codes)
[[https://img.shields.io/badge/Docs-Website-38BDF8?style=for-the-badge]](https://vinisilva0010.github.io/slopguard/)

</div>

---

## Why `slopguard`?

AI coding agents write code fast, but prompts alone do not enforce quality. A rule in a Markdown file is a polite request; a deterministic check in code is a fact.

`slopguard` turns repeated agent corrections into a single, fast Rust binary that enforces:

1. **Architecture Boundaries & Graph** — Block forbidden imports between layers/crates (Rust, TypeScript/JS, Python, Go, and `Cargo.toml`) and export live ASCII, Mermaid, or JSON dependency graphs.
2. **Slop & Escape-Hatch Detection** — Ban risky patterns (like `.unwrap()` or `setTimeout` hacks), cap comment noise, and block workaround comments (`TODO`, `FIXME`, `hack`, `quick fix`) that agents copy and spread.
3. **Runtime Invariants with Timeouts** — Run real CLI commands and HTTP endpoints, checking exit codes, stdout/stderr, JSON keys, latency budgets, timeouts, and idempotency.
4. **Honest Verdicts, Diff & PR Evidence** — Generate `evidence.json` and PR-ready `evidence.md`, compare against a baseline with `slopguard diff`, and comment automatically on Pull Requests via GitHub Actions.

---

## 60-Second Quickstart

### 1. Install the binary

**Quick install (Linux / macOS):**
```bash
curl -fsSL [https://raw.githubusercontent.com/Vinisilva0010/slopguard/main/install.sh](https://raw.githubusercontent.com/Vinisilva0010/slopguard/main/install.sh) | sh
```

**Or build from source with Cargo:**
```bash
cargo install --git [https://github.com/Vinisilva0010/slopguard.git](https://github.com/Vinisilva0010/slopguard.git) slopguard-cli
```

### 2. Auto-detect your stack and initialize

```bash
slopguard init
```

`slopguard` inspects your repository (`Cargo.toml`, `package.json`, `pyproject.toml`) and generates a tailored `slopguard.toml`.

### 3. Run everything and generate PR evidence

```bash
slopguard all
```

This runs static checks and runtime invariants, then writes:
- `.slopguard/evidence/evidence.json` (for CI, `slopguard diff`, and AI agents)
- `.slopguard/evidence/evidence.md` (ready to paste or auto-comment on your Pull Request)

---

## Commands

| Command | What it does |
| --- | --- |
| `slopguard init` | Auto-detects your stack and generates `slopguard.toml` (`--force` to overwrite). |
| `slopguard check` | Runs architecture boundary rules, banned pattern rules, and comment-slop checks. |
| `slopguard verify` | Runs CLI and HTTP runtime invariants with process timeouts and idempotency checks. |
| `slopguard all` | Runs `check` + `verify` and writes the Evidence Bundle (`JSON` + `Markdown`). |
| `slopguard map` | Prints a compact Architecture & Feature Map for humans and AI agents. |
| `slopguard graph` | Builds the real dependency graph in ASCII, `--mermaid`, or `--json` (optional `--out <file>`). |
| `slopguard diff <a> <b>` | Compares two `evidence.json` files to catch verdict or latency regressions (`--max-latency-increase-pct`). |

Add `--json` to `check`, `verify`, `all`, `graph`, or `diff` for machine-readable output.

---

## Exit Codes

| Verdict | Exit Code | Meaning |
| --- | :---: | --- |
| `PASS` | `0` | Every rule and runtime invariant succeeded. |
| `FAIL` | `1` | One or more rules, invariants, timeouts, or regressions failed. Includes a `fix_hint`. |
| `BLOCKED` | `2` | A required environment variable or local service was unavailable. Never silently treated as `PASS`. |

---

## System Design

`slopguard` is structured as a 4-crate Rust workspace with strict, self-enforced boundaries (*dogfooding*). Every step in the pipeline is deterministic and produces structured data.

### High-Level Architecture & Data Flow

```text
  slopguard.toml + Source Files + Running CLI / HTTP Services
                             │
                             ▼
                  ┌────────────────────┐
                  │   slopguard-cli    │  Parses CLI flags (clap), routes commands,
                  │  (Entrypoint)      │  formats output, maps Verdict -> Exit Code
                  └─────────┬──────────┘
                            │
          ┌─────────────────┴─────────────────┐
          ▼                                   ▼
┌──────────────────────┐           ┌──────────────────────┐
│    slopguard-arch    │           │  slopguard-runtime   │
│   (Static Engine)    │           │   (Dynamic Engine)   │
├──────────────────────┤           ├──────────────────────┤
│ - Stack auto-detect  │           │ - Shell runner with  │
│ - Import graph       │           │   safe timeout_ms    │
│ - Boundary checker   │           │ - HTTP checks (ureq) │
│ - Banned patterns    │           │ - JSON contract &    │
│ - Comment slop check │           │   idempotency checks │
└──────────┬───────────┘           └──────────┬───────────┘
           │                                  │
           └────────────────┬─────────────────┘
                            ▼
                  ┌────────────────────┐
                  │   slopguard-core   │  Pure domain crate (zero internal deps):
                  │  (Domain & Proof)  │  Config, Verdict, Diagnostic (fix_hint),
                  └─────────┬──────────┘  EvidenceBundle, diff_bundles
                            │
                            ▼
     ┌───────────────────────────────────────────────┐
     │ Outputs: Terminal / --json / Exit Code 0,1,2  │
     │ Artifacts: evidence.json + evidence.md (PR)   │
     └───────────────────────────────────────────────┘
```

### How Each Crate Works

| Crate | Responsibility | Allowed Internal Dependencies |
| --- | --- | --- |
| `slopguard-core` | Pure domain models: `Config`, `Verdict` (`Pass`/`Fail`/`Blocked`), `Diagnostic` (always carrying a `fix_hint`), `CheckReport`, `EvidenceBundle`, and `diff_bundles`. | None (pure leaf crate) |
| `slopguard-arch` | Walks repository files (respecting `ignore_dirs`), detects stacks (`detect.rs`), builds deterministic dependency graphs (`graph.rs`), enforces layer boundaries, checks banned patterns (literal or regex), and flags workaround/noise comments. | `slopguard-core` only |
| `slopguard-runtime` | Executes CLI invariants using `spawn()` + piped reader threads + `try_wait()` timeout enforcement, and executes HTTP invariants via synchronous `ureq`. Checks env prerequisites, exit codes, stdout/stderr, JSON keys, latency budgets, and idempotency. | `slopguard-core` only |
| `slopguard-cli` | Thin orchestration binary (`clap`) exposing `init`, `check`, `verify`, `all`, `map`, `graph`, and `diff`, writing Evidence Bundles and returning deterministic exit codes (`0`, `1`, `2`). | `core`, `arch`, `runtime` |

### Key Engineering Decisions

1. **Verdict Aggregation Precedence (`FAIL > BLOCKED > PASS`):** A single failing check always fails the run (`exit 1`). Missing environment variables or offline HTTP services return `BLOCKED` (`exit 2`) so CI and agents never mistake a broken environment for a passing build.
2. **Synchronous & Lightweight by Design:** No Tokio or heavy async runtime. Using Rust `std::process`, `std::thread`, and synchronous `ureq` keeps compile times fast and the binary self-contained.
3. **Strict Compiler Guardrails:** Workspace-level Clippy rules deny `unwrap_used`, `expect_used`, `panic`, `todo`, and `unimplemented`, making runtime crashes structurally hard to introduce.
4. **Actionable Diagnostics:** Every `Diagnostic` requires a `fix_hint` field so AI agents and humans immediately know the root cause and how to fix it.
5. **Dogfooding in CI:** Every push and Pull Request runs `slopguard all` against `slopguard` itself and posts `.slopguard/evidence/evidence.md` as a PR comment.

---

## AI Agent Skill

Use the official skill in [`skills/slopguard/SKILL.md`](skills/slopguard/SKILL.md) with Cursor, Claude Code, Codex, or any agent supporting `SKILL.md`.

---

## Documentation Website

Visit the live docs at **https://vinisilva0010.github.io/slopguard/** or open `docs/index.html` locally.
