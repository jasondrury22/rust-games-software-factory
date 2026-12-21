# Implementation Plan

- [x] 1. Prepare the workspace and git hygiene
  - [x] 1.1 Edit root `Cargo.toml`: add `# __WORKSPACE_MEMBERS__` and `# __DEFAULT_MEMBERS__` markers, `exclude = ["templates"]`, and `proptest` and `wasm-bindgen-test` in `[workspace.dependencies]`; keep existing lints
    - _Requirements: 1.3, 5.8, 5.9, 9.7_
  - [x] 1.2 Create `.gitattributes` with `*.sh text eol=lf`
    - _Requirements: 14.1_

- [x] 2. Build the Kiro control plane
  - [x] 2.1 Write `.kiro/steering/arcade-architecture.md` (core purity, `dt` clamp, thin shells, test layers, guardrails)
    - _Requirements: 2.1, 2.2, 2.3, 2.4, 2.5, 2.6, 2.7, 2.8_
  - [x] 2.2 Write `.kiro/agents/arcade-builder.json` with `tools` and `allowedTools` and a `games/`-scoped prompt
    - _Requirements: 3.1, 3.2, 3.3, 3.4_
  - [x] 2.3 Write `.kiro/hooks/core-verify.json` (`PostFileSave`, core-only matcher, clippy and test)
    - _Requirements: 4.1, 4.2, 4.3_

- [x] 3. Build templates
  - [x] 3.1 Create `templates/game-skeleton/core` with placeholders, `thiserror`, `proptest` dev-dependency, seeded `Rng`, clamped `tick`, unit, replay and proptest tests, and a Kani harness
    - _Requirements: 5.1, 5.2, 5.3, 5.4, 5.5, 5.7_
  - [x] 3.2 Create `templates/game-skeleton/desktop` (macroquad shell mirroring existing games)
    - _Requirements: 5.1, 5.2, 5.3, 5.4_
  - [x] 3.3 Create `templates/game-skeleton/wasm` with `cdylib` and `rlib`, `start()`, `index.html` and a `#[wasm_bindgen_test]` smoke test
    - _Requirements: 5.1, 5.2, 5.3, 5.4, 5.6_
  - [x] 3.4 Create `specs/_template/spec.md` and `specs/_template/scenarios.md`
    - _Requirements: 6.1, 6.2_

- [x] 4. Checkpoint: verify the template compiles
  - Copy the skeleton to a scratch directory registered as a temporary member, run fmt, clippy, test and the wasm `cargo check`, then remove the scratch copy and registration. Ask the user if questions arise.

- [x] 5. Write the factory runner `scripts/factory.sh`
  - [x] 5.1 Implement argument parsing, slug validation, `--dry-run` wrapper and preflight checks
    - _Requirements: 7.1, 7.2, 7.3, 7.4, 7.5, 7.6, 7.7, 8.4_
  - [x] 5.2 Implement branch creation, spec commit and Baseline_SHA capture
    - _Requirements: 8.1, 8.2, 8.3, 8.5_
  - [x] 5.3 Implement deterministic scaffold with placeholder substitution and marker-based member registration
    - _Requirements: 9.1, 9.2, 9.3, 9.4, 9.5, 9.6_
  - [x] 5.4 Implement the retrying stage loop with Stage A and Stage B prompts and verification commands
    - _Requirements: 10.1, 10.2, 10.3, 10.4, 10.5, 10.6, 10.7, 11.1, 11.2, 11.3, 11.4, 11.5_
  - [x] 5.5 Implement the policy gate, commit, push and compare-URL output with no PR calls
    - _Requirements: 12.1, 12.2, 12.3, 13.1, 13.2, 13.3, 13.4, 13.5, 13.6_
  - [x] 5.6 Set LF endings and the executable bit (`chmod +x`, `git update-index --chmod=+x` when tracked)
    - _Requirements: 7.1_

- [x] 6. Checkpoint: test the runner
  - [x] 6.1 Run `bash -n scripts/factory.sh` and `shellcheck` if available
    - _Requirements: 18.1_
  - [ ]* 6.2 Run dry-run, scaffold, policy-gate and stubbed-`kiro-cli` retry tests in a scratch copy of the repo
    - _Requirements: 7.3, 7.4, 7.5, 7.7, 9.3, 10.4, 10.6, 12.2, 18.2_

- [x] 7. Update GitHub Actions
  - [x] 7.1 Extend `ci.yml`: new triggers, fmt/clippy/test, `wasm-test` job with detection, `kani` detection matrix on `@v1`, and the `feat/**` policy job
    - _Requirements: 15.1, 15.2, 15.3, 15.4, 15.5, 15.6, 15.7_
  - [x] 7.2 Create `fuzz.yml` with discovery, cache, time-boxed run, crash artifact upload and clean skip when no targets exist
    - _Requirements: 16.1, 16.2, 16.3, 16.4, 16.5, 16.6, 16.7_

- [x] 8. Write the operator guide `FACTORY.md`
  - _Requirements: 17.1, 17.2_

- [x] 9. Final verification
  - [x] 9.1 Run `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings` and `cargo test`; confirm `git diff --stat -- games/` is empty
    - _Requirements: 1.1, 1.2, 18.3_

## Task Dependency Graph

```json
{
  "waves": [
    { "id": 0, "tasks": ["1.1", "1.2"] },
    { "id": 1, "tasks": ["2.1", "2.2", "2.3", "3.1", "3.4"] },
    { "id": 2, "tasks": ["3.2", "3.3"] },
    { "id": 3, "tasks": ["4"] },
    { "id": 4, "tasks": ["5.1"] },
    { "id": 5, "tasks": ["5.2"] },
    { "id": 6, "tasks": ["5.3"] },
    { "id": 7, "tasks": ["5.4"] },
    { "id": 8, "tasks": ["5.5"] },
    { "id": 9, "tasks": ["5.6"] },
    { "id": 10, "tasks": ["6.1", "7.1", "7.2", "8"] },
    { "id": 11, "tasks": ["6.2"] },
    { "id": 12, "tasks": ["9.1"] }
  ]
}
```
