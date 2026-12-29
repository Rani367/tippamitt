"""Fetch single recordings from two CC0 libraries, at pinned commits, and check each one.

    python3 -I fetch.py <samples folder> [picks.txt]

picks.txt holds one file per line: "VCSL <path>" or "VSCO-2-CE <path>".
Every file is checked against the hash that git itself keeps for it. Nothing is run or unpacked.
"""
import concurrent.futures as cf
import hashlib
import json
import pathlib
import sys
import urllib.parse
import urllib.request

COMMITS = {
    "VCSL": "7f9e4b50cf48d03092cbcb8091c77bc67cd81409",
    "VSCO-2-CE": "52ceb8232052f43e60090dbdccc6eff7d0252ac2",
}
LIMIT = 600_000_000  # bytes in all, everything ever fetched into the folder


def get(url):
    ask = urllib.request.Request(url, headers={"User-Agent": "fetch"})
    with urllib.request.urlopen(ask, timeout=120) as r:
        return r.read()


def index(root):
    """path -> (size, git hash), for both libraries."""
    out = {}
    for lib, commit in COMMITS.items():
        kept = root / f"{lib}.json"
        if not kept.exists():
            kept.write_bytes(get(f"https://api.github.com/repos/sgossner/{lib}/git/trees/{commit}?recursive=1"))
        for e in json.loads(kept.read_bytes())["tree"]:
            if e["type"] == "blob":
                out[lib, e["path"]] = (e["size"], e["sha"])
    return out


def main():
    root = pathlib.Path(sys.argv[1])
    picks = pathlib.Path(sys.argv[2]) if len(sys.argv) > 2 else pathlib.Path(__file__).with_name("picks.txt")
    root.mkdir(parents=True, exist_ok=True)
    known = index(root)
    want = [tuple(l.split(" ", 1)) for l in picks.read_text().splitlines() if l and not l.startswith("#")]
    want += [("VCSL", "LICENSE"), ("VSCO-2-CE", "LICENSE")]
    want = list(dict.fromkeys(want))
    for w in want:
        if w not in known:
            sys.exit(f"no such file: {w}")
    here = {p.relative_to(root).as_posix() for p in root.rglob("*") if p.is_file()}
    todo = [w for w in want if f"{w[0]}/{w[1]}" not in here]
    log = root / "fetched.txt"  # what was fetched, even if it is deleted later
    before = sum(int(l.split(" ", 1)[0]) for l in log.read_text().splitlines()) if log.exists() else 0
    new = sum(known[w][0] for w in todo)
    print(f"{len(want)} wanted, {len(todo)} to fetch, {new/1e6:.1f} MB now, {before/1e6:.1f} MB before")
    if before + new > LIMIT:
        sys.exit("over the limit")

    def one(w):
        lib, path = w
        size, sha = known[w]
        url = f"https://raw.githubusercontent.com/sgossner/{lib}/{COMMITS[lib]}/{urllib.parse.quote(path)}"
        data = get(url)
        if hashlib.sha1(b"blob %d\0" % len(data) + data).hexdigest() != sha:
            raise ValueError(f"wrong hash: {w}")
        to = root / lib / path
        to.parent.mkdir(parents=True, exist_ok=True)
        to.write_bytes(data)
        return size, f"{lib}/{path}"

    with cf.ThreadPoolExecutor(6) as pool, log.open("a") as f:
        for size, name in pool.map(one, todo):
            f.write(f"{size} {name}\n")
            f.flush()
    print("done")


main()
