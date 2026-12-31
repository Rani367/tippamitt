#!/bin/zsh
# All Rust tests of the workspace, the programs side by side. `cargo test` runs them one after the other, which takes 13 minutes.
# Some tests measure time: whatever fails on a busy Mac is run again alone before it counts, with cargo test -p CRATE --test NAME.
# usage: quick-tests.sh [PROGRAMS_AT_ONCE]   Names every failure, and ends with what ran. Logs are in target/quick-tests/.
cd "$(dirname "$0")/.." || exit 2
out="$PWD/target/quick-tests"; rm -rf "$out"; mkdir -p "$out"
cargo test --workspace --no-run --message-format=json 2>"$out/build.log" >"$out/build.json" || { grep -A8 '^error' "$out/build.log" | head -60; exit 1 }
exec python3 - "$out" "${1:-3}" <<'P'
import concurrent.futures as cf, json, os, re, subprocess, sys, time
out, at_once = sys.argv[1], int(sys.argv[2])
programs, paths = {}, []
for line in open(out + '/build.json'):
    d = json.loads(line)
    if d.get('reason') == 'build-script-executed': paths += [p.split('=', 1)[-1] for p in d.get('linked_paths', [])]
    if d.get('reason') == 'compiler-artifact' and d.get('executable') and d['profile']['test']: programs[d['executable']] = (os.path.dirname(d['manifest_path']), d['target']['name'])
libraries = ':'.join(dict.fromkeys(paths + [subprocess.check_output(['rustc', '--print', 'target-libdir'], text=True).strip()]))
def run(item):
    program, (folder, name) = item
    began, log = time.time(), f'{out}/{os.path.basename(folder)}-{name}-{abs(hash(program)) % 9999}.log'
    # As under cargo: tests look for their files from the folder of their crate.
    env = {**os.environ, 'CARGO_MANIFEST_DIR': folder, 'DYLD_FALLBACK_LIBRARY_PATH': libraries}
    with open(log, 'w') as f: code = subprocess.run([program], cwd=folder, env=env, stdout=f, stderr=subprocess.STDOUT).returncode
    text = open(log, errors='replace').read(); m = re.search(r'^test result: .*?(\d+) passed; (\d+) failed; (\d+) ignored', text, re.M)
    return os.path.basename(folder), name, code, m and tuple(map(int, m.groups())), re.findall(r'^test (.+) \.\.\. FAILED', text, re.M), time.time() - began, log
# The longest first, so that nothing long is left for the end.
LONG = ['suite', 'voice', 'features', 'checks']
order = sorted(programs.items(), key=lambda i: LONG.index(i[1][1]) if i[1][1] in LONG else len(LONG))
began = time.time()
with cf.ThreadPoolExecutor(at_once) as pool: done = list(pool.map(run, order))
# Some programs have a main of their own and only say that they are done.
bad = [d for d in done if d[2]]
for crate, name, code, _, failed, _, log in bad: print(f'FAILED {crate} {name}, exit {code}: {", ".join(failed) or "see the log"}  {log}')
ran = [d[3] for d in done if d[3]]
print(f'{len(done) - len(bad)} of {len(done)} programs are fine, after {time.time() - began:.0f} s: {sum(r[0] for r in ran)} passed, {sum(r[1] for r in ran)} failed, {sum(r[2] for r in ran)} ignored')
print('slowest:', ', '.join(f'{d[0]} {d[1]} {d[5]:.0f} s' for d in sorted(done, key=lambda d: -d[5])[:4]))
sys.exit(bool(bad) or not done)
P
