# Working on Coil itself

To build an app with Coil, read the `AGENTS.md` that `coil new` writes (its source is `cli/stubs/new/AGENTS.md.stub`). This file is for changes to the framework.

- Read `docs/ARCHITECTURE.md` first. It has the rules for code that both compilers take, and the shared signatures.
- Test with `cargo test --workspace` and `cargo test --manifest-path cli/Cargo.toml`, on Linux or WSL. For the Postgres tests, run `PG_BIN=/path/to/pgsql/bin bash crates/coil_pg/tests/with_postgres.sh cargo test -p coil_pg -p coil_model`. Without it they say "skipped" and pass.
- Run `python3 factory/contracts.py`. If it fails, a promise, a call to the kernel, the twin or a build file changed. **Don't run it with `--approve`.** Say what changed and why, and leave that to a person.
- A change to `crates/coil_kernel/src/lib.rt` needs the same change in `reference/lib.rs`. `python3 factory/compare_twin.py` compares the two.
- Never get a proof through by weakening an `ensures`, strengthening a `requires`, or adding `proved = False`, `unproved` or `axioms`.
- After a change to the kernel, run `bazel run //crates/coil_kernel:coil_kernel.dev` for its open goals, and `bazel build //crates/... //apps/...` for the verdict.
- Say what was proved and what was only tested. A build with rustc proves nothing.
