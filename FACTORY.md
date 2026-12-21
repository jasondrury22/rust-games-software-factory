# Arcade software factory

You write a spec. `scripts/factory.sh` has a headless Kiro agent build the game on a feature branch. GitHub Actions checks the result. You open the pull request yourself.

## Prerequisites

- `kiro-cli` in `PATH` (not needed for `--dry-run`).
- Rust with the WASM target: `rustup target add wasm32-unknown-unknown`.
- `git`, with a remote named `origin` that points to GitHub. The push and the compare URL use it.
- Bash. On Windows, run the script from WSL or Git Bash. `.gitattributes` keeps `*.sh` at LF endings.
- A clean working tree. The only changes allowed are under `specs/<game>/`.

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

1. Runs preflight: the slug is valid, `specs/<game>/spec.md` exists, `kiro-cli` exists, nothing changed outside `specs/<game>/`, and branch `feat/<game>` does not exist.
2. Creates `feat/<game>` and commits `specs/<game>/`. That commit is the baseline.
3. Copies `templates/game-skeleton` to `games/<game>` and adds the three crates to the root `Cargo.toml`. If `games/<game>` already exists, it skips this step.
4. Runs Stage A (`core`), then Stage B (`desktop` and `wasm`). Each is a fresh `kiro-cli chat --v3 --no-interactive --agent arcade-builder` session. The runner runs fmt, clippy, and test or check itself after each session. It does not trust the agent's report.
5. Applies the policy gate.
6. Commits `games/<game>`, `Cargo.toml` and `Cargo.lock`, runs `git push -u origin feat/<game>`, and prints a GitHub compare URL. It never creates a PR.

### `--dry-run`

Runs the preflight checks and prints the planned actions prefixed with `DRY-RUN:`. It creates no branch or commit, does not call `kiro-cli`, does not change files, and does not push.

### `MAX_RETRIES`

`MAX_RETRIES` is 3 and is a constant at the top of `scripts/factory.sh`. If verification fails, the runner starts a new session, and its prompt includes the last 80 lines of the failure output. After 3 failed sessions in a stage, the runner exits non-zero and commits and pushes nothing. The log path is printed. The branch and any files already written stay in your working tree.

### Policy gate

After Stage B, the runner lists every file changed since the baseline commit (committed, staged, unstaged and untracked). If any is under `specs/`, `.kiro/`, `.github/`, `scripts/` or `templates/`, it prints the paths and exits non-zero without committing or pushing. The agent cannot edit its own rules, the spec or CI. The same check runs in CI on `feat/**` pushes.

## 3. Check Actions

Open the Actions tab for `feat/<game>`. CI runs fmt, clippy and tests, the WASM checks and tests, Kani for `core` crates with `#[cfg(kani)]`, and the policy job. Fix failures by editing the code on the branch, or by fixing the spec and rerunning on a new branch.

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
