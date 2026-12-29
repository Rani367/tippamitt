#!/bin/zsh -f
# Watches the first real run: processes, memory, network connections and the app's own logs. Reads only.
D="$HOME/Library/Application Support/app.tippamitt.mac"
for i in {1..${1:-1}}; do
  echo "== $(date +%H:%M:%S)"
  pgrep -lf '/Applications/Tippamitt.app|app.tippamitt.mac' | sed -E 's#(/Applications/Tippamitt.app)[^ ]*/#\1…/#' | cut -c1-130
  for p in $(pgrep -f '/Applications/Tippamitt.app'); do lsof -nP -i -a -p $p 2>/dev/null | tail -n +2 | awk '{print "   net:",$1,$8,$9,$10}'; done
  sysctl -n vm.swapusage | cut -c1-60
  sleep ${2:-0}
done
echo "-- recent files"; find "$D" -type f -not -path '*/models/*' -mmin -30 2>/dev/null | head -20
