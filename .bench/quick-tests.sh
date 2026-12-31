#!/bin/zsh
# All tests of the workspace, the programs side by side. `cargo test` runs them one after the other, which takes 13 minutes.
# usage: quick-tests.sh [JOBS]   Prints every failure and one line at the end. Logs are in target/quick-tests/.
cd "$(dirname "$0")/.." || exit 2
out=target/quick-tests; rm -rf "$out"; mkdir -p "$out"
cargo test --workspace --no-run --message-format=json 2>"$out/build.log" >"$out/build.json" || { tail -40 "$out/build.log"; exit 1 }
python3 - "$out" <<'P'
import json,sys,os
out=sys.argv[1]
with open(out+'/list','w') as f:
    for l in open(out+'/build.json'):
        d=json.loads(l)
        if d.get('reason')=='compiler-artifact' and d.get('executable') and d['profile']['test']:
            f.write(f"{os.path.dirname(d['manifest_path'])}\t{d['executable']}\t{d['target']['name']}\n")
P
# Tests look for their files from the folder of their crate, as under cargo.
xargs -P "${1:-3}" -I{} sh -c 'IFS="	"; set -- $1; cd "$1" && CARGO_MANIFEST_DIR="$1" "$2" > "'"$PWD/$out"'/$(basename "$2").log" 2>&1 || echo "FAILED $3 ($(basename "$2").log)"' _ {} < "$out/list" | tee "$out/failed"
grep -hE '^test .* FAILED' "$out"/*.log
print "$(wc -l < "$out/list" | tr -d ' ') programs, $(cat "$out"/*.log | awk '/^test result/ {p+=$4; f+=$6} END {print p" passed, "f" failed"}')"
[ ! -s "$out/failed" ]
