#!/bin/sh
if [ "$1" = auth ]; then
  [ -z "$ASKER_SILENT" ] || sleep 120
  [ -z "$ASKER_SIGNED_OUT" ]
  exit
fi
if [ -n "$ASKER_SEEN" ]; then
  printf '%s\n' "$*" >"$ASKER_SEEN/args"
  pwd >"$ASKER_SEEN/cwd"
  env >"$ASKER_SEEN/env"
  cat >"$ASKER_SEEN/stdin"
else
  cat >/dev/null
fi
said='"result":"Moves refunds to the new queue","is_error":false'
used='"usage":{"input_tokens":120,"output_tokens":14,"cache_read_input_tokens":30,"cache_creation_input_tokens":6},"modelUsage":{"asker-small-1":{}}'
case "$ASKER_MODE" in
  slow)
    if [ -n "$ASKER_SEEN" ]; then
      sh -c 'echo $$ >"$2/child"; exec sleep "$1"' sh "${ASKER_SLOW:-120}" "$ASKER_SEEN"
    else
      sleep "${ASKER_SLOW:-120}"
    fi
    ;;
  error)
    echo 'asker: the plan is used up' >&2
    echo '{"result":"The plan is used up","is_error":true}'
    exit 0
    ;;
  garbage)
    echo 'Welcome to Asker 2.0'
    exit 0
    ;;
  big)
    head -c 1200000 /dev/zero | tr '\0' x
    exit 0
    ;;
  cost)
    said="$said,\"total_cost_usd\":0.0021"
    ;;
esac
echo "{$said,$used}"
