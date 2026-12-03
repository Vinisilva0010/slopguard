---
name: slopguard
description: Enforce architecture boundaries, detect code slop, and run runtime invariants with verifiable PR evidence using slopguard.
---

# Slopguard Verification Workflow

Use this workflow before and after editing code in any repository configured with `slopguard.toml`.

## 1. Map Before Editing
Run `slopguard map` and `slopguard graph` to inspect enforced boundaries, banned patterns, and runtime features before changing code.

## 2. Verify After Editing
Run `slopguard all --json` to execute:
- Static architecture boundary checks
- Banned pattern and workaround-comment checks
- Runtime CLI and HTTP invariants with timeouts and idempotency

## 3. Interpret Honest Verdicts
- `PASS` (exit `0`): Ready for review. Attach `.slopguard/evidence/evidence.md` to the PR.
- `FAIL` (exit `1`): Read every diagnostic's `fix_hint` and fix the root cause in code. Never add workaround comments (`TODO`, `FIXME`, `hack`, `quick fix`) or disable checks.
- `BLOCKED` (exit `2`): A required environment variable or local service is missing. Report the exact blocker honestly instead of assuming success.

## 4. Check for Regressions
When a baseline exists, run:
```bash
slopguard diff baseline-evidence.json .slopguard/evidence/evidence.json
```
Fix any verdict or latency regression before merging.
