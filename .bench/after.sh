#!/bin/zsh
# usage: after.sh LABEL   After a change to how Tip thinks: all Rust tests, and then the practice exams with the real model. 20 minutes. Needs the app closed.
cd "$(dirname "$0")/.."; ./.bench/quick-tests.sh 4; echo "rust exit $?"
cd .bench; E="$PWD/../target/debug/evals"; R="--tcp 127.0.0.1:48911 --model local/agent --out results/exam"
TEST="$E run --label $1-export --tasks features/after-export --repeat 4 $R; $E run --label $1-usual $R; $E run --label $1-careful --tasks careful $R; $E run --label $1-features --tasks features $R" ./cache.sh $1 22016M --cached-states exact 2>&1 | grep -vE "^ok "
echo "exam exit $?"
