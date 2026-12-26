#!/usr/bin/env bash
# .orrery/start.sh [builder|ideator|check]: checks the setup, keeps the computer awake and opens Claude Code
# To run both loops, give each its own git worktree. They exchange ideas through main
cd "$(dirname "$0")/.."
case "$(uname -s) $(pwd)" in "Linux /mnt/"[a-z]/*)
  echo "This is WSL, not Windows. Open Git Bash in this folder and run it again."; exit 1 ;;
esac
bad=0; no() { echo "MISSING  $1"; bad=1; }
node -e 'const [a,b]=process.versions.node.split(".");process.exit(a>20||(a==20&&b>=11)?0:1)' 2> /dev/null || no "Node 20.11 or later"
command -v claude > /dev/null || no "Claude Code"
git rev-parse --git-dir > /dev/null 2>&1 || no "a git repository"
if [ ! -f product/vision.md ] || grep -q "WRITE YOUR" product/vision.md; then no "your vision, in product/vision.md"; fi
grep -q "guard.mjs" .claude/settings.json 2> /dev/null || no "the hooks, in .claude/settings.json"
gh auth status > /dev/null 2>&1 || echo "NOTE     gh is not signed in, so the loop cannot read GitHub issues"
[ -z "$(git status --porcelain 2> /dev/null)" ] || echo "NOTE     you have uncommitted changes"
git rev-parse -q --verify HEAD > /dev/null 2>&1 || no "a first commit"
[ $bad = 0 ] || exit 1
loop="${1:-}"
if [ -z "$loop" ]; then
  echo "What do you want to run?"
  echo "  1  Builder: takes ideas from the bucket and builds them"
  echo "  2  Ideator: looks for new ideas"
  echo "To run both, start each one in its own git worktree."
  read -r -p "1 or 2: " n
  case "$n" in 1) loop=builder ;; 2) loop=ideator ;; esac
fi
[ "$loop" = check ] && { echo "Ready."; exit 0; }

case "$loop" in builder|ideator) ;; *) echo "Choose builder, ideator or check"; exit 1 ;; esac

# You started this yourself, so the vision and workflow as they are now count as approved
node .orrery/step.mjs accept || exit 1

# Nothing started from here can push, not even a script the guard cannot read. Fetching still works,
# and sync.mjs alone may send the ideator's own files to main.
n=${GIT_CONFIG_COUNT:-0}
for from in https:// ssh:// git@; do
  export "GIT_CONFIG_KEY_$n=url.https://the-loops-never-push.invalid/.pushInsteadOf" "GIT_CONFIG_VALUE_$n=$from"
  n=$((n + 1))
done
export GIT_CONFIG_COUNT=$n

# Keep the computer awake for as long as this script runs. The screen may still turn off.
case "$(uname -s)" in
  Darwin) caffeinate -i -w $$ & ;;
  Linux) command -v systemd-inhibit > /dev/null && systemd-inhibit --what=sleep --who=Orrery --why="Loop running" tail --pid=$$ -f /dev/null & ;;
  MINGW*|MSYS*|CYGWIN*)
    # Tells Windows every minute that the computer is in use. Ends by itself when Claude Code is gone.
    ps='$t = Add-Type -Name P -Namespace W -PassThru -MemberDefinition "[DllImport(`"kernel32.dll`")] public static extern uint SetThreadExecutionState(uint f);"
do { [void]$t::SetThreadExecutionState([uint32]1); Start-Sleep 50 } while (Get-Process claude, node -ErrorAction SilentlyContinue)'
    powershell.exe -NoProfile -EncodedCommand "$(PS="$ps" node -p 'Buffer.from(process.env.PS, "utf16le").toString("base64")')" > /dev/null 2>&1 & ;;
esac
awake=$!
trap 'kill $awake 2> /dev/null' EXIT

# If Claude Code crashes, open it again. The loop continues from its last step.
# The first part stops Git Bash from turning /orrery-... into a Windows path.
until MSYS_NO_PATHCONV=1 claude --permission-mode auto "/orrery-$loop"; do
  echo "Claude Code stopped unexpectedly. Restarting in 10 seconds. Press Ctrl+C to quit."
  sleep 10 || exit
done
