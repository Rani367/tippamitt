#!/bin/sh
# Builds Tippamitt with its engines, signs it, and installs a development copy.
#
#   bundle/build.sh            into /Applications
#   bundle/build.sh --to DIR   into another folder
#   bundle/build.sh --build    builds and signs only
#
# With DEV=1 in front, the app understands --dev-screen and --dev-say, see src/agent/dev.rs. Never give such a build away.
#
# macOS remembers permissions by the signature. The certificate "Tippamitt Dev" is used if codesign may use its key
# without asking. Otherwise the signature is ad hoc and says "whatever is called app.tippamitt.mac", so permissions
# survive a rebuild, but another program with that name would get them, too. Neither is fit for giving to others.
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
app_dir="$(dirname "$here")"
root="$(cd "$app_dir/../.." && pwd)"
name="Tippamitt Dev"
id="app.tippamitt.mac"
to="/Applications"
case "${1:-}" in
  "") ;;
  --build) to="" ;;
  --to) to="${2:?--to needs a folder}" ;;
  *) echo "usage: build.sh [--build | --to DIR]" >&2; exit 2 ;;
esac
# This script changes folders, so a relative one has to be settled now.
if [ -n "$to" ]; then
  mkdir -p "$to"
  to="$(cd "$to" && pwd)"
fi
target="${CARGO_TARGET_DIR:-$root/target}"
case "$target" in /*) ;; *) target="$PWD/$target" ;; esac
export CARGO_TARGET_DIR="$target"
# The oldest macOS the app runs on, as in tauri.conf.json.
export MACOSX_DEPLOYMENT_TARGET=15.0

"$here/fetch.sh"
[ -d "$root/ui/node_modules" ] || npm --prefix "$root/ui" ci
npm --prefix "$root/ui" run build
cd "$app_dir"
cargo build --release -p engine --bin engine-guard
# Always made anew, because it takes two seconds and new music may have come.
cargo run --release -p sound --bin sound-pack -- "$root/assets/sound" "$here/vendor/sound"
CI=true "$root/ui/node_modules/.bin/tauri" build --bundles app --no-sign ${DEV:+--features dev}

app="$target/release/bundle/macos/Tippamitt.app"
contents="$app/Contents"
cp "$target/release/engine-guard" "$contents/MacOS/engine-guard"
for part in engines voice licences sound; do
  rm -rf "${contents:?}/Resources/${part:?}"
  ditto "$here/vendor/$part" "$contents/Resources/$part"
done

# Whether codesign may use the certificate's key without a question. Reads the access list only.
certificate_is_ready() {
  security find-identity -p codesigning | grep -q "\"$name\"" || return 1
  security dump-keychain -a 2>/dev/null | awk -v name="$name" '
    /^keychain: / { ours = 0; partitions = 0 }
    index($0, "\"" name "\"") { ours = 1 }
    /authorizations .*partition_id/ { partitions = ours; next }
    partitions && /description:/ { if ($0 ~ /(^|[ ,])apple:/) ready = 1; partitions = 0 }
    END { exit !ready }'
}
if certificate_is_ready; then
  echo "Signing with \"$name\""
  who="$name"
  requirement=""
else
  echo "Signing ad hoc. To use \"$name\" instead, let codesign use its key once:"
  echo "  security set-key-partition-list -S apple-tool:,apple: -s -l \"$name\" login.keychain"
  who="-"
  requirement="=designated => identifier \"$id\""
fi
sign() { codesign --force --timestamp=none --options runtime --sign "$who" "$@"; }

# From the inside out: libraries, then programs, then the app around them.
libraries="$(mktemp)"
programs="$(mktemp)"
trap 'rm -f "${libraries:?}" "${programs:?}"' EXIT
find "$contents/Resources/engines" -type f \( -name '*.so' -o -name '*.dylib' \) > "$libraries"
find "$contents/Resources/engines" -type f -perm +111 ! -name '*.so' ! -name '*.dylib' > "$programs"
while IFS= read -r file; do
  sign "$file" 2>/dev/null || { echo "cannot sign $file" >&2; exit 1; }
done < "$libraries"
while IFS= read -r file; do
  case "$(file -b "$file")" in
    # An engine loads its own libraries. With an ad hoc signature macOS cannot tell that they belong together.
    Mach-O*) sign --entitlements "$here/Engine.entitlements" "$file" 2>/dev/null || { echo "cannot sign $file" >&2; exit 1; } ;;
  esac
done < "$programs"
sign --identifier "$id.engine-guard" "$contents/MacOS/engine-guard"
if [ -n "$requirement" ]; then
  sign --identifier "$id" -r "$requirement" --entitlements "$app_dir/Entitlements.plist" "$app"
else
  sign --identifier "$id" --entitlements "$app_dir/Entitlements.plist" "$app"
fi
codesign --verify --deep --strict "$app"
echo "Built $app"

[ -n "$to" ] || exit 0
if pgrep -qf "^$to/Tippamitt.app/Contents/MacOS/tippamitt"; then
  echo "Tippamitt is running from $to. Quit it first." >&2
  exit 1
fi
# The new copy is complete before the old one goes.
new="$to/.Tippamitt.new.app"
rm -rf "${to:?}/.Tippamitt.new.app"
ditto "$app" "$new"
rm -rf "${to:?}/Tippamitt.app"
mv "$new" "$to/Tippamitt.app"
echo "Installed $to/Tippamitt.app"
