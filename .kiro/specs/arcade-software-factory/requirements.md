# Requirements Document

## Introduction

This feature adds a spec-driven "arcade software factory" to the existing Rust game workspace. An operator writes a game specification under `specs/<game>/`, runs one command, and a headless Kiro agent implements the `core`, `desktop` and `wasm` crates on a feature branch. Independent GitHub Actions gates verify the result. The existing games (`star-barrage`, `paddle-ball`, `tic-tac-toe`) must keep their gameplay logic and tests unchanged.

Findings from repository inspection that shape these requirements:

- The root `Cargo.toml` is a virtual workspace (edition 2024, resolver 3) with explicit `members`, native-only `default-members`, and `unexpected_cfgs` already allowing `cfg(kani)`.
- Existing games use `games/<slug>/{core,desktop,wasm}` with packages `<slug>-core`, `<slug>-desktop`, `<slug>-wasm`, inherit `version`, `edition`, `license` and `lints` from the workspace, and take shared dependencies from `[workspace.dependencies]`.
- No existing game uses `proptest` or `wasm-bindgen-test`. Kani harnesses already exist in each `core` crate.
- `.github/workflows/ci.yml` already runs fmt, clippy, tests, WASM checks and Kani. `.kiro/steering/` already holds `workspace.md` and `game-core.md`. There is no `.kiro/agents/`, `.kiro/hooks/`, `scripts/`, `templates/`, `specs/` or `.gitattributes`.

## Glossary

- **Factory**: The set of files added by this feature: steering, agent profile, hook, templates, runner script, workflows and operator guide.
- **Runner**: The Bash script `scripts/factory.sh`.
- **Game_Slug**: The kebab-case game name passed to the Runner, for example `star-barrage`.
- **Game_Crate**: The snake_case form of the Game_Slug, used in Rust identifiers.
- **Skeleton**: The directory `templates/game-skeleton/` containing `core`, `desktop` and `wasm` crate templates.
- **Spec_Template**: The files `specs/_template/spec.md` and `specs/_template/scenarios.md`.
- **Baseline_SHA**: The commit created by the Runner containing only `specs/<Game_Slug>/`.
- **Protected_Paths**: `specs/`, `.kiro/`, `.github/`, `scripts/` and `templates/`.
- **Builder_Agent**: The Kiro agent profile defined in `.kiro/agents/arcade-builder.json`.
- **Stage_A**: The Runner phase that implements `core`.
- **Stage_B**: The Runner phase that implements `desktop` and `wasm`.
- **Verification_Hook**: The Kiro hook that runs clippy and tests after edits to a `core` Rust file.
- **CI_Workflow**: `.github/workflows/ci.yml`.
- **Fuzz_Workflow**: `.github/workflows/fuzz.yml`.
- **Operator_Guide**: The file `FACTORY.md`.
- **Workspace**: The root virtual Cargo workspace.
- **Existing_Games**: The crates under `games/star-barrage`, `games/paddle-ball` and `games/tic-tac-toe`.

## Requirements

### Requirement 1: Preserve existing games

**User Story:** As the repository owner, I want the factory added without changing current games, so that nothing I already built regresses.

#### Acceptance Criteria

1. THE Factory SHALL leave every file under `games/` unmodified.
2. WHEN `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings` and `cargo test` run after the Factory is added, THE Workspace SHALL pass all three commands.
3. THE Factory SHALL keep the `unexpected_cfgs` entry allowing `cfg(kani)` in `[workspace.lints.rust]`.

### Requirement 2: Architecture steering

**User Story:** As the operator, I want steering rules the agent always sees, so that generated games follow our architecture.

#### Acceptance Criteria

1. THE Factory SHALL provide `.kiro/steering/arcade-architecture.md` with `inclusion: always` front matter.
2. THE arcade-architecture steering file SHALL require `core` to be free of I/O, system clocks, UI dependencies and unseeded randomness.
3. THE arcade-architecture steering file SHALL require `core` update functions to take an explicit `dt: f32` clamped to a maximum step.
4. THE arcade-architecture steering file SHALL require `desktop` and `wasm` crates to remain thin shells over the public API of `core`.
5. THE arcade-architecture steering file SHALL require each game to include unit tests, deterministic headless multi-frame replay tests, `proptest` invariants, a `#[wasm_bindgen_test]` smoke test in `wasm/`, and scoped `#[cfg(kani)]` harnesses for bounded discrete state machines.
6. THE arcade-architecture steering file SHALL forbid weakening, deleting or `#[ignore]`-ing assertions to make CI pass.
7. THE arcade-architecture steering file SHALL forbid modifying Protected_Paths during game feature builds.
8. THE Factory SHALL preserve the existing `workspace.md` and `game-core.md` steering files unchanged.

### Requirement 3: Builder agent profile

**User Story:** As the operator, I want a scoped agent profile, so that headless runs can only do what a game build needs.

#### Acceptance Criteria

1. THE Factory SHALL provide `.kiro/agents/arcade-builder.json` that is valid JSON.
2. THE Builder_Agent SHALL list `read`, `write`, `grep`, `glob` and `shell` in both `tools` and `allowedTools`.
3. THE Builder_Agent SHALL include a prompt that restricts write scope to `games/` and names the steering files to follow.
4. THE Builder_Agent SHALL include a prompt that forbids writing to Protected_Paths.

### Requirement 4: Local verification hook

**User Story:** As the operator, I want checks to run when I edit core logic, so that I find breakage immediately.

#### Acceptance Criteria

1. THE Factory SHALL provide a hook file under `.kiro/hooks/` using the `v1` hook schema.
2. WHEN a file matching `games/<slug>/core/**/*.rs` is saved, THE Verification_Hook SHALL run `cargo clippy` and `cargo test` for the affected `core` package.
3. THE Verification_Hook SHALL use a `PostFileSave` trigger with a matcher that does not match `desktop` or `wasm` paths.

### Requirement 5: Game skeleton template

**User Story:** As the operator, I want a skeleton that matches existing games, so that new games build with the same conventions.

#### Acceptance Criteria

1. THE Skeleton SHALL contain `core`, `desktop` and `wasm` crates laid out like the Existing_Games.
2. THE Skeleton SHALL use the placeholder `__GAME_SLUG__` for kebab-case names and `__GAME_CRATE__` for snake_case identifiers in `Cargo.toml` and `.rs` files.
3. THE Skeleton SHALL name its packages `__GAME_SLUG__-core`, `__GAME_SLUG__-desktop` and `__GAME_SLUG__-wasm`.
4. THE Skeleton SHALL inherit `version`, `edition`, `license` and `lints` from the Workspace and take shared dependencies with `.workspace = true`.
5. THE Skeleton `core` crate SHALL declare `proptest` in `[dev-dependencies]` and `thiserror` in `[dependencies]`.
6. THE Skeleton `wasm` crate SHALL include a minimal `#[wasm_bindgen_test]` smoke test and declare `wasm-bindgen-test` in `[dev-dependencies]`.
7. THE Skeleton `core` crate SHALL compile with a minimal deterministic `Game` type that takes an explicit seed and a clamped `dt: f32`.
8. THE Workspace SHALL exclude `templates/` so that `cargo test` and `cargo clippy` at the repository root do not build the Skeleton.
9. THE Workspace SHALL declare `proptest` and `wasm-bindgen-test` in `[workspace.dependencies]`.

### Requirement 6: Spec templates

**User Story:** As the operator, I want blank spec templates, so that I define each game completely before any code is written.

#### Acceptance Criteria

1. THE Factory SHALL provide `specs/_template/spec.md` with sections for world geometry, controls, physics and timing bounds, win and loss states, acceptance criteria and pre-code invariants.
2. THE Factory SHALL provide `specs/_template/scenarios.md` with a reusable table or list format for deterministic replay scenarios stating seed, input sequence, frame count and expected outcome.

### Requirement 7: Runner invocation and preflight

**User Story:** As the operator, I want the runner to refuse unsafe starting conditions, so that it never mixes my unrelated work into a game branch.

#### Acceptance Criteria

1. THE Runner SHALL start with `#!/usr/bin/env bash` and `set -euo pipefail`, use LF line endings, and have the executable bit set.
2. WHEN invoked as `./scripts/factory.sh <game-slug>`, THE Runner SHALL run the factory flow for that game.
3. WHERE the `--dry-run` flag is given, THE Runner SHALL run preflight and print planned actions without committing, creating branches, calling `kiro-cli`, modifying files or pushing.
4. IF the Game_Slug is missing or is not lowercase kebab-case, THEN THE Runner SHALL print usage and exit non-zero.
5. IF `specs/<game>/spec.md` does not exist, THEN THE Runner SHALL exit non-zero with a message naming the missing file.
6. IF `kiro-cli` is not in `PATH` and `--dry-run` is not given, THEN THE Runner SHALL exit non-zero with a message naming the missing command.
7. IF `git status --porcelain` reports changes outside `specs/<game>/`, THEN THE Runner SHALL exit non-zero and list the offending paths.

### Requirement 8: Branch and spec lock

**User Story:** As the operator, I want the spec committed first, so that there is a protected baseline to compare against.

#### Acceptance Criteria

1. WHEN preflight passes, THE Runner SHALL create and switch to branch `feat/<game>`.
2. WHEN the branch is ready, THE Runner SHALL stage only `specs/<game>/` and commit it with message `spec(<game>): add specification and invariants`.
3. WHEN the spec commit is made, THE Runner SHALL record its SHA as the Baseline_SHA.
4. IF branch `feat/<game>` already exists, THEN THE Runner SHALL exit non-zero without changing the current branch.
5. IF `specs/<game>/` has no changes to commit and no prior spec commit on the branch, THEN THE Runner SHALL exit non-zero with a message.

### Requirement 9: Deterministic scaffold

**User Story:** As the operator, I want new games scaffolded from the template without agent involvement, so that structure is predictable.

#### Acceptance Criteria

1. WHEN `games/<game>` does not exist, THE Runner SHALL copy the Skeleton to `games/<game>`.
2. WHEN copying the Skeleton, THE Runner SHALL replace every `__GAME_SLUG__` with the Game_Slug and every `__GAME_CRATE__` with the Game_Crate.
3. WHEN scaffolding, THE Runner SHALL insert `games/<game>/core`, `games/<game>/desktop` and `games/<game>/wasm` into `members` immediately before the `# __WORKSPACE_MEMBERS__` marker.
4. WHEN scaffolding, THE Runner SHALL add `core` and `desktop` (not `wasm`) to `default-members`, immediately before a `# __DEFAULT_MEMBERS__` marker.
5. WHEN `games/<game>` already exists, THE Runner SHALL skip scaffolding and leave `Cargo.toml` unchanged.
6. IF the marker comment is absent from the root `Cargo.toml`, THEN THE Runner SHALL exit non-zero before modifying any file.
7. THE Workspace `Cargo.toml` SHALL contain the `# __WORKSPACE_MEMBERS__` marker inside `members` and the `# __DEFAULT_MEMBERS__` marker inside `default-members`.

### Requirement 10: Stage A core implementation

**User Story:** As the operator, I want the agent to build core from the spec with independent checks, so that I do not trust the agent's own claim of success.

#### Acceptance Criteria

1. WHEN Stage_A runs, THE Runner SHALL start a fresh session with `kiro-cli chat --v3 --no-interactive --agent arcade-builder` and pass the prompt through stdin.
2. THE Stage_A prompt SHALL instruct the Builder_Agent to implement `games/<game>/core` with unit, replay, `proptest` and scoped Kani tests strictly from `specs/<game>/`.
3. WHEN a Stage_A session ends, THE Runner SHALL run `cargo fmt --all -- --check`, `cargo clippy -p <game>-core --all-targets -- -D warnings` and `cargo test -p <game>-core`.
4. IF any Stage_A verification command fails and fewer than `MAX_RETRIES` sessions have run, THEN THE Runner SHALL start a new fresh session whose prompt includes the tail of the failure output.
5. THE Runner SHALL set `MAX_RETRIES` to 3.
6. IF three Stage_A sessions fail verification, THEN THE Runner SHALL exit non-zero with a message and without committing or pushing.
7. WHEN Stage_A verification passes, THE Runner SHALL proceed to Stage_B.

### Requirement 11: Stage B shell implementation

**User Story:** As the operator, I want desktop and wasm wired only against the finished core API, so that shells stay thin.

#### Acceptance Criteria

1. WHEN Stage_B runs, THE Runner SHALL start a fresh session separate from Stage_A with the same `kiro-cli` invocation.
2. THE Stage_B prompt SHALL instruct the Builder_Agent to wire `desktop` and `wasm` strictly against the public API of `<game>-core` and to keep the WASM smoke test.
3. WHEN a Stage_B session ends, THE Runner SHALL run `cargo fmt --all -- --check`, `cargo clippy -p <game>-desktop -p <game>-wasm --all-targets -- -D warnings`, `cargo check -p <game>-desktop` and `cargo check -p <game>-wasm --target wasm32-unknown-unknown`.
4. IF any Stage_B verification command fails and fewer than `MAX_RETRIES` sessions have run, THEN THE Runner SHALL start a new fresh session whose prompt includes the tail of the failure output.
5. IF three Stage_B sessions fail verification, THEN THE Runner SHALL exit non-zero without committing or pushing.

### Requirement 12: Policy gate

**User Story:** As the operator, I want the runner to refuse to push if the agent touched factory files, so that the agent cannot rewrite its own rules or tests of record.

#### Acceptance Criteria

1. WHEN Stage_B completes, THE Runner SHALL list files changed since the Baseline_SHA, including uncommitted and untracked files, under Protected_Paths.
2. IF any file under Protected_Paths changed after the Baseline_SHA, THEN THE Runner SHALL print the paths, exit non-zero and not push.
3. THE Runner SHALL ignore changes under `specs/<game>/` that exist in the Baseline_SHA itself.

### Requirement 13: Commit and push

**User Story:** As the operator, I want the branch pushed but no PR opened, so that I decide when to open the PR after CI is green.

#### Acceptance Criteria

1. WHEN the policy gate passes, THE Runner SHALL stage `games/<game>`, `Cargo.toml` and `Cargo.lock` only.
2. WHEN files are staged, THE Runner SHALL commit with message `feat(<game>): implement core, desktop, and wasm from spec`.
3. WHEN the commit succeeds, THE Runner SHALL run `git push -u <remote> feat/<game>`, where `<remote>` is `FACTORY_REMOTE` if set, otherwise the upstream remote of the base branch, otherwise the only configured remote, otherwise `origin`.
4. WHEN the push succeeds, THE Runner SHALL print the URL `https://github.com/<owner>/<repo>/compare/main...feat/<game>` derived from that remote.
5. THE Runner SHALL NOT invoke `gh pr create` or any pull request API.
6. IF the remote URL cannot be parsed as a GitHub URL, THEN THE Runner SHALL print the branch name and a generic instruction instead of a URL.

### Requirement 14: Git attributes

**User Story:** As a Windows and WSL2 user, I want shell scripts to keep LF endings, so that Bash does not fail on CRLF.

#### Acceptance Criteria

1. THE Factory SHALL provide a `.gitattributes` containing `*.sh text eol=lf`.

### Requirement 15: CI workflow

**User Story:** As the operator, I want CI to verify the agent's work independently, so that I can trust a green branch.

#### Acceptance Criteria

1. THE CI_Workflow SHALL trigger on `push` to `main` and `feat/**`, on `pull_request`, and on `workflow_dispatch`.
2. THE CI_Workflow SHALL run `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings` and `cargo test`.
3. THE CI_Workflow SHALL continue to run the existing `cargo check --target wasm32-unknown-unknown` steps for Existing_Games.
4. THE CI_Workflow SHALL run the `#[wasm_bindgen_test]` tests, through `cargo test --target wasm32-unknown-unknown` with `wasm-bindgen-test-runner`, for each `wasm` crate that declares `wasm-bindgen-test`.
5. THE CI_Workflow SHALL run `model-checking/kani-github-action@v1` for each `core` crate containing `#[cfg(kani)]`.
6. WHEN a push targets a `feat/**` branch, THE CI_Workflow SHALL fail a policy job if any Protected_Paths file changed in a commit other than the first commit that touches `specs/`.
7. WHERE a `wasm` crate does not declare `wasm-bindgen-test`, THE CI_Workflow SHALL skip its wasm test step without failing.

### Requirement 16: Fuzz workflow

**User Story:** As the operator, I want an opt-in nightly fuzz job, so that complex games can be fuzzed without noisy failures today.

#### Acceptance Criteria

1. THE Fuzz_Workflow SHALL trigger on `schedule` with cron `0 6 * * *` and on `workflow_dispatch`.
2. THE Fuzz_Workflow SHALL discover fuzz targets by listing `games/*/fuzz/fuzz_targets/*.rs` and build a job matrix from them.
3. IF no fuzz target exists, THEN THE Fuzz_Workflow SHALL finish successfully without running `cargo fuzz`.
4. WHILE running a fuzz target, THE Fuzz_Workflow SHALL run `cargo +nightly fuzz run` with a time limit set by an input or default value.
5. THE Fuzz_Workflow SHALL cache each corpus with `actions/cache@v4`.
6. IF a fuzz target finds a crash, THEN THE Fuzz_Workflow SHALL upload crash artifacts with `actions/upload-artifact@v4` and fail that job.
7. THE Fuzz_Workflow SHALL NOT treat a fuzz run that reaches its time limit without a crash as a failure.

### Requirement 17: Operator guide

**User Story:** As the operator, I want a short guide, so that I can run the factory without re-reading scripts.

#### Acceptance Criteria

1. THE Operator_Guide SHALL describe, in order: authoring `specs/<game>/`, running `./scripts/factory.sh <game>`, checking Actions on `feat/<game>`, playtesting locally, opening the PR manually, and opting a game into `fuzz.yml`.
2. THE Operator_Guide SHALL document prerequisites, the `--dry-run` flag, `MAX_RETRIES`, and the policy gate.

### Requirement 18: Final verification

**User Story:** As the operator, I want evidence that the factory is installed correctly, so that I can use it immediately.

#### Acceptance Criteria

1. WHEN installation completes, THE Runner SHALL pass `bash -n scripts/factory.sh`.
2. WHEN installation completes, THE Runner SHALL pass `./scripts/factory.sh --dry-run <slug>` against a temporary spec directory.
3. WHEN installation completes, THE Workspace SHALL pass `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings` and `cargo test`.
