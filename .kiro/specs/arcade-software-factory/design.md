# Design Document

## Overview

The factory is a set of configuration, template and script files layered onto the existing workspace. It adds no Rust gameplay code. The only Rust-adjacent edits are to the root `Cargo.toml` (markers, `exclude`, two new shared dev-dependencies) and the new `templates/` skeleton, which the Workspace never builds.

Key decisions:

- **Bash runner, agent as a sandboxed worker.** The Runner owns git, scaffolding and verification. The agent only edits files under `games/<game>/`. Success is decided by the Runner's own cargo commands, never by the agent's output.
- **Policy enforced twice.** The Runner checks Protected_Paths against the Baseline_SHA locally. CI repeats the check on `feat/**` so a manual push cannot bypass it.
- **Two markers in the root `Cargo.toml`.** The existing `default-members` lists native crates only (workspace rule), so the Runner needs `# __DEFAULT_MEMBERS__` as well as the requested `# __WORKSPACE_MEMBERS__`. This extends the request minimally to honor the existing rule.
- **`exclude = ["templates"]`** in `[workspace]` keeps template manifests from being treated as accidental members or erroring on placeholders.
- **`unexpected_cfgs` is already configured**, so no lint change is needed.
- **Kani action version.** The request names `@v1`; the existing CI uses `@v1.1`. The design uses `@v1` as requested and runs it only for crates containing `cfg(kani)`.
- **No git history rewrite.** The Runner never force-pushes, resets or amends.

## Architecture

```mermaid
flowchart TD
    A[specs/game/spec.md] --> B[factory.sh preflight]
    B --> C[branch feat/game + spec commit = Baseline_SHA]
    C --> D{games/game exists?}
    D -- no --> E[copy templates/game-skeleton, substitute, register members]
    D -- yes --> F
    E --> F[Stage A: kiro-cli core, up to 3 tries]
    F -->|cargo fmt/clippy/test pass| G[Stage B: kiro-cli desktop+wasm, up to 3 tries]
    G -->|fmt/clippy/check pass| H[Policy gate vs Baseline_SHA]
    H -->|clean| I[commit games/game, Cargo.toml, Cargo.lock]
    I --> J[git push -u remote feat/game]
    J --> K[print compare URL]
    F -->|3 failures| X[abort, no push]
    G -->|3 failures| X
    H -->|protected path touched| X
```

File layout added:

```text
.gitattributes
FACTORY.md
.kiro/steering/arcade-architecture.md
.kiro/agents/arcade-builder.json
.kiro/hooks/core-verify.json
scripts/factory.sh
specs/_template/{spec.md,scenarios.md}
templates/game-skeleton/{core,desktop,wasm}/...
.github/workflows/{ci.yml (extended), fuzz.yml}
```

## Components and Interfaces

### Runner (`scripts/factory.sh`)

Usage: `./scripts/factory.sh [--dry-run] <game-slug>`.

Structure: small functions called from `main`, each corresponding to a requirement.

| Function | Responsibility |
| --- | --- |
| `parse_args` | Accept `--dry-run` and one slug; validate `^[a-z][a-z0-9]*(-[a-z0-9]+)*$`; derive `CRATE=${SLUG//-/_}` |
| `preflight` | Check spec file, `kiro-cli` (skipped in dry run), clean tree outside `specs/<game>/`, branch `feat/<game>` absent |
| `lock_spec` | `git switch -c`, `git add -- specs/<game>`, commit, `BASELINE=$(git rev-parse HEAD)` |
| `scaffold` | Copy skeleton, `sed` placeholders in `Cargo.toml` and `.rs` files, insert members before markers |
| `run_stage <name> <prompt_fn> <verify_fn>` | Loop up to `MAX_RETRIES`, pipe prompt to `kiro-cli chat --v3 --no-interactive --agent arcade-builder`, save the prompt and transcript, run verify, keep last 80 lines of failure output |
| `report_assumptions` | Print `games/<game>/ASSUMPTIONS.md` written by the agent; warn if missing |
| `resolve_remote`, `check_base_branch` | Choose the push remote; require an up-to-date base branch |
| `verify_core`, `verify_shells` | The exact cargo commands from Requirements 10 and 11, output captured to a temp file |
| `policy_gate` | `git diff --name-only $BASELINE` plus `git ls-files --others --exclude-standard`, filtered by Protected_Paths regex |
| `publish` | Stage, commit, push, print compare URL |
| `run` wrapper | Under `--dry-run`, print `DRY-RUN: <action>` instead of executing mutating commands |

Implementation notes:

- Marker insertion uses `sed -i` with a portable form (`sed -i.bak` then remove the backup) so it works on GNU and BSD sed. Insertion is skipped if the entries are already present.
- Placeholder substitution uses `find ... -type f \( -name '*.rs' -o -name 'Cargo.toml' \)`.
- Stage prompts are built with heredocs and sent via stdin. Retry prompts append `Previous attempt failed verification. Last output:` followed by the captured tail.
- A `trap` prints which stage failed. On failure the branch and any partial work remain for inspection; nothing is pushed.
- Remote: `FACTORY_REMOTE`, else the base branch's upstream remote, else the only remote, else `origin`. Compare URL: parse `git remote get-url <remote>` for `github.com[:/]owner/repo(.git)?`.
- Logs: `target/factory/<game>-<timestamp>/` (or `FACTORY_LOG_DIR`) holds `<stage>.N.prompt`, `<stage>.N.transcript` and `<stage>.N.verify.log` for every session.
- `scripts/test-factory.sh` exercises the runner end to end with stub `kiro-cli` and `cargo`; the script only calls `main` when executed, so the test can source its helpers.
- Shell-injection safety: the slug is validated against the regex before any use, and all expansions are quoted.

### Kiro control plane

- `arcade-architecture.md`: `inclusion: always`; sections for core purity and `dt` clamping, thin shells, test layers, guardrails. It references, not duplicates, `game-core.md` and `workspace.md`.
- `arcade-builder.json`: fields `name`, `description`, `prompt`, `tools`, `allowedTools`, `resources` (pointing at the steering files). Both `tools` and `allowedTools` are `["read","write","grep","glob","shell"]`. The prompt scopes writes to `games/`.
- `core-verify.json`: schema `v1`, trigger `PostFileSave`, matcher `games/[^/\\]+/core/.*\.rs$` (accepts `/` and `\`), action `command` running a small PowerShell/Bash-neutral command. The command derives the package from the saved path in the stdin JSON; if that is not portable, it falls back to `cargo clippy --all-targets -- -D warnings && cargo test` at workspace level for the core crates (`default-members` already scopes to native crates).

### Templates

`templates/game-skeleton/core`:

- `Cargo.toml`: package `__GAME_SLUG__-core`, `thiserror.workspace = true`, `[dev-dependencies] proptest.workspace = true`, `[lints] workspace = true`.
- `src/lib.rs`: constants `FIELD_W`, `FIELD_H`, `MAX_DT`; `Game::new(seed: u64)`, `Game::tick(dt: f32)` clamping to `MAX_DT` and rejecting non-finite values; a small `Rng`; a `GameError` via `thiserror`; a unit test, a replay test and a `proptest` invariant; a `#[cfg(kani)]` module with one bounded harness.

`desktop`: macroquad `main` mirroring `star-barrage/desktop` with `window_conf`, `clock_seed()` using `miniquad::date::now()` and the loop calling `Game::tick(get_frame_time())`.

`wasm`: `crate-type = ["cdylib", "rlib"]` so the wasm tests can link, a `#[wasm_bindgen] start()` entry mirroring existing games, `[dev-dependencies] wasm-bindgen-test.workspace = true`, and `tests/smoke.rs` containing `#[wasm_bindgen_test]` that constructs a `Game` and ticks once. `index.html` mirrors existing games.

Placeholders `__GAME_SLUG__` and `__GAME_CRATE__` appear only in manifests and `.rs` files, and in `index.html` titles.

### Workspace edits (`Cargo.toml`)

- Add `# __WORKSPACE_MEMBERS__` as the last line inside `members`, `# __DEFAULT_MEMBERS__` as the last line inside `default-members`.
- Add `exclude = ["templates"]`.
- Add `proptest = "1"` and `wasm-bindgen-test = "0.3"` to `[workspace.dependencies]`.
- Leave `[workspace.lints]` as is.

### GitHub Actions

`ci.yml` is extended, not replaced. Existing `check` and `kani` jobs are kept and adjusted:

- Triggers: `push` on `main` and `feat/**`, `pull_request`, `workflow_dispatch`.
- `check`: `cargo fmt --all -- --check`, clippy, test, then the existing wasm `cargo check` steps.
- `wasm-test`: install `wasm-bindgen-cli` at the `wasm-bindgen` version in `Cargo.lock`, then for each `games/*/wasm/Cargo.toml` that contains `wasm-bindgen-test` run `cargo test -p <pkg> --target wasm32-unknown-unknown --tests` with `wasm-bindgen-test-runner` as the target runner (tests run in Node); none found means success. `wasm-pack` 0.13 is not used because it cannot parse workspace-inherited manifest fields.
- `kani`: a `detect` job outputs a JSON matrix of `-p <pkg>` for `core` crates whose sources contain `cfg(kani)`; the kani job uses `model-checking/kani-github-action@v1` with `args: -p ${{ matrix.pkg }}`. An empty matrix skips the job.
- `policy`: runs only for `refs/heads/feat/**` pushes; checks out with `fetch-depth: 0`, finds the first commit on the branch since `origin/main` touching `specs/`, allows only one `specs/<game>/` directory in that commit, and fails if any other Protected_Paths file changed in `merge-base..HEAD`.
- `factory-selftest`: `bash -n` and `shellcheck` on `scripts/*.sh`, then `bash scripts/test-factory.sh`.

`fuzz.yml`:

- `discover` job lists `games/*/fuzz/fuzz_targets/*.rs`, emits a matrix `{game, target}` and a `has_targets` flag.
- `fuzz` job `if: needs.discover.outputs.has_targets == 'true'`, with `strategy.fail-fast: false`; installs nightly and `cargo-fuzz`; restores a corpus cache keyed by game and target; runs `cargo +nightly fuzz run <target> -- -max_total_time=$SECONDS` (default 300, input `seconds`); uploads `fuzz/artifacts/**` with `actions/upload-artifact@v4` `if: failure()`.
- With no targets, `discover` succeeds and `fuzz` is skipped, so the workflow stays green.

## Data Models

| Name | Type | Source |
| --- | --- | --- |
| `SLUG` | kebab-case string | CLI argument |
| `CRATE` | snake_case string | derived from `SLUG` |
| `BASELINE` | commit SHA | `git rev-parse HEAD` after spec commit |
| `MAX_RETRIES` | integer, default 3 | constant at top of script |
| `PROTECTED_RE` | regex `^(specs|\.kiro|\.github|scripts|templates)/` | constant |
| `DRY_RUN` | 0 or 1 | flag |

## Error Handling

- Every failure exits non-zero with a one-line cause and does not push.
- Preflight failures leave the repository untouched.
- Stage failures leave the branch and working tree for debugging and print the log directory.
- In dry-run mode, a failed preflight still exits non-zero; passing preflight prints the full planned action list and exits 0.
- Marker-missing and branch-exists conditions are detected in preflight, before any mutation.
- Unparseable remote: print generic instructions instead of failing the run after a successful push.

## Testing Strategy

Property-based testing does not fit: the deliverables are shell orchestration, templates, YAML and JSON configuration, which are side-effect-driven. Correctness properties are therefore omitted and the following checks are used.

- **Syntax and lint:** `bash -n scripts/factory.sh`; `shellcheck` when available; JSON validity of agent and hook files; YAML parse of workflows.
- **Dry-run smoke test (Req 7, 8, 9, 18):** create a temporary `specs/_demo/spec.md` on a scratch copy of the repo, run `./scripts/factory.sh --dry-run _demo`-style cases; verify exit codes for missing slug, invalid slug, missing spec, dirty tree and existing branch, and that no git state changed.
- **Scaffold test (Req 5, 9):** in a scratch copy, run the `scaffold` function with a fake slug (for example `demo-dash`), then run `cargo fmt --all -- --check`, `cargo clippy -p demo-dash-core --all-targets -- -D warnings`, `cargo test -p demo-dash-core`, and `cargo check -p demo-dash-wasm --target wasm32-unknown-unknown`. This proves the skeleton compiles and the marker insertion is correct. The scratch copy is deleted afterwards.
- **Policy gate test (Req 12):** in a scratch repository, touch a file under each Protected_Path and confirm non-zero exit; confirm clean state passes.
- **Stubbed agent test (Req 10, 11):** put a fake `kiro-cli` on `PATH` that fails twice then succeeds, to confirm the retry loop, failure-tail injection and abort after three failures.
- **Workspace regression (Req 1, 18):** `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, and `git diff --stat -- games/` showing no changes.
- **Workflows:** validate YAML syntax locally; behavior is confirmed on the first `feat/**` push.

## Requirement Coverage

| Requirements | Covered by |
| --- | --- |
| 1, 18 | Workspace regression checks; no edits under `games/` |
| 2 | `arcade-architecture.md` |
| 3 | `arcade-builder.json` |
| 4 | `core-verify.json` |
| 5, 6 | `templates/`, `specs/_template/`, root `Cargo.toml` edits |
| 7 to 13 | `scripts/factory.sh` |
| 14 | `.gitattributes` |
| 15, 16 | `ci.yml`, `fuzz.yml` |
| 17 | `FACTORY.md` |
