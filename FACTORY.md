# Arcade software factory

You write a spec. `scripts/factory.sh` has a headless Kiro agent build the game on a feature branch. GitHub Actions checks the result. You open the pull request yourself.

## Prerequisites

- `kiro-cli` in `PATH` (not needed for `--dry-run`).
- Rust with the WASM target: `rustup target add wasm32-unknown-unknown`.
- `git`, with a remote that points to GitHub. The runner pushes to `FACTORY_REMOTE` if set, otherwise the upstream remote of `main`, otherwise the only remote, otherwise `origin`.
- Bash. On Windows, run the script from WSL or Git Bash. `.gitattributes` keeps `*.sh` at LF endings.
- `main` checked out and equal to the remote's `main` (`git switch main && git pull`). Factory changes (`scripts/`, `.github/`, `.kiro/`, `templates/`) must be merged to `main` through their own pull request first. Otherwise CI's policy job fails on the game branch.
- A clean working tree. The only changes allowed are under `specs/<game>/`. Delete scratch directories such as test games under `games/`.
- The agent profile in the kiro-cli V3 format. kiro-cli rewrites an older profile on first use, and that rewrite fails the policy gate. The runner refuses to start until the upgraded profile is committed.
- Optional: `cargo-kani`, and `wasm-bindgen-test-runner` (from `cargo install wasm-bindgen-cli --version <wasm-bindgen version in Cargo.lock>`) with Node. When present, the runner also runs Kani and the wasm smoke test. When missing, it prints a warning and those checks run only in CI. The smoke test runs in Node, so it must not require a browser. `wasm-pack` is not used, because version 0.13 cannot read manifests that inherit `license` and other fields from the workspace.

Environment overrides: `FACTORY_REMOTE=<remote>` picks the remote, and `FACTORY_BASE=<branch>` changes the base branch from `main`.

## 1. Author the spec

1. Copy `specs/_template/` to `specs/<game>/`. The slug is lowercase kebab-case, for example `comet-dodge`.
2. Fill in `spec.md` (world, controls, physics and timing bounds, win and loss states, acceptance criteria, invariants) and `scenarios.md` (seed, inputs, frame count, expected outcome).
3. Leave the changes uncommitted. The runner commits them.

Game and package names must be original. Do not reuse names of existing commercial games.

## 2. Run the factory

```sh
./scripts/factory.sh --dry-run <game>   # checks only, changes nothing
./scripts/factory.sh <game>
```

In order, the runner:

1. Runs preflight: the slug is valid, `specs/<game>/spec.md` exists, `kiro-cli` exists, the agent profile is upgraded, a remote can be chosen, `main` is checked out and matches the remote's `main`, nothing changed outside `specs/<game>/`, and branch `feat/<game>` does not exist.
2. Creates `feat/<game>` and commits `specs/<game>/`. That commit is the baseline.
3. Copies `templates/game-skeleton` to `games/<game>` and adds the three crates to the root `Cargo.toml`. If `games/<game>` already exists, it skips this step.
4. Runs Stage A (`core`), then Stage B (`desktop` and `wasm`). Each is a fresh `kiro-cli chat --v3 --no-interactive --agent arcade-builder` session. The runner runs fmt, clippy, and test or check itself after each session. It does not trust the agent's report.
5. Prints `games/<game>/ASSUMPTIONS.md`, where the agent records each place the spec was ambiguous, contradictory or silent, and what it chose. Read it before opening the PR. The file is committed with the game. If it is missing, the runner warns but continues.
6. Applies the policy gate.
7. Commits `games/<game>`, `Cargo.toml` and `Cargo.lock`, runs `git push -u <remote> feat/<game>`, and prints a GitHub compare URL. It never creates a PR.

### `--dry-run`

Runs the preflight checks and prints the planned actions prefixed with `DRY-RUN:`. It creates no branch or commit, does not call `kiro-cli`, does not change files, and does not push.

### `MAX_RETRIES`

`MAX_RETRIES` is 3 and is a constant at the top of `scripts/factory.sh`. If verification fails, the runner starts a new session, and its prompt includes the last 80 lines of the failure output. After 3 failed sessions in a stage, the runner exits non-zero and commits and pushes nothing. The branch and any files already written stay in your working tree.

### Logs

Each run writes to `target/factory/<game>-<timestamp>/` (git-ignored), or to `FACTORY_LOG_DIR` if set. For every session N of a stage there are three files: `<stage>.N.prompt` (what the agent was told), `<stage>.N.transcript` (everything the agent printed) and `<stage>.N.verify.log` (the runner's cargo output). Start there when a stage fails.

### Testing the runner

`bash scripts/test-factory.sh` runs the runner against throwaway repos in a temp directory, with stub `kiro-cli`, `cargo`, `cargo-kani`, `wasm-bindgen-test-runner` and `node` commands. It covers argument parsing, every preflight check, a full run, retries, the abort after `MAX_RETRIES`, the policy gate, the assumptions report and compare-URL parsing. CI runs it in the `factory-selftest` job together with `bash -n` and `shellcheck`. Run it after any change to `scripts/factory.sh`.

### Policy gate

After Stage B, the runner lists every file changed since the baseline commit (committed, staged, unstaged and untracked). If any is under `specs/`, `.kiro/`, `.github/`, `scripts/` or `templates/`, it prints the paths and exits non-zero without committing or pushing. The agent cannot edit its own rules, the spec or CI. The same check runs in CI on `feat/**` pushes. In CI, the first commit that touches `specs/` may change only one `specs/<game>/` directory, and no later commit may change any protected path.

## 3. Check Actions

Open the Actions tab for `feat/<game>`. CI runs fmt, clippy and tests, the WASM checks and tests, Kani, and the policy job. Kani runs only for `core` crates with `#[cfg(kani)]` whose files changed since `main`. A manual run (`workflow_dispatch`) checks every crate. Fix failures by editing the code on the branch, or by fixing the spec and rerunning on a new branch.

## 4. Playtest locally

```sh
git switch feat/<game>
cargo run -p <game>-desktop
```

For the browser build, build `<game>-wasm` for `wasm32-unknown-unknown` and serve `games/<game>/wasm/index.html`. See the other games' READMEs for the exact steps.

## 5. Open the PR

Use the compare URL the runner printed, or open a PR from `feat/<game>` into `main`. Merge when CI is green and you are happy with the playtest.

## 6. Opt in to fuzzing

`fuzz.yml` runs nightly and on manual dispatch. It fuzzes only games that have targets, and it finishes cleanly when none exist. To opt a game in:

1. Create a `cargo-fuzz` project in `games/<game>/fuzz/`.
2. Add one file per target in `games/<game>/fuzz/fuzz_targets/*.rs`.

The workflow discovers `games/*/fuzz/fuzz_targets/*.rs` and runs each target with a time limit. A run that reaches the time limit without a crash passes. A crash uploads artifacts and fails that job.
