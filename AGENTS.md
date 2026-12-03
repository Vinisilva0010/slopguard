# Agent Engineering Contract

Keep prose minimal. Rely on deterministic checks enforced by `slopguard` and the Rust compiler.

## Before Changing Code
1. Run `slopguard map` to inspect enforced architecture boundaries and runtime features.
2. Respect workspace boundaries (`slopguard-core` has no internal dependencies; `slopguard-arch` and `slopguard-runtime` never import each other).

## Before Finishing a Task
1. Run `cargo clippy --workspace --all-targets -- -D warnings`.
2. Run `cargo test --workspace`.
3. Run `slopguard all` and verify the final verdict is `PASS` (or explicitly report `BLOCKED` with the missing prerequisite).
4. Never add workaround comments (`TODO`, `FIXME`, `hack`, `quick fix`) or `.unwrap()` in production code. Fix the root cause instead.
