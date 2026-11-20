#!/bin/sh
# Checks, on an Apple-silicon Mac, every slice of dine's macOS support built
# so far (docs/macos.md), in order. Stops at the first failure and says why.
# Needs no admin password and changes nothing outside a temporary folder.
#
#   sh scripts/macos-verify.sh            # build from this checkout (needs cargo)
#   DINE_MACOS_DIR=<dir> sh scripts/macos-verify.sh
#       # use dine and dine-guest from <dir>, e.g. the unpacked
#       # dine-aarch64-macos artifact of the "macos" workflow:
#       #   run=$(gh run list -R aktech/dinery -w macos -b main -s success -L 1 --json databaseId -q '.[0].databaseId')
#       #   gh run download "$run" -R aktech/dinery -n dine-aarch64-macos -D /tmp/dm
#       #   tar -xzf /tmp/dm/dine-*-aarch64-macos.tar.gz -C /tmp/dm
set -eu

step() { printf '\n== %s\n' "$1"; }
ok() { printf 'ok       %s\n' "$1"; }
fail() { printf 'FAILED   %s\n' "$1" >&2; exit 1; }

work=$(mktemp -d "${TMPDIR:-/tmp}/dine-verify.XXXXXX")
pid=
cleanup() {
  [ -z "$pid" ] || kill "$pid" 2>/dev/null || true
  rm -rf "$work"
}
trap cleanup EXIT
trap 'cleanup; exit 130' INT
trap 'cleanup; exit 143' TERM

step "slice 0: this machine"
[ "$(uname -s)" = Darwin ] || fail "not macOS: $(uname -s)"
[ "$(uname -m)" = arm64 ] || fail "not Apple silicon: $(uname -m) (msb supports arm64 Macs only)"
major=$(sw_vers -productVersion | cut -d. -f1)
[ "$major" -ge 14 ] || fail "macOS $(sw_vers -productVersion): msb needs macOS 14 or newer"
ok "macOS $(sw_vers -productVersion) on arm64"

step "slice 1: dine builds and dined answers its owner"
if [ -n "${DINE_MACOS_DIR:-}" ]; then
  bin=$DINE_MACOS_DIR
else
  command -v cargo >/dev/null || fail "no cargo: install Rust (https://rustup.rs) or set DINE_MACOS_DIR (see the top of this script)"
  root=$(cd "$(dirname "$0")/.." && pwd)
  (cd "$root" && cargo build --locked --release -p dine) || fail "cargo build"
  bin=$root/target/release
fi
[ -x "$bin/dine" ] || fail "no dine in $bin"
file "$bin/dine" | grep -q 'arm64' || fail "$bin/dine is not an arm64 Mac binary: $(file "$bin/dine")"
"$bin/dine" --version || fail "dine --version"
ok "dine runs"

export DINE_HOME="$work/d" XDG_CONFIG_HOME="$work/config"
"$bin/dine" daemon >"$work/dined.log" 2>&1 &
pid=$!
answered=
i=0
while [ $i -lt 60 ]; do
  "$bin/dine" doctor >"$work/doctor.txt" 2>&1 || true
  grep -q '^ok       dined answers' "$work/doctor.txt" && { answered=1; break; }
  kill -0 "$pid" 2>/dev/null || break
  i=$((i + 1))
  sleep 1
done
[ -n "$answered" ] || { cat "$work/dined.log" >&2; fail "dined did not answer dine doctor (its log is above)"; }
ok "dined answers its owner over its socket"
grep -q 'sandbox backend: Msb' "$work/dined.log" || { cat "$work/dined.log" >&2; fail "dined did not pick msb"; }
ok "dined picked the msb backend"

kill "$pid" 2>/dev/null || true
pid=
unset DINE_HOME XDG_CONFIG_HOME

step "slice 3: the installed dine (install.sh's launchd agent)"
label=io.github.aktech.dine.dined
plist=$HOME/Library/LaunchAgents/$label.plist
if [ ! -f "$plist" ]; then
  printf 'skipped  dine is not installed on this Mac; to install the macos workflow build:\n'
  printf '           run=$(gh run list -R aktech/dinery -w macos -b main -s success -L 1 --json databaseId -q ".[0].databaseId")\n'
  printf '           gh run download "$run" -R aktech/dinery -n dine-aarch64-macos -D ~/dine-mac\n'
  printf '           DINE_FROM=~/dine-mac sh ~/dine-mac/install.sh\n'
  printf '\nAll slices checked so far pass; install, then run this again.\n'
  exit 0
fi
plutil -lint "$plist" >/dev/null || fail "$plist is not a valid plist"
launchctl print "gui/$(id -u)/$label" >"$work/job.txt" 2>&1 || fail "launchd has no job $label: launchctl bootstrap gui/$(id -u) $plist"
grep -q 'state = running' "$work/job.txt" || { cat "$work/job.txt" >&2; fail "launchd's dined is not running (log: ~/Library/Logs/dine/dined.log)"; }
ok "launchd runs dined"
[ "$("$HOME/.local/bin/msb" --version 2>/dev/null)" = "msb 0.7.15" ] || fail "msb 0.7.15 is not installed at ~/.local/bin/msb"
ok "msb 0.7.15 installed"
"$HOME/.local/bin/dine" doctor >"$work/doctor.txt" 2>&1 || true
cat "$work/doctor.txt"
grep -q '^ok       dined answers' "$work/doctor.txt" || fail "the installed dined does not answer (log: ~/Library/Logs/dine/dined.log)"
ok "the installed dined answers"
before=$(launchctl print "gui/$(id -u)/$label" | sed -n 's/^[[:space:]]*pid = //p')
launchctl kickstart -k "gui/$(id -u)/$label" || fail "launchctl kickstart could not restart dined"
i=0
until "$HOME/.local/bin/dine" doctor 2>/dev/null | grep -q '^ok       dined answers'; do
  i=$((i + 1))
  [ $i -lt 60 ] || fail "dined did not come back after a restart (log: ~/Library/Logs/dine/dined.log)"
  sleep 1
done
after=$(launchctl print "gui/$(id -u)/$label" | sed -n 's/^[[:space:]]*pid = //p')
[ -n "$after" ] && [ "$after" != "$before" ] || fail "dined's pid did not change on restart ($before, $after)"
ok "dined restarts under launchd"

step "slice 2: arm64 sandboxes, network and credentials"
dine=$HOME/.local/bin/dine
msb=$HOME/.local/bin/msb
root=$(cd "$(dirname "$0")/.." && pwd)
python3 -c '' 2>/dev/null || fail "python3 is needed (install Apple's command line tools: xcode-select --install)"
# A plain shell agent: runs each line it is sent.
shell_agent="sh -c 'echo ready; while IFS= read -r c; do sh -c \"\$c\"; done'"
status_of() { "$dine" ls | awk -v id="$1" '$1 == id { print $2; exit }'; }
wait_agent() {
  i=0
  while :; do
    case $(status_of "$1") in
    working | idle | needs) return 0 ;;
    failed | lost | stopped | exited*) "$dine" ls; "$dine" logs "${1%%.*}" || true; fail "agent $1 did not start" ;;
    esac
    i=$((i + 1))
    [ $i -lt 200 ] || fail "agent $1 did not start in 10 minutes"
    sleep 3
  done
}
in_sandbox() { "$msb" exec "dine-${1%%.*}" -- sh -c "$2"; }
made=
# Device keys this run added to the fleet (see the credential check),
# signed out again at the end. Whether a key is this run's is decided by
# the fleet's list of devices before and after, never by the key file.
cli_key=
# Where dine keeps the CLI's key (crates/dine/src/paths.rs). A revoked key
# can never rejoin, so its file goes too. Set-but-empty variables mean
# something else to dine than to sh: refused below, before any sign-in.
if [ -n "${DINE_HOME:-}" ]; then
  cli_key_file=$DINE_HOME/data/cli-device.key
else
  cli_key_file=${XDG_DATA_HOME:-$HOME/.local/share}/dine/cli-device.key
fi
clients() { "$dine" fleet | sed -n '/^CLIENTS/,$p' | awk '/^  / { print $1 }'; }
# The devices dine device key names (CLI on <machine>, cli_signin.rs).
cli_clients() { "$dine" fleet | sed -n '/^CLIENTS/,$p' | awk '/^  / && $2 == "CLI" && $3 == "on" { print $1 }'; }
sign_out() {
  [ -n "$cli_key" ] || return 0
  for k in $cli_key; do
    "$dine" revoke "$k" >/dev/null 2>&1 || {
      printf 'PROBLEM  could not sign this CLI out again; run: dine revoke %s && rm %s\n' "$k" "$cli_key_file" >&2
      return 1
    }
  done
  rm -f "$cli_key_file"
  cli_key=
}
finish() {
  for w in $made; do "$dine" rm "$w" >/dev/null 2>&1 || true; done
  "$dine" cred rm verify-mac >/dev/null 2>&1 || true
  sign_out || true
  [ -z "${listener:-}" ] || kill "$listener" 2>/dev/null || true
  cleanup
}
trap finish EXIT
trap 'finish; exit 130' INT
trap 'finish; exit 143' TERM

"$dine" setup || fail "dine setup could not build the arm64 base image"
ok "the arm64 base image builds"
id=$("$dine" new --agent "$shell_agent" --no-attach --no-creds --memory 1G) || fail "dine new"
made="$made ${id%%.*}"
wait_agent "$id"
[ "$(in_sandbox "$id" 'uname -m')" = aarch64 ] || fail "the sandbox is not arm64 Linux"
ok "a sandbox runs arm64 Linux"
code=$(in_sandbox "$id" "curl -sS -m 20 -o /dev/null -w '%{http_code}' https://example.com" || true)
[ "$code" = 200 ] || fail "the sandbox cannot reach the internet (HTTP $code)"
ok "the sandbox reaches the internet"

# The Mac's own network must stay out of reach: a port open on its LAN
# address answers the Mac, never the sandbox.
lan=$(ipconfig getifaddr en0 2>/dev/null || ipconfig getifaddr en1 2>/dev/null || true)
if [ -n "$lan" ]; then
  port=$((20000 + $$ % 10000))
  nc -lk "$port" >/dev/null 2>&1 &
  listener=$!
  sleep 1
  nc -z -w 3 "$lan" "$port" || fail "test listener on $lan:$port does not answer the Mac itself"
  if in_sandbox "$id" "timeout 5 bash -c '</dev/tcp/$lan/$port'" 2>/dev/null; then
    fail "the sandbox reached a port on the Mac's LAN address $lan"
  fi
  kill "$listener" 2>/dev/null || true
  listener=
  ok "the sandbox cannot reach the Mac's LAN address ($lan)"
else
  printf 'skipped  no LAN address on en0/en1, so the host-isolation check did not run\n'
fi

# A credential: the sandbox holds a placeholder, and the real value is
# nowhere in its processes or files (searched here, never sent in).
# On a worker (a Mac that joined a fleet) only a signed device may give a
# sandbox credentials, as the app does: sign this CLI in for the check,
# and out again at the end unless it was signed in before.
# dine fleet lists this machine first; a worker is one of two or more
# machines and not the control plane.
if "$dine" fleet 2>/dev/null | sed -n '/^MACHINES/,/^CLIENTS/p' |
  awk '/^  / { n++; if (n == 1 && !/\(control plane\)/) worker = 1 } END { exit !(worker && n >= 2) }'; then
  if { [ "${DINE_HOME+set}" = set ] && [ -z "$DINE_HOME" ]; } ||
    { [ "${XDG_DATA_HOME+set}" = set ] && [ -z "$XDG_DATA_HOME" ]; }; then
    fail "DINE_HOME or XDG_DATA_HOME is set but empty; unset it and run this again"
  fi
  before=$(clients) || fail "dine fleet"
  signed=0
  key=$("$dine" device key) || signed=$?
  # Every CLI device that appeared during the sign-in is this run's, even when
  # dine device key failed after admitting the key.
  after=$(cli_clients) || fail "dine fleet"
  for k in $after; do
    printf '%s\n' "$before" | grep -qx "$k" || cli_key="$cli_key $k"
  done
  [ "$signed" = 0 ] || fail "dine device key"
  if printf '%s\n' "$before" | grep -qx "$key"; then
    ok "this CLI was already signed in as a device of the fleet; it stays signed in"
  else
    ok "this CLI is signed in as a device of the fleet for this check, as the app is"
  fi
fi
value="verify-$(openssl rand -hex 20)"
printf '%s\n' "$value" | "$dine" cred add verify-mac --env VERIFY_TOKEN --host verify.example.com --header Authorization ||
  fail "dine cred add"
cid=$("$dine" new --agent "$shell_agent" --no-attach --cred verify-mac --memory 1G) || fail "dine new --cred"
made="$made ${cid%%.*}"
wait_agent "$cid"
seen=$(in_sandbox "$cid" 'printf %s "$VERIFY_TOKEN"; cat /proc/[0-9]*/environ 2>/dev/null | tr "\0" "\n" | grep "^VERIFY_TOKEN=" | head -1')
case $seen in *'$MSB_'*) ;; *) fail "the sandbox does not hold a placeholder for the credential" ;; esac
found=$("$msb" exec "dine-${cid%%.*}" -- sh -c 'cat /proc/[0-9]*/environ /proc/[0-9]*/cmdline 2>/dev/null; find /home /root /tmp /var /run /etc /workspace -xdev -type f -size -16M -print0 2>/dev/null | xargs -0 cat 2>/dev/null' |
  E2E_NEEDLE=$value E2E_PROOF='VERIFY_TOKEN=$MSB_' python3 -I "$root/scripts/e2e-fresh/count.py")
echo "searched the VM: $found"
set -- $found
[ "${5:-0}" -gt 0 ] || fail "the VM dump does not show the placeholder, so the search proves nothing: $found"
[ "${3:-1}" = 0 ] || fail "the real credential value is inside the sandbox"
ok "the sandbox holds only a placeholder; the real value is not in the VM"

for w in $made; do "$dine" rm "$w" >/dev/null || fail "dine rm $w"; done
made=
"$dine" cred rm verify-mac >/dev/null || true
sign_out || fail "this CLI is still signed in as a device of the fleet"

step "slice 4: this Mac in the fleet"
machines() { "$dine" fleet | sed -n '/^MACHINES/,/^CLIENTS/p' | awk '/^  / { print $2 }'; }
if [ "$(machines | grep -c .)" -lt 2 ]; then
  if [ -z "${DINE_JOIN_TOKEN:-}" ]; then
    printf 'skipped  this Mac is not in a fleet yet. On a machine already in the fleet run: dine invite\n'
    printf '           then here: DINE_JOIN_TOKEN=<the dine-invite-... token> sh scripts/macos-verify.sh\n'
    printf '\nAll slices checked so far pass; join, then run this again.\n'
    exit 0
  fi
  "$dine" join "$DINE_JOIN_TOKEN" || fail "dine join"
  i=0
  until [ "$(machines | grep -c .)" -ge 2 ]; do
    i=$((i + 1))
    [ $i -lt 40 ] || fail "the fleet does not list this Mac with the other machines"
    sleep 3
  done
fi
"$dine" fleet
ok "the fleet lists $(machines | grep -c .) machines"
reached=
for m in $(machines); do
  if "$dine" --on "$m" ls >/dev/null 2>&1; then
    ok "reached $m through the fleet"
    reached=1
  else
    printf 'PROBLEM  could not reach %s through the fleet\n' "$m"
  fi
done
[ -n "$reached" ] || fail "no machine of the fleet answered"
printf '\nLast check, by hand: in the app, start an agent on this Mac with a credential\n'
printf '(pick this Mac as the machine); it should start and hold only a placeholder.\n'
printf 'Without credentials, from another machine instead:\n'
printf 'On a machine already in the fleet (the Mac is listed by its name in dine fleet):\n'
printf '  dine --on <this Mac'"'"'s name> new --no-creds --no-attach --agent "sh -c '"'"'uname -m; cat'"'"'"\n'

printf '\nAll slices built so far pass.\n'
