#!/bin/sh
# dine: brings a sandbox's work and Claude Code conversation to this
# computer. In your clone of the project:
#   curl -fsSL @APP@/handoff/<code> | sh
#   curl -fsSL @APP@/handoff/<code> | sh -s -- --stash   (your changes set aside first)
# It needs only sh, curl, git and tar. The line works once, for 5 minutes.
main() {
  set -eu
  command -v git >/dev/null 2>&1 || { echo "dine: this needs git" >&2; exit 1; }
  # What would stop the pack, checked before the line is used up.
  stash= into=
  for a in "$@"; do
    case $a in --stash) stash=yes ;; --into) into=yes ;; esac
  done
  if [ -z "$stash$into" ] && git rev-parse --git-dir >/dev/null 2>&1 && [ -n "$(git status --porcelain)" ]; then
    echo "dine: this clone has uncommitted changes. Commit them, or set them aside first with:" >&2
    echo "  curl -fsSL @APP@/handoff/@CODE@ | sh -s -- --stash" >&2
    echo "Nothing was changed, and the line still works." >&2
    exit 1
  fi
  umask 077
  tmp=$(mktemp -d "${TMPDIR:-/tmp}/dine-pull.XXXXXX")
  trap 'rm -rf "$tmp"' EXIT
  trap 'exit 130' INT TERM
  # What this clone has, so the pack leaves it out.
  q=
  if git rev-parse --git-dir >/dev/null 2>&1; then
    for h in $(haves); do
      case $h in *[!0-9a-f]*) ;; *) q="$q&have=$h" ;; esac
    done
  fi
  echo "dine: packing the work in the sandbox..." >&2
  if ! curl -fS --progress-bar -o "$tmp/resume.sh" "@APP@/handoff/@CODE@/pack?v=1$q"; then
    echo "dine: could not fetch the work. The line works once, for 5 minutes: get a new one from the app (Resume on my computer)." >&2
    exit 1
  fi
  if ! sh "$tmp/resume.sh" "$@" </dev/null; then
    # The line is used up: the pack stays, to run again once fixed.
    kept=$(mktemp "${TMPDIR:-/tmp}/dine-resume.XXXXXX")
    mv "$tmp/resume.sh" "$kept"
    echo "dine: the pack is kept in $kept: run  sh $kept  with the option it asked for." >&2
    exit 1
  fi
}
haves() {
@HAVES@
}
main "$@"
