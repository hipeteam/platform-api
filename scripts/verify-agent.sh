#!/bin/sh

ROOT="$(git rev-parse --show-toplevel)" || exit 1
cd "$ROOT" || exit 1

export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-6}"
STAMP_TTL=900
STAMP_FILE="$(git rev-parse --git-path .prepush-stamp)" || exit 1

compute_fingerprint() {
    {
        git rev-parse HEAD
        git status --porcelain --untracked-files=all
        git -c core.safecrlf=false diff --binary HEAD
        git ls-files --others --exclude-standard | while IFS= read -r path; do
            if [ -f "$path" ]; then
                printf '%s ' "$path"
                git hash-object -- "$path"
            fi
        done
    } | sha256sum | awk '{ print $1 }'
}

check_stamp() {
    if [ ! -f "$STAMP_FILE" ]; then
        return 1
    fi

    IFS=' ' read -r STAMP_TIME STAMP_FINGERPRINT < "$STAMP_FILE"
    case "$STAMP_TIME" in
        ''|*[!0-9]*) return 1 ;;
    esac

    CURRENT_TIME="$(date +%s)"
    AGE=$((CURRENT_TIME - STAMP_TIME))
    if [ "$AGE" -ge 0 ] && [ "$AGE" -lt "$STAMP_TTL" ] &&
        [ "$STAMP_FINGERPRINT" = "$(compute_fingerprint)" ]; then
        printf '[SKIP] tree already verified (%ss ago)\n' "$AGE"
        return 0
    fi
    return 1
}

run_step() {
    STEP_NAME="$1"
    shift
    START="$(date +%s)"
    if OUTPUT=$("$@" 2>&1); then
        printf '[PASS] %s (%ss)\n' "$STEP_NAME" "$(( $(date +%s) - START ))"
    else
        STATUS=$?
        printf '[FAIL] %s (%ss)\n' "$STEP_NAME" "$(( $(date +%s) - START ))"
        printf '%s\n' "$OUTPUT"
        return "$STATUS"
    fi
}

if check_stamp; then
    exit 0
fi

START_FINGERPRINT="$(compute_fingerprint)"

run_step "cargo fmt" cargo fmt --all -- --check || exit 1
run_step "cargo clippy" cargo clippy --workspace --all-targets -- -D warnings || exit 1
run_step "cargo test" cargo test --workspace --lib --bins --tests --quiet || exit 1

if [ "$START_FINGERPRINT" != "$(compute_fingerprint)" ]; then
    echo "[FAIL] worktree changed during verification; rerun checks"
    exit 1
fi

printf '%s %s\n' "$(date +%s)" "$START_FINGERPRINT" > "$STAMP_FILE"
