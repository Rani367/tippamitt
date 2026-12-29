#!/bin/sh
# Step 0 of PLAN.md. Run it from the root of the project, when nobody else is changing contract, policy, harness, control
# or evals. It stops at the first place that no longer looks as expected, and then that place is done by hand.
set -e
here="$(cd "$(dirname "$0")" && pwd)"
mkdir -p assets/words
for l in de es fr he ja; do [ -f "assets/words/$l.json" ] || echo '{}' > "assets/words/$l.json"; done
cp "$here"/contract-src/*.rs crates/contract/src/
cd crates
python3 "$here/merge_policy.py" "$here/../voice"
cp "$here"/policy-tests/* policy/tests/
python3 "$here/merge_harness.py"
cp "$here"/harness-modules/*.rs harness/src/
python3 "$here/merge_rest.py"
cd ..
cargo fmt
