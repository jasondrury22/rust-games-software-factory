#!/usr/bin/env bash
# Arcade software factory runner.
# Usage: ./scripts/factory.sh [--dry-run] <game-slug>
set -euo pipefail

# ---------------------------------------------------------------------------
# Constants
# ---------------------------------------------------------------------------
readonly MAX_RETRIES=3
readonly PROTECTED_RE='^(specs|\.kiro|\.github|scripts|templates)/'
readonly SLUG_RE='^[a-z][a-z0-9]*(-[a-z0-9]+)*$'
readonly WORKSPACE_MARKER='# __WORKSPACE_MEMBERS__'
readonly DEFAULT_MARKER='# __DEFAULT_MEMBERS__'
readonly AGENT_PROFILE='.kiro/agents/arcade-builder.json'
# Branch the factory must start from. Override with FACTORY_BASE=<branch>.
readonly BASE_BRANCH="${FACTORY_BASE:-main}"

# Set by parse_args.
DRY_RUN=0
SLUG=""
CRATE=""
# Set by lock_spec (task 5.2).
BASELINE=""
# Set by resolve_remote. Override with FACTORY_REMOTE=<name>.
REMOTE=""
# Set by check_optional_tools.
HAVE_KANI=0
HAVE_WASM_TEST=0

# ---------------------------------------------------------------------------
# Helpers
# ---------------------------------------------------------------------------
usage() {
  echo "Usage: $0 [--dry-run] <game-slug>" >&2
  echo "  <game-slug>  lowercase kebab-case, e.g. star-barrage" >&2
}

die() {
  echo "error: $*" >&2
  exit 1
}

# Run a mutating command, or print it under --dry-run.
run() {
  if [[ "${DRY_RUN}" -eq 1 ]]; then
    echo "DRY-RUN: $*"
  else
    "$@"
  fi
}

# Placeholder for stages implemented by later tasks.
not_implemented() {
  if [[ "${DRY_RUN}" -eq 1 ]]; then
    echo "DRY-RUN: $1"
  else
    die "$1 is not implemented yet"
  fi
}

# ---------------------------------------------------------------------------
# Argument parsing
# ---------------------------------------------------------------------------
parse_args() {
  local arg
  for arg in "$@"; do
    case "${arg}" in
      --dry-run)
        DRY_RUN=1
        ;;
      -*)
        usage
        exit 2
        ;;
      *)
        if [[ -n "${SLUG}" ]]; then
          usage
          exit 2
        fi
        SLUG="${arg}"
        ;;
    esac
  done

  if [[ -z "${SLUG}" ]] || [[ ! "${SLUG}" =~ ${SLUG_RE} ]]; then
    usage
    exit 2
  fi
  CRATE="${SLUG//-/_}"
}

# ---------------------------------------------------------------------------
# Preflight (read-only; never mutates the repository)
# ---------------------------------------------------------------------------
enter_repo_root() {
  local script_dir
  script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
  cd "${script_dir}/.." || die "cannot enter repository root"
  git rev-parse --is-inside-work-tree >/dev/null 2>&1 || die "not inside a git work tree"
}

check_spec_file() {
  local spec="specs/${SLUG}/spec.md"
  [[ -f "${spec}" ]] || die "missing spec file: ${spec}"
}

check_kiro_cli() {
  if [[ "${DRY_RUN}" -eq 1 ]]; then
    return 0
  fi
  command -v kiro-cli >/dev/null 2>&1 || die "missing command in PATH: kiro-cli"
}

check_clean_tree() {
  local line path
  local -a offenders=()
  while IFS= read -r line; do
    [[ -n "${line}" ]] || continue
    path="${line:3}"
    # Renames are reported as "old -> new"; check the destination.
    path="${path##* -> }"
    if [[ "${path}" != "specs/${SLUG}/"* ]]; then
      offenders+=("${path}")
    fi
  done < <(git status --porcelain --untracked-files=all)

  if [[ "${#offenders[@]}" -gt 0 ]]; then
    echo "error: changes found outside specs/${SLUG}/:" >&2
    printf '  %s\n' "${offenders[@]}" >&2
    echo "Commit factory changes to ${BASE_BRANCH} through their own pull request, and delete scratch" >&2
    echo "directories (for example games/<name>/ left from a test), then re-run." >&2
    exit 1
  fi
}

check_agent_profile() {
  [[ -f "${AGENT_PROFILE}" ]] || die "missing agent profile: ${AGENT_PROFILE}"
  # kiro-cli rewrites a profile that is not in its V3 format on first use. The
  # rewrite lands under .kiro/ and trips the policy gate, so require it up front.
  if ! grep -q '"kiroUpgrade"' "${AGENT_PROFILE}"; then
    local msg="${AGENT_PROFILE} is not in the kiro-cli V3 format. kiro-cli rewrites it on first use, which fails the policy gate. Run one kiro-cli session with --agent arcade-builder, commit the rewritten profile to ${BASE_BRANCH} through its own pull request, then re-run."
    if [[ "${DRY_RUN}" -eq 1 ]]; then
      echo "warning: ${msg}" >&2
    else
      die "${msg}"
    fi
  fi
}

# Pick the remote to push to: FACTORY_REMOTE, else the base branch's upstream
# remote, else the only remote, else "origin".
resolve_remote() {
  local upstream name
  local -a remotes=()
  if [[ -n "${FACTORY_REMOTE:-}" ]]; then
    git remote get-url "${FACTORY_REMOTE}" >/dev/null 2>&1 \
      || die "FACTORY_REMOTE=${FACTORY_REMOTE} is not a configured git remote"
    REMOTE="${FACTORY_REMOTE}"
    return 0
  fi
  upstream="$(git config --get "branch.${BASE_BRANCH}.remote" 2>/dev/null || true)"
  if [[ -n "${upstream}" && "${upstream}" != "." ]]; then
    REMOTE="${upstream}"
    return 0
  fi
  while IFS= read -r name; do
    [[ -n "${name}" ]] && remotes+=("${name}")
  done < <(git remote)
  if [[ "${#remotes[@]}" -eq 1 ]]; then
    REMOTE="${remotes[0]}"
  elif grep -qx 'origin' < <(printf '%s\n' "${remotes[@]}"); then
    REMOTE="origin"
  elif [[ "${#remotes[@]}" -eq 0 ]]; then
    die "no git remote configured; add one or set FACTORY_REMOTE=<name>"
  else
    die "cannot choose a git remote (found: ${remotes[*]}); set FACTORY_REMOTE=<name>"
  fi
}

# The game branch must start from an up-to-date base branch. Otherwise CI sees
# unrelated commits on the branch and the policy job fails.
check_base_branch() {
  local current tracking
  current="$(git symbolic-ref --quiet --short HEAD 2>/dev/null || true)"
  if [[ "${current}" != "${BASE_BRANCH}" ]]; then
    die "run the factory from ${BASE_BRANCH} (current: ${current:-detached HEAD}). Start with: git switch ${BASE_BRANCH} && git pull ${REMOTE} ${BASE_BRANCH}"
  fi
  tracking="refs/remotes/${REMOTE}/${BASE_BRANCH}"
  if ! git show-ref --verify --quiet "${tracking}"; then
    echo "warning: ${REMOTE}/${BASE_BRANCH} not found locally; cannot confirm ${BASE_BRANCH} is up to date" >&2
    return 0
  fi
  if [[ "$(git rev-parse HEAD)" != "$(git rev-parse "${tracking}")" ]]; then
    die "${BASE_BRANCH} is not at ${REMOTE}/${BASE_BRANCH}. Push or pull first (git fetch ${REMOTE} && git status), so the game branch holds only the spec and the game."
  fi
}

# Kani and the wasm test runner are optional locally; CI always runs them. Report what
# will be skipped so a local pass is not mistaken for full coverage.
check_optional_tools() {
  if command -v cargo-kani >/dev/null 2>&1; then
    HAVE_KANI=1
  else
    echo "warning: cargo-kani not found; Kani harnesses will run only in CI" >&2
  fi
  # wasm-pack 0.13 cannot parse manifests with workspace-inherited fields, so
  # the smoke test runs through cargo with wasm-bindgen-test-runner (in Node).
  if command -v wasm-bindgen-test-runner >/dev/null 2>&1 \
    && { command -v node >/dev/null 2>&1 || command -v node.exe >/dev/null 2>&1; }; then
    HAVE_WASM_TEST=1
  else
    echo "warning: wasm-bindgen-test-runner or node not found; the wasm smoke test will run only in CI" >&2
    echo "         (install with: cargo install wasm-bindgen-cli --version <wasm-bindgen version in Cargo.lock>)" >&2
  fi
}

check_branch_absent() {
  if git show-ref --verify --quiet "refs/heads/feat/${SLUG}"; then
    die "branch feat/${SLUG} already exists (not switching)"
  fi
}

check_cargo_markers() {
  # Markers are only needed when the game would be scaffolded.
  if [[ -e "games/${SLUG}" ]]; then
    return 0
  fi
  [[ -f Cargo.toml ]] || die "root Cargo.toml not found"
  grep -qF -- "${WORKSPACE_MARKER}" Cargo.toml \
    || die "Cargo.toml is missing marker: ${WORKSPACE_MARKER}"
  grep -qF -- "${DEFAULT_MARKER}" Cargo.toml \
    || die "Cargo.toml is missing marker: ${DEFAULT_MARKER}"
}

preflight() {
  enter_repo_root
  check_spec_file
  check_kiro_cli
  check_agent_profile
  resolve_remote
  check_base_branch
  check_clean_tree
  check_branch_absent
  check_cargo_markers
  check_optional_tools
  echo "Preflight passed: remote ${REMOTE}, base ${BASE_BRANCH}"
}

# ---------------------------------------------------------------------------
# Stages (implemented by later tasks)
# ---------------------------------------------------------------------------
lock_spec() { # task 5.2: branch, spec commit, BASELINE (Req 8.1, 8.2, 8.3, 8.5)
  local spec_dir="specs/${SLUG}"
  local has_changes=0 has_prior=0

  # Read-only detection, so it also works under --dry-run.
  if [[ -n "$(git status --porcelain -- "${spec_dir}")" ]]; then
    has_changes=1
  fi
  if [[ -n "$(git log -1 --format=%H -- "${spec_dir}" 2>/dev/null)" ]]; then
    has_prior=1
  fi
  if [[ "${has_changes}" -eq 0 && "${has_prior}" -eq 0 ]]; then
    die "nothing to commit in ${spec_dir}/ and no prior spec commit on this branch"
  fi

  run git switch -c "feat/${SLUG}"

  if [[ "${has_changes}" -eq 1 ]]; then
    run git add -- "${spec_dir}"
    run git commit -m "spec(${SLUG}): add specification and invariants"
  fi

  if [[ "${DRY_RUN}" -eq 1 ]]; then
    BASELINE="<baseline-sha>"
    echo "DRY-RUN: BASELINE=\$(git rev-parse HEAD)"
  else
    BASELINE="$(git rev-parse HEAD)"
    echo "Baseline_SHA: ${BASELINE}"
  fi
}

# Replace __GAME_SLUG__ / __GAME_CRATE__ in Cargo.toml, *.rs and *.html.
# Note: __GAME_CRATE___core contains three underscores; the sed pattern
# matches the placeholder text only, so the "_core" suffix is preserved.
substitute_placeholders() {
  local dir="games/${SLUG}"
  find "${dir}" -type f \( -name 'Cargo.toml' -o -name '*.rs' -o -name '*.html' \) \
    -exec sed -i.bak -e "s/__GAME_SLUG__/${SLUG}/g" -e "s/__GAME_CRATE__/${CRATE}/g" {} +
  find "${dir}" -type f -name '*.bak' -exec rm -f {} +
}

# Insert member entries before the markers in the root Cargo.toml.
# Matches the marker's indentation and line ending (LF or CRLF); skips entries
# already present in the same array.
register_members() {
  local tmp="Cargo.toml.factory.tmp"
  local line trimmed eol indent kind name entry
  local section=0 last_newline=1
  local -A seen=()
  : > "${tmp}"
  # Pure bash (no awk/sed) so CR bytes survive on every platform.
  while IFS= read -r line || { last_newline=0; [[ -n "${line}" ]]; }; do
    trimmed="${line%$'\r'}"
    trimmed="${trimmed#"${trimmed%%[![:space:]]*}"}"
    if [[ "${trimmed}" == default-members* ]]; then
      section=1
    fi
    if [[ "${trimmed}" == '"games/'*'",' ]]; then
      seen["${section}|${trimmed}"]=1
    fi
    kind=""
    if [[ "${trimmed}" == "${WORKSPACE_MARKER}" ]]; then
      kind="core desktop wasm"
    elif [[ "${trimmed}" == "${DEFAULT_MARKER}" ]]; then
      kind="core desktop"
    fi
    if [[ -n "${kind}" ]]; then
      indent="${line%%[![:space:]]*}"
      eol=$'\n'
      if [[ "${line}" == *$'\r' ]]; then
        eol=$'\r\n'
      fi
      for name in ${kind}; do
        entry="\"games/${SLUG}/${name}\","
        if [[ -z "${seen["${section}|${entry}"]+x}" ]]; then
          printf '%s%s%s' "${indent}" "${entry}" "${eol}" >> "${tmp}"
        fi
      done
    fi
    printf '%s' "${line}" >> "${tmp}"
    if [[ "${last_newline}" -eq 1 ]]; then
      printf '\n' >> "${tmp}"
    fi
  done < Cargo.toml
  mv "${tmp}" Cargo.toml
}

scaffold() { # task 5.3: copy skeleton, substitute placeholders, register members
  local dir="games/${SLUG}"
  if [[ -e "${dir}" ]]; then
    echo "games/${SLUG} exists; skipping scaffold"
    return 0
  fi
  # Verify markers before any modification.
  [[ -d templates/game-skeleton ]] || die "missing templates/game-skeleton"
  [[ -f Cargo.toml ]] || die "root Cargo.toml not found"
  grep -qF -- "${WORKSPACE_MARKER}" Cargo.toml \
    || die "Cargo.toml is missing marker: ${WORKSPACE_MARKER}"
  grep -qF -- "${DEFAULT_MARKER}" Cargo.toml \
    || die "Cargo.toml is missing marker: ${DEFAULT_MARKER}"

  run mkdir -p games
  run cp -R templates/game-skeleton "${dir}"
  run substitute_placeholders
  run register_members
}

# ---------------------------------------------------------------------------
# Stage prompts and verification (tasks 5.4)
# ---------------------------------------------------------------------------
readonly SCOPE_REMINDER_TAIL='Write only under games/<game>/. Never modify specs/, .kiro/, .github/, scripts/ or templates/. Do not run git commands that change history or push.'
stage_scope_reminder() {
  echo "${SCOPE_REMINDER_TAIL//<game>/${SLUG}}"
}
# Both stages record their spec interpretations in one reviewable file.
assumptions_instructions() {
  cat <<EOF
Record every assumption in games/${SLUG}/ASSUMPTIONS.md. Create the file if it
does not exist and keep earlier entries. Add a "## $1" section listing each
place where the spec was ambiguous, contradictory or silent, the spec section
it concerns, and what you chose. Also note any spec value you found to be wrong.
If there are none, write "None." under the section. The Runner prints this file
for review and commits it with the game.
EOF
}
prompt_core() {
  cat <<EOF
You are implementing Stage A (core) of the game "${SLUG}".

Implement games/${SLUG}/core (package ${SLUG}-core) strictly from the
specification in specs/${SLUG}/spec.md and specs/${SLUG}/scenarios.md. Do not
invent rules that are not in those files. If a requirement looks wrong, stop
and report it instead of changing it.

Required test layers in the core crate:
- unit tests for individual rules and edge cases;
- deterministic headless replay tests (fixed seed, scripted input, fixed dt);
- proptest invariants for arbitrary seeds, inputs and dt values;
- scoped #[cfg(kani)] harnesses for bounded, discrete state machines only.

Follow the architecture steering: no I/O, no clock, seeded Rng, dt clamped to
MAX_DT at the top of every update. Do not weaken, delete or ignore tests.
Only touch the core crate in this stage, plus games/${SLUG}/ASSUMPTIONS.md.

$(assumptions_instructions "Stage A (core)")

$(stage_scope_reminder)

The Runner verifies your work with:
  cargo fmt --all -- --check
  cargo clippy -p ${SLUG}-core --all-targets -- -D warnings
  cargo test -p ${SLUG}-core
$(if [[ "${HAVE_KANI}" -eq 1 ]]; then echo "  cargo kani -p ${SLUG}-core"; else echo "CI also runs: cargo kani -p ${SLUG}-core (keep the harnesses small and bounded)"; fi)
EOF
}
prompt_shells() {
  cat <<EOF
You are implementing Stage B (shells) of the game "${SLUG}".

The core crate games/${SLUG}/core (package ${SLUG}-core) is finished. Wire
games/${SLUG}/desktop and games/${SLUG}/wasm strictly against the public API of
${SLUG}-core. Do not reach into private modules, duplicate core types, or put
game rules, collision, scoring or state transitions in a shell. If a shell
needs new behavior, stop and report it. Do not edit the core crate.

Keep the #[wasm_bindgen_test] smoke test in games/${SLUG}/wasm (it builds a
Game and ticks once).

$(assumptions_instructions "Stage B (desktop, wasm)")

$(stage_scope_reminder)

The Runner verifies your work with:
  cargo fmt --all -- --check
  cargo clippy -p ${SLUG}-desktop -p ${SLUG}-wasm --all-targets -- -D warnings
  cargo check -p ${SLUG}-desktop
  cargo check -p ${SLUG}-wasm --target wasm32-unknown-unknown
$(if [[ "${HAVE_WASM_TEST}" -eq 1 ]]; then echo "  cargo test -p ${SLUG}-wasm --target wasm32-unknown-unknown --tests  (runner: wasm-bindgen-test-runner, in Node)"; else echo "CI also runs: cargo test -p ${SLUG}-wasm --target wasm32-unknown-unknown --tests with wasm-bindgen-test-runner (in Node, so the smoke test must not require a browser)"; fi)
EOF
}
# Each verify function runs every command (stopping at the first failure) and
# returns non-zero on failure. Output goes to stdout/stderr for capture.
verify_core() {
  cargo fmt --all -- --check \
    && cargo clippy -p "${SLUG}-core" --all-targets -- -D warnings \
    && cargo test -p "${SLUG}-core" \
    && { [[ "${HAVE_KANI}" -eq 0 ]] || cargo kani -p "${SLUG}-core"; }
}
verify_shells() {
  cargo fmt --all -- --check \
    && cargo clippy -p "${SLUG}-desktop" -p "${SLUG}-wasm" --all-targets -- -D warnings \
    && cargo check -p "${SLUG}-desktop" \
    && cargo check -p "${SLUG}-wasm" --target wasm32-unknown-unknown \
    && { [[ "${HAVE_WASM_TEST}" -eq 0 ]] \
      || CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUNNER=wasm-bindgen-test-runner \
        cargo test -p "${SLUG}-wasm" --target wasm32-unknown-unknown --tests; }
}
# Per-run log directory: prompts, agent transcripts and verification output.
# Defaults to target/factory/<slug>-<timestamp> (git-ignored, survives reboots).
# Override with FACTORY_LOG_DIR=<dir>.
STAGE_LOG_DIR=""
ensure_log_dir() {
  if [[ -z "${STAGE_LOG_DIR}" ]]; then
    STAGE_LOG_DIR="${FACTORY_LOG_DIR:-target/factory/${SLUG}-$(date +%Y%m%d-%H%M%S)}"
    mkdir -p "${STAGE_LOG_DIR}"
    echo "Logs: ${STAGE_LOG_DIR}"
  fi
}
# run_stage <name> <prompt_fn> <verify_fn>
# Up to MAX_RETRIES fresh kiro-cli sessions. Each session is followed by the
# Runner's own verification; the agent's output never decides success.
# Files per attempt N: <stage>.N.prompt, <stage>.N.transcript, <stage>.N.verify.log
run_stage() {
  local name="$1" prompt_fn="$2" verify_fn="$3"
  local attempt tail_text="" slug_name base log prompt_file transcript
  if [[ "${DRY_RUN}" -eq 1 ]]; then
    echo "DRY-RUN: ${name}: up to ${MAX_RETRIES} fresh sessions: ${prompt_fn} | kiro-cli chat --v3 --no-interactive --agent arcade-builder"
    echo "DRY-RUN: ${name}: verify with ${verify_fn}; on failure retry with the last 80 lines; abort after ${MAX_RETRIES} failures"
    echo "DRY-RUN: ${name}: save prompts, transcripts and verify logs under ${FACTORY_LOG_DIR:-target/factory/${SLUG}-<timestamp>}"
    return 0
  fi
  ensure_log_dir
  slug_name="$(printf '%s' "${name}" | tr -c 'A-Za-z0-9\n' '-' | sed -e 's/-*$//')"
  for ((attempt = 1; attempt <= MAX_RETRIES; attempt++)); do
    base="${STAGE_LOG_DIR}/${slug_name}.${attempt}"
    prompt_file="${base}.prompt"
    transcript="${base}.transcript"
    log="${base}.verify.log"
    echo "${name}: session ${attempt}/${MAX_RETRIES}"
    {
      "${prompt_fn}"
      if [[ -n "${tail_text}" ]]; then
        printf '\nPrevious attempt failed verification. Last output:\n%s\n' "${tail_text}"
      fi
    } > "${prompt_file}"
    # tee keeps the live output on screen and saves the transcript. With
    # pipefail the pipeline reports kiro-cli's exit status.
    if ! kiro-cli chat --v3 --no-interactive --agent arcade-builder < "${prompt_file}" 2>&1 \
      | tee "${transcript}"; then
      echo "warning: ${name}: kiro-cli session ${attempt} exited non-zero; verifying anyway" >&2
    fi
    # errexit is suspended inside "if", so verify functions chain with &&.
    if "${verify_fn}" > "${log}" 2>&1; then
      echo "${name}: verification passed"
      return 0
    fi
    tail_text="$(tail -n 80 "${log}")"
    echo "${name}: verification failed (attempt ${attempt}/${MAX_RETRIES}); see ${log}" >&2
  done
  echo "error: ${name} failed verification after ${MAX_RETRIES} sessions; logs in ${STAGE_LOG_DIR}. Nothing committed or pushed." >&2
  exit 1
}

# Print the agent's recorded assumptions so they are reviewed before the PR.
report_assumptions() {
  local file="games/${SLUG}/ASSUMPTIONS.md"
  if [[ "${DRY_RUN}" -eq 1 ]]; then
    echo "DRY-RUN: print ${file} for review"
    return 0
  fi
  if [[ -s "${file}" ]]; then
    echo "---- ${file} (review before opening the PR) ----"
    cat "${file}"
    echo "---- end of ${file} ----"
  else
    echo "warning: ${file} is missing or empty; the agent recorded no assumptions" >&2
  fi
}

# Print every path changed relative to BASELINE (committed, staged, unstaged,
# deleted and untracked), one per line. Changes already in BASELINE are not
# listed because everything is diffed against it.
changed_since_baseline() {
  {
    git diff --name-only --no-renames "${BASELINE}" --
    git ls-files --others --exclude-standard
  } | sort -u
}

policy_gate() { # task 5.5: reject Protected_Paths changes since BASELINE (Req 12)
  if [[ "${DRY_RUN}" -eq 1 ]]; then
    echo "DRY-RUN: policy gate: git diff --name-only \$BASELINE + untracked, matching ${PROTECTED_RE}"
    return 0
  fi
  [[ -n "${BASELINE}" ]] || die "policy gate: Baseline_SHA is not set"
  local changed path
  local -a violations=()
  changed="$(changed_since_baseline)"
  while IFS= read -r path; do
    [[ -n "${path}" ]] || continue
    if [[ "${path}" =~ ${PROTECTED_RE} ]]; then
      violations+=("${path}")
    fi
  done <<< "${changed}"

  if [[ "${#violations[@]}" -gt 0 ]]; then
    echo "error: policy gate failed; Protected_Paths changed since ${BASELINE}:" >&2
    printf '  %s\n' "${violations[@]}" >&2
    if grep -q '^\.kiro/agents/' < <(printf '%s\n' "${violations[@]}"); then
      echo "hint: kiro-cli may have rewritten the agent profile (a format upgrade, not an agent edit)." >&2
      echo "      Merge the rewritten profile to ${BASE_BRANCH} through its own pull request, then start over from a fresh ${BASE_BRANCH}." >&2
    fi
    echo "Nothing committed or pushed." >&2
    exit 1
  fi
  echo "Policy gate passed."
}

# Print the GitHub compare URL for remote URL $1 and branch $2; return 1 if the
# remote is not a recognizable GitHub URL. Accepts:
#   https://[user[:token]@]github.com/owner/repo[.git][/]   (also http://)
#   ssh://[user@]github.com[:port]/owner/repo[.git][/]
#   [user@]github.com:owner/repo[.git][/]
compare_url() {
  local url="$1" branch="$2" rest owner repo
  url="${url%%[[:space:]]}"
  url="${url%/}"
  case "${url}" in
    http://* | https://* | ssh://* | git://*)
      rest="${url#*://}"
      rest="${rest#*@}"
      [[ "${rest}" == github.com[/:]* ]] || return 1
      rest="${rest#github.com}"
      rest="${rest#:}"
      rest="${rest#/}"
      # ssh://host:port/owner/repo leaves a numeric port segment first.
      if [[ "${rest}" =~ ^[0-9]+/ ]]; then
        rest="${rest#*/}"
      fi
      ;;
    *)
      rest="${url#*@}"
      [[ "${rest}" == github.com:* ]] || return 1
      rest="${rest#github.com:}"
      ;;
  esac
  rest="${rest%.git}"
  [[ "${rest}" =~ ^([A-Za-z0-9_.-]+)/([A-Za-z0-9_.-]+)$ ]] || return 1
  owner="${BASH_REMATCH[1]}"
  repo="${BASH_REMATCH[2]}"
  printf 'https://github.com/%s/%s/compare/main...%s\n' "${owner}" "${repo}" "${branch}"
}

print_compare_info() {
  local remote_url="" url
  remote_url="$(git remote get-url "${REMOTE}" 2>/dev/null || true)"
  if [[ "${DRY_RUN}" -eq 1 ]]; then
    echo "DRY-RUN: print the compare URL for feat/${SLUG} (nothing was pushed)"
    return 0
  fi
  if url="$(compare_url "${remote_url}" "feat/${SLUG}")"; then
    echo "Open a pull request when CI is green:"
    echo "  ${url/compare\/main.../compare/${BASE_BRANCH}...}"
  else
    echo "Pushed branch: feat/${SLUG}"
    echo "Could not derive a GitHub compare URL from the ${REMOTE} remote."
    echo "Open a pull request from feat/${SLUG} into ${BASE_BRANCH} on your git host."
  fi
}

publish() { # task 5.5: stage, commit, push, print compare URL (Req 13)
  local branch="feat/${SLUG}"
  local -a paths=("games/${SLUG}" Cargo.toml)
  [[ -e Cargo.lock ]] && paths+=(Cargo.lock)

  run git add -- "${paths[@]}"
  if [[ "${DRY_RUN}" -eq 0 ]] && git diff --cached --quiet -- "${paths[@]}"; then
    die "nothing to commit for ${SLUG}; nothing pushed"
  fi
  run git commit -m "feat(${SLUG}): implement core, desktop, and wasm from spec" -- "${paths[@]}"
  run git push -u "${REMOTE}" "${branch}"
  print_compare_info
}
# ---------------------------------------------------------------------------
# Main
# ---------------------------------------------------------------------------
main() {
  parse_args "$@"
  preflight
  lock_spec
  scaffold
  run_stage "Stage A (core)" prompt_core verify_core
  run_stage "Stage B (desktop, wasm)" prompt_shells verify_shells
  report_assumptions
  policy_gate
  publish
  if [[ "${DRY_RUN}" -eq 1 ]]; then
    echo "DRY-RUN: preflight passed for ${SLUG} (crate ${CRATE})"
  elif [[ -n "${STAGE_LOG_DIR}" ]]; then
    echo "Prompts, agent transcripts and verify logs: ${STAGE_LOG_DIR}"
  fi
}

# Run only when executed, so scripts/test-factory.sh can source the helpers.
if [[ "${BASH_SOURCE[0]}" == "${0}" ]]; then
  main "$@"
fi
