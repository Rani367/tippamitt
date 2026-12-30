#!/bin/zsh
# usage: arm.sh LABEL PORT READY_PATH TEST... -- SERVER_COMMAND...   One model at a time; always stops what it started.
L=$1 PORT=$2 READY=$3; shift 3; T=(); while [[ $1 != -- ]]; do T+=("$1"); shift; done; shift
lsof -nP -tiTCP:$PORT -sTCP:LISTEN && { echo "port busy"; exit 1; }
pgrep -fi "^/Applications/Tippamitt.app/" >/dev/null && { echo "Tippamitt is running and holds a model of its own. Not starting a second one."; exit 1; }
"$@" > results/server-$L.log 2>&1 & S=$!; trap 'kill -INT $S 2>/dev/null; wait $S 2>/dev/null' EXIT
for i in {1..240}; do curl -sf -m 1 http://127.0.0.1:$PORT/$READY >/dev/null && break; kill -0 $S 2>/dev/null || { echo "$L: server exited"; tail -5 results/server-$L.log | cut -c1-400; exit 1; }; sleep 0.5; done
for t in $T; do eval "$t"; done; sysctl vm.swapusage | cut -c1-70
