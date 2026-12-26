#!/usr/bin/env bash
# .orrery/start.sh [builder|ideator|both|check]: checks the setup, keeps the computer awake and opens Claude Code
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
  echo "  3  Both: the ideator opens in a second window"
  read -r -p "1, 2 or 3: " n
  case "$n" in 1) loop=builder ;; 2) loop=ideator ;; 3) loop=both ;; esac
fi
[ "$loop" = check ] && { echo "Ready."; exit 0; }

if [ "$loop" = both ]; then
  case "$(uname -s)" in
    MINGW*|MSYS*|CYGWIN*) MSYS_NO_PATHCONV=1 cmd.exe /c start "Orrery ideator" "$(cygpath -w "$BASH")" -l "$PWD/.orrery/start.sh" ideator ;;
    Darwin) osascript -e "tell application \"Terminal\" to do script \"bash '$PWD/.orrery/start.sh' ideator\"" > /dev/null ;;
    *) false ;;
  esac || echo "Could not open a second window. Open one yourself and run: bash .orrery/start.sh ideator"
  loop=builder
fi
case "$loop" in builder|ideator) ;; *) echo "Choose builder, ideator, both or check"; exit 1 ;; esac

# You started this yourself, so the vision and workflow as they are now count as approved
node .orrery/step.mjs accept || exit 1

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
