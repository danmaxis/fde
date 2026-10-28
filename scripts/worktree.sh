#!/usr/bin/env bash
# Guarded worktree lifecycle for the parallel worktree routine in AGENTS.md.
#
#   scripts/worktree.sh create <task> [--base <ref>] [--agent <id> --model <id>] [--prompt-file <file>]
#   scripts/worktree.sh status
#   scripts/worktree.sh remove <task> [--dry-run] [--reviewed]
#
# create  refuses a dirty main checkout, resolves the base to an exact commit
#         (default: HEAD of the integration branch), and verifies the new
#         worktree really starts there (Orca otherwise defaults to origin/master).
# remove  refuses unless the worker's report is committed under docs/handoffs/
#         with the task name, any commits on the worker branch are already in
#         the integration branch, and the worktree has no changes that differ
#         from the integration branch. When the coordinator changed worker files
#         while merging (conflicts, review fixes), --reviewed accepts the listed
#         differences after review. It never uses rm -rf or git branch -D.
#
# Environment: ORCA (Orca CLI path), FDE_INTEGRATION (integration branch,
# default: the main checkout's current branch).
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
ORCA="${ORCA:-/home/ai-debian/.config/orca/cli/bin/orca}"
INTEGRATION="${FDE_INTEGRATION:-$(git -C "$ROOT" branch --show-current)}"

die() { echo "worktree.sh: $*" >&2; exit 1; }
git_main() { git -C "$ROOT" "$@"; }

# Prints "<path> <branch>" for the linked worktree whose directory is <task>.
find_worktree() {
    local task="$1" path="" branch=""
    while read -r key value; do
        case "$key" in
            worktree) path="$value"; branch="" ;;
            branch) branch="${value#refs/heads/}" ;;
            "") if [[ "$path" != "$ROOT" && "$(basename "$path")" == "$task" ]]; then
                    echo "$path $branch"; return 0
                fi ;;
        esac
    done < <(git_main worktree list --porcelain; echo)
    return 1
}

# Files the worker changed (tracked or untracked, ignoring the report) whose
# content differs from the integration branch.
unmerged_files() {
    local path="$1" file
    while IFS= read -r file; do
        [[ "$file" == "WORKER_REPORT.md" ]] && continue
        if [[ -e "$path/$file" ]]; then
            git_main show "$INTEGRATION:$file" 2>/dev/null | cmp -s - "$path/$file" || echo "$file"
        elif git_main cat-file -e "$INTEGRATION:$file" 2>/dev/null; then
            echo "$file (deleted in worktree)"
        fi
    done < <(git -C "$path" status --porcelain=v1 --untracked-files=all | cut -c4- | sed 's/.* -> //')
}

cmd_create() {
    local task="${1:-}"; shift || true
    [[ "$task" =~ ^[a-z0-9][a-z0-9-]*$ ]] || die "task name must be kebab-case"
    local base="$INTEGRATION" agent="" model="" prompt_file=""
    while [[ $# -gt 0 ]]; do
        case "$1" in
            --base) base="$2"; shift 2 ;;
            --agent) agent="$2"; shift 2 ;;
            --model) model="$2"; shift 2 ;;
            --prompt-file) prompt_file="$2"; shift 2 ;;
            *) die "unknown option $1" ;;
        esac
    done
    [[ -z "$(git_main status --porcelain)" ]] || die "commit the integrated state first: main checkout is dirty"
    find_worktree "$task" >/dev/null && die "worktree $task already exists; use a fresh task name"
    local sha
    sha="$(git_main rev-parse --verify "$base^{commit}")" || die "base $base is not a commit"
    "$ORCA" worktree create --repo "path:$ROOT" --name "$task" --base-branch "$sha" --no-parent --json
    local found path head
    found="$(find_worktree "$task")" || die "Orca did not create a git worktree named $task"
    path="${found%% *}"
    head="$(git -C "$path" rev-parse HEAD)"
    [[ "$head" == "$sha" ]] || die "worktree $path started at $head, not base $sha; reset it before briefing a worker"
    echo "created $task at $path from $sha"
    # Launch only after the base is verified. A separate launch is also what
    # lets OpenCode select a model, which it refuses during worktree create.
    [[ -n "$agent" ]] || return 0
    local args=(agent launch --agent "$agent" --worktree "path:$path" --json)
    [[ -n "$model" ]] && args+=(--model "$model")
    [[ -n "$prompt_file" ]] && args+=(--prompt "$(cat "$prompt_file")")
    "$ORCA" "${args[@]}"
    echo "launched $agent${model:+ ($model)} in $task"
}

cmd_status() {
    local path="" branch=""
    printf '%-32s %-40s %-10s %s\n' TASK BRANCH HEAD STATE
    while read -r key value; do
        case "$key" in
            worktree) path="$value"; branch="" ;;
            branch) branch="${value#refs/heads/}" ;;
            "") if [[ -n "$path" && "$path" != "$ROOT" ]]; then
                    local state="ready-to-remove" n
                    n="$(unmerged_files "$path" | wc -l)"
                    git_main merge-base --is-ancestor "$branch" "$INTEGRATION" 2>/dev/null || state="unmerged-commits"
                    [[ "$n" -gt 0 ]] && state="$n file(s) not in $INTEGRATION"
                    printf '%-32s %-40s %-10s %s\n' "$(basename "$path")" "$branch" \
                        "$(git -C "$path" rev-parse --short HEAD)" "$state"
                fi
                path="" ;;
        esac
    done < <(git_main worktree list --porcelain; echo)
}

cmd_remove() {
    local task="${1:-}" dry_run=0 reviewed=0
    [[ -n "$task" ]] || die "usage: remove <task> [--dry-run] [--reviewed]"
    shift
    while [[ $# -gt 0 ]]; do
        case "$1" in
            --dry-run) dry_run=1 ;;
            --reviewed) reviewed=1 ;;
            *) die "unknown option $1" ;;
        esac
        shift
    done
    local found path branch
    found="$(find_worktree "$task")" || die "no linked worktree named $task"
    path="${found%% *}"; branch="${found#* }"
    git_main ls-tree -r --name-only "$INTEGRATION" -- docs/handoffs | grep -q -- "$task" \
        || die "save the worker report to docs/handoffs/ (name containing $task) and commit it on $INTEGRATION first"
    [[ -z "$branch" ]] || git_main merge-base --is-ancestor "$branch" "$INTEGRATION" \
        || die "branch $branch has commits not in $INTEGRATION"
    local pending
    pending="$(unmerged_files "$path")"
    if [[ -n "$pending" && "$reviewed" -eq 0 ]]; then
        die "worktree changes not in $INTEGRATION (pass --reviewed if the coordinator superseded them):"$'\n'"$pending"
    fi
    [[ -z "$pending" ]] || echo "accepted as reviewed (superseded in $INTEGRATION):"$'\n'"$pending"
    if [[ "$dry_run" -eq 1 ]]; then
        echo "dry-run: $task at $path ($branch) is safe to remove"
        return 0
    fi
    # Accepted work is all in the integration branch, so the leftover
    # working-tree copy (including the untracked report) may be discarded.
    "$ORCA" worktree rm --worktree "path:$path" --force --json
    # Orca finishes removal asynchronously; prune only once the checkout is gone.
    local waited=0
    while [[ -e "$path" && "$waited" -lt 60 ]]; do
        sleep 1
        waited=$((waited + 1))
    done
    [[ ! -e "$path" ]] || die "worktree $path still present after removal; check Orca"
    git_main worktree prune
    if [[ -n "$branch" ]] && git_main show-ref --verify --quiet "refs/heads/$branch"; then
        git_main branch -d "$branch"
    fi
    echo "removed $task"
}

case "${1:-}" in
    create) shift; cmd_create "$@" ;;
    status) cmd_status ;;
    remove) shift; cmd_remove "$@" ;;
    *) sed -n '2,10p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'; exit 2 ;;
esac
