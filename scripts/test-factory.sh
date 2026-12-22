#!/usr/bin/env bash
# Self-test for scripts/factory.sh.
#
# Builds throwaway git repos (with a local bare repo as the remote) in a temp
# directory and runs the runner against them. kiro-cli, cargo, cargo-kani,
# wasm-bindgen-test-runner and node are replaced by stubs on PATH, so no agent, Rust build
# or network access is needed. The real repository is only read.
#
# Usage: bash scripts/test-factory.sh
set -euo pipefail

SRC="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
WORK="$(mktemp -d "${TMPDIR:-/tmp}/factory-selftest.XXXXXX")"
trap 'rm -rf "${WORK}"' EXIT

# Not readonly: compare_url_of sources factory.sh, which assigns SLUG.
SLUG=demo-run
STUBS="${WORK}/stubs"
STATE="${WORK}/state"
OUT="${WORK}/out"
PASS=0
FAIL=0
RC=0
# Stub behavior for the next run_factory call.
KIRO_MODE=ok
CARGO_FAIL_FIRST=0

# ---------------------------------------------------------------------------
# Stubs
# ---------------------------------------------------------------------------
write_stubs() {
  mkdir -p "${STUBS}" "${STATE}"

  # kiro-cli: saves the prompt, "implements" the game and records assumptions.
  cat > "${STUBS}/kiro-cli" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
n=$(( $(cat "${STATE}/kiro.count" 2>/dev/null || echo 0) + 1 ))
echo "${n}" > "${STATE}/kiro.count"
cat > "${STATE}/prompt.${n}"
echo "stub kiro-cli session ${n}"
echo "// stub session ${n}" >> "games/${TEST_SLUG}/core/src/lib.rs"
printf '## Session %s\nNone.\n' "${n}" >> "games/${TEST_SLUG}/ASSUMPTIONS.md"
case "${KIRO_MODE:-ok}" in
  touch-profile) printf ' ' >> .kiro/agents/arcade-builder.json ;;
  no-notes) rm -f "games/${TEST_SLUG}/ASSUMPTIONS.md" ;;
esac
EOF

  # cargo: every verify function starts with "cargo fmt"; the first
  # CARGO_FAIL_FIRST verifications fail there.
  cat > "${STUBS}/cargo" <<'EOF'
#!/usr/bin/env bash
echo "$* runner=${CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUNNER:-none}" >> "${STATE}/cargo.calls"
if [ "${1:-}" = fmt ]; then
  n=$(( $(cat "${STATE}/verify.count" 2>/dev/null || echo 0) + 1 ))
  echo "${n}" > "${STATE}/verify.count"
  if [ "${n}" -le "${CARGO_FAIL_FIRST:-0}" ]; then
    echo "stub failure ${n}: formatting differs"
    exit 1
  fi
fi
echo "stub cargo $*"
EOF

    printf '#!/usr/bin/env bash\nexit 0\n' > "${STUBS}/cargo-kani"
  printf '#!/usr/bin/env bash\nexit 0\n' > "${STUBS}/wasm-bindgen-test-runner"
  printf '#!/usr/bin/env bash\nexit 0\n' > "${STUBS}/node"
  chmod +x "${STUBS}"/*
}

# ---------------------------------------------------------------------------
# Fixtures
# ---------------------------------------------------------------------------
# make_repo <name>: prints the path of a fresh repo on an up-to-date main,
# with an uncommitted specs/demo-run/spec.md.
make_repo() {
  local repo="${WORK}/repo-$1" remote="${WORK}/remote-$1.git"
  mkdir -p "${repo}/.kiro/agents"
  cp -R "${SRC}/scripts" "${SRC}/templates" "${repo}/"
  cp "${SRC}/.kiro/agents/arcade-builder.json" "${repo}/.kiro/agents/"
  cp "${SRC}/Cargo.toml" "${SRC}/.gitignore" "${SRC}/.gitattributes" "${repo}/"
  if [[ -f "${SRC}/Cargo.lock" ]]; then
    cp "${SRC}/Cargo.lock" "${repo}/"
  fi
  git init -q --bare "${remote}"
  (
    cd "${repo}"
    git init -q -b main
    git config user.email selftest@example.invalid
    git config user.name selftest
    git config core.autocrlf false
    git add -A
    git commit -qm base
    git remote add origin "${remote}"
    git push -q -u origin main 2>/dev/null
    mkdir -p "specs/${SLUG}"
    echo "# demo spec" > "specs/${SLUG}/spec.md"
  )
  rm -rf "${STATE}" && mkdir -p "${STATE}"
  echo "${repo}"
}

# new_repo <name>: sets repo to a fresh fixture and resets the stub behavior.
# Runs in this shell (make_repo runs in a subshell, so it cannot reset globals).
new_repo() {
  repo="$(make_repo "$1")"
  KIRO_MODE=ok
  CARGO_FAIL_FIRST=0
}

# run_factory <repo> <args...>: sets RC and writes combined output to OUT.
run_factory() {
  local repo="$1"
  shift
  RC=0
  (
    cd "${repo}"
    env PATH="${STUBS}:${PATH}" STATE="${STATE}" TEST_SLUG="${SLUG}" \
      KIRO_MODE="${KIRO_MODE}" CARGO_FAIL_FIRST="${CARGO_FAIL_FIRST}" \
      bash scripts/factory.sh "$@"
  ) > "${OUT}" 2>&1 || RC=$?
}

# ---------------------------------------------------------------------------
# Assertions
# ---------------------------------------------------------------------------
check() {
  local desc="$1"
  shift
  if "$@"; then
    PASS=$((PASS + 1))
    echo "ok - ${desc}"
  else
    FAIL=$((FAIL + 1))
    echo "not ok - ${desc}"
    echo "  runner output (last 15 lines):"
    tail -n 15 "${OUT}" 2>/dev/null | sed 's/^/    /'
  fi
}
rc_is() { [[ "${RC}" -eq "$1" ]]; }
out_has() { grep -qF -- "$1" "${OUT}"; }
out_lacks() { ! grep -qF -- "$1" "${OUT}"; }
count_is() { [[ "$(cat "${STATE}/$1" 2>/dev/null || echo 0)" -eq "$2" ]]; }
file_has() { grep -qF -- "$2" "$1" 2>/dev/null; }
file_lacks() { ! grep -qF -- "$2" "$1" 2>/dev/null; }
branch_absent() { ! git -C "$1" show-ref --verify --quiet "refs/heads/feat/${SLUG}"; }
remote_has_branch() { git --git-dir="$1" show-ref --verify --quiet "refs/heads/feat/${SLUG}"; }
remote_lacks_branch() { ! remote_has_branch "$1"; }
commits_on_branch() { [[ "$(git -C "$1" rev-list --count "main..feat/${SLUG}")" -eq "$2" ]]; }
# Every file in the last commit is under games/<slug>/ or is Cargo.toml/Cargo.lock.
last_commit_scoped() {
  local path
  while IFS= read -r path; do
    case "${path}" in
      "games/${SLUG}/"* | Cargo.toml | Cargo.lock) ;;
      *) return 1 ;;
    esac
  done < <(git -C "$1" diff-tree --no-commit-id --name-only -r HEAD)
}
# log_file_exists <repo> <name-pattern>: a file matching the pattern exists in
# one of the repo's target/factory/<slug>-<timestamp>/ log directories.
log_file_exists() {
  [[ -n "$(find "$1/target/factory" -path "*/${SLUG}-*/$2" -type f -print -quit 2>/dev/null)" ]]
}

# ---------------------------------------------------------------------------
# Cases
# ---------------------------------------------------------------------------
write_stubs
repo=""

echo "# argument parsing"
new_repo args
run_factory "${repo}"
check "no slug exits 2" rc_is 2
check "no slug prints usage" out_has "Usage:"
run_factory "${repo}" Bad_Slug
check "invalid slug exits 2" rc_is 2
run_factory "${repo}" --bogus "${SLUG}"
check "unknown flag exits 2" rc_is 2

echo "# preflight"
run_factory "${repo}" --dry-run other-game
check "missing spec exits 1" rc_is 1
check "missing spec names the file" out_has "specs/other-game/spec.md"

run_factory "${repo}" --dry-run "${SLUG}"
check "dry run passes" rc_is 0
check "dry run plans the push to the resolved remote" out_has "DRY-RUN: git push -u origin feat/${SLUG}"
check "dry run creates no branch" branch_absent "${repo}"
check "dry run calls no agent" count_is kiro.count 0
check "dry run does not claim a push" out_lacks "Pushed branch"

git -C "${repo}" switch -q -c elsewhere
run_factory "${repo}" --dry-run "${SLUG}"
check "not on main exits 1" rc_is 1
check "not on main explains how to start" out_has "run the factory from main"
git -C "${repo}" switch -q main

git -C "${repo}" commit -q --allow-empty -m "unpushed"
run_factory "${repo}" --dry-run "${SLUG}"
check "main ahead of the remote exits 1" rc_is 1
check "main ahead of the remote is explained" out_has "is not at origin/main"

new_repo dirty
mkdir -p "${repo}/games/stray" && echo x > "${repo}/games/stray/file"
run_factory "${repo}" --dry-run "${SLUG}"
check "stray file outside specs/<game>/ exits 1" rc_is 1
check "stray file is listed" out_has "games/stray/file"

new_repo profile
(
  cd "${repo}"
  sed 's/"kiroUpgrade"/"notUpgraded"/' .kiro/agents/arcade-builder.json > profile.tmp
  mv profile.tmp .kiro/agents/arcade-builder.json
  git commit -qam "old profile"
  git push -q origin main 2>/dev/null
)
run_factory "${repo}" --dry-run "${SLUG}"
check "old profile only warns in a dry run" rc_is 0
check "old profile warning is printed" out_has "not in the kiro-cli V3 format"
run_factory "${repo}" "${SLUG}"
check "old profile stops a real run" rc_is 1
check "old profile run creates no branch" branch_absent "${repo}"
check "old profile run calls no agent" count_is kiro.count 0

echo "# full run"
new_repo happy
run_factory "${repo}" "${SLUG}"
check "full run exits 0" rc_is 0
check "one agent session per stage" count_is kiro.count 2
check "branch holds the spec commit and the game commit" commits_on_branch "${repo}" 2
check "spec commit message" file_has <(git -C "${repo}" log -1 --format=%s "feat/${SLUG}~1") "spec(${SLUG}): add specification and invariants"
check "game commit message" file_has <(git -C "${repo}" log -1 --format=%s "feat/${SLUG}") "feat(${SLUG}): implement core, desktop, and wasm from spec"
check "game commit touches only games/<game>/ and Cargo files" last_commit_scoped "${repo}"
check "members are registered in Cargo.toml" file_has "${repo}/Cargo.toml" "\"games/${SLUG}/core\","
check "branch is pushed to the remote" remote_has_branch "${WORK}/remote-happy.git"
check "assumptions are printed for review" out_has "---- games/${SLUG}/ASSUMPTIONS.md"
check "assumptions file is committed" git -C "${repo}" cat-file -e "feat/${SLUG}:games/${SLUG}/ASSUMPTIONS.md"
check "Stage A prompt asks for ASSUMPTIONS.md" file_has "${STATE}/prompt.1" "games/${SLUG}/ASSUMPTIONS.md"
check "Stage A transcript is saved" log_file_exists "${repo}" "Stage-A*core.1.transcript"
check "Stage B verify log is saved" log_file_exists "${repo}" "Stage-B*.1.verify.log"
check "transcript holds the agent output" grep -rqF "stub kiro-cli session 1" "${repo}/target/factory"
check "log dir is git-ignored" [ -z "$(git -C "${repo}" status --porcelain --untracked-files=all -- target)" ]
check "Kani runs when cargo-kani is present" file_has "${STATE}/cargo.calls" "kani -p ${SLUG}-core"
check "wasm smoke test runs when wasm-bindgen-test-runner and node are present" file_has "${STATE}/cargo.calls" "test -p ${SLUG}-wasm --target wasm32-unknown-unknown --tests runner=wasm-bindgen-test-runner"

echo "# retries"
new_repo retry
CARGO_FAIL_FIRST=2
run_factory "${repo}" "${SLUG}"
check "two failed verifications then a pass exits 0" rc_is 0
check "three Stage A sessions plus one Stage B session" count_is kiro.count 4
check "first prompt has no failure tail" file_lacks "${STATE}/prompt.1" "Previous attempt failed verification"
check "retry prompt carries the failure tail" file_has "${STATE}/prompt.2" "Previous attempt failed verification"
check "retry prompt carries the failing output" file_has "${STATE}/prompt.3" "stub failure 2"

new_repo abort
CARGO_FAIL_FIRST=99
run_factory "${repo}" "${SLUG}"
check "three failed verifications exit 1" rc_is 1
check "stops after MAX_RETRIES sessions" count_is kiro.count 3
check "abort message names the stage" out_has "Stage A (core) failed verification after 3 sessions"
check "abort commits only the spec" commits_on_branch "${repo}" 1
check "abort pushes nothing" remote_lacks_branch "${WORK}/remote-abort.git"

echo "# policy gate"
new_repo policy
KIRO_MODE=touch-profile
run_factory "${repo}" "${SLUG}"
check "protected path change exits 1" rc_is 1
check "violating path is listed" out_has ".kiro/agents/arcade-builder.json"
check "profile rewrite hint is printed" out_has "hint: kiro-cli may have rewritten the agent profile"
check "policy failure pushes nothing" remote_lacks_branch "${WORK}/remote-policy.git"

new_repo nonotes
KIRO_MODE=no-notes
run_factory "${repo}" "${SLUG}"
check "missing ASSUMPTIONS.md does not block the run" rc_is 0
check "missing ASSUMPTIONS.md is reported" out_has "ASSUMPTIONS.md is missing or empty"

echo "# compare URL parsing"
# Source the runner in a subshell (it runs main only when executed) and call
# compare_url directly.
compare_url_of() {
  (
    # shellcheck source=/dev/null
    source "${SRC}/scripts/factory.sh"
    compare_url "$1" feat/x
  )
}
url_is() { [[ "$(compare_url_of "$1")" == "$2" ]]; }
url_rejected() { ! compare_url_of "$1" >/dev/null; }
check "https remote" url_is "https://github.com/o/r.git" "https://github.com/o/r/compare/main...feat/x"
check "https remote with token" url_is "https://user:tok@github.com/o/r" "https://github.com/o/r/compare/main...feat/x"
check "scp-style ssh remote" url_is "git@github.com:o/r.git" "https://github.com/o/r/compare/main...feat/x"
check "ssh remote with port" url_is "ssh://git@github.com:22/o/r.git" "https://github.com/o/r/compare/main...feat/x"
check "non-GitHub remote is rejected" url_rejected "https://gitlab.com/o/r.git"
check "local path remote is rejected" url_rejected "/tmp/remote.git"

echo
echo "${PASS} passed, ${FAIL} failed"
[[ "${FAIL}" -eq 0 ]]
