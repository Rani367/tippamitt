#!/bin/sh
# Builds Tippamitt with its engines and signs it. Then it installs a development copy, or makes a disk image for others.
#
#   bundle/build.sh                 into /Applications
#   bundle/build.sh --to DIR        into another folder
#   bundle/build.sh --build         builds and signs only
#   bundle/build.sh --release DIR   a disk image that anybody can open. Installs nothing
#   bundle/build.sh --rehearse DIR  the same without Apple: signed as at home, and only good for looking at
#
# With DEV=1 in front, the app understands --dev-screen and --dev-say, see src/agent/dev.rs. Never give such a build away.
#
# macOS remembers permissions by the signature. The certificate "Tippamitt Dev" is used if codesign may use its key
# without asking. Otherwise the signature is ad hoc and says "whatever is called app.tippamitt.mac", so permissions
# survive a rebuild, but another program with that name would get them, too. Neither is fit for giving to others.
#
# --release needs a membership in Apple's developer program, and two names from it:
#   SIGN_IDENTITY    the certificate, such as "Developer ID Application: Name (TEAMID)"
#   NOTARY_PROFILE   what `xcrun notarytool store-credentials NAME` has put into the keychain
# Its signature is another one, so whoever had a development copy gives the permissions once more. Finder arranges the
# window of the image, and macOS asks once whether it may be told to. With CI=1 the window stays as it is.
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
app_dir="$(dirname "$here")"
root="$(cd "$app_dir/../.." && pwd)"
name="Tippamitt Dev"
id="app.tippamitt.mac"
to="/Applications"
mode="install"
case "${1:-}" in
  "") ;;
  --build) mode="build"; to="" ;;
  --to) to="${2:?--to needs a folder}" ;;
  --release | --rehearse) mode="${1#--}"; to="${2:?$1 needs a folder}" ;;
  *) echo "usage: build.sh [--build | --to DIR | --release DIR | --rehearse DIR]" >&2; exit 2 ;;
esac
stop() { echo "$1" >&2; exit 1; }
case "$mode" in release | rehearse) for_others=1 ;; *) for_others="" ;; esac
dev=""
[ "${DEV:-}" != 1 ] || dev="--features dev"

if [ -n "$for_others" ] && [ -n "$dev" ]; then
  stop "A developer build takes orders from the command line and is never given away. Leave DEV out."
fi
if [ "$mode" = release ]; then
  case "${SIGN_IDENTITY:-}" in
    "Developer ID Application: "*) ;;
    *) stop "A copy for others needs a Developer ID certificate from Apple. Put its name into SIGN_IDENTITY. To try everything else without one, use --rehearse." ;;
  esac
  security find-identity -v -p codesigning | grep -qF "\"$SIGN_IDENTITY\"" || stop "The certificate \"$SIGN_IDENTITY\" is not in the keychain, or no longer valid."
  [ -n "${NOTARY_PROFILE:-}" ] || stop "Apple has to check a copy for others. Run \"xcrun notarytool store-credentials NAME\" once and put NAME into NOTARY_PROFILE."
fi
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
if [ -n "$for_others" ]; then
  # Or the program names the folders of whoever built it. The last one that fits counts.
  export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HOME=/build --remap-path-prefix=$root=/tippamitt"
  export CFLAGS="${CFLAGS:-} -ffile-prefix-map=$HOME=/build"
  export CXXFLAGS="${CXXFLAGS:-} -ffile-prefix-map=$HOME=/build"
fi

"$here/fetch.sh"
# Also when the list of packages is newer than the packages.
if [ -n "$for_others" ] || ! [ "$root/ui/node_modules/.package-lock.json" -nt "$root/ui/package-lock.json" ]; then
  npm --prefix "$root/ui" ci
fi
node "$here/notices.mjs" "$here/vendor/licences"
npm --prefix "$root/ui" run build
cd "$app_dir"
cargo build --release -p engine --bin engine-guard
# Always made anew, because it takes two seconds and new music may have come.
cargo run --release -p sound --bin sound-pack -- "$root/assets/sound" "$here/vendor/sound"
# shellcheck disable=SC2086 # Nothing, or two words.
CI=true "$root/ui/node_modules/.bin/tauri" build --bundles app --no-sign $dev

app="$target/release/bundle/macos/Tippamitt.app"
contents="$app/Contents"
cp "$target/release/engine-guard" "$contents/MacOS/engine-guard"
for part in engines voice licences sound; do
  rm -rf "${contents:?}/Resources/${part:?}"
  ditto "$here/vendor/$part" "$contents/Resources/$part"
done
if [ -n "$for_others" ]; then
  for program in tippamitt engine-guard; do
    ! strings -a "$contents/MacOS/$program" | grep -F -m 3 "$HOME/" >&2 || stop "$program names the folders of this Mac, see above."
  done
fi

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
stamp="--timestamp=none"
if [ "$mode" = release ]; then
  who="$SIGN_IDENTITY"
  requirement=""
  stamp="--timestamp"
elif certificate_is_ready; then
  echo "Signing with \"$name\""
  who="$name"
  requirement=""
else
  echo "Signing ad hoc. To use \"$name\" instead, let codesign use its key once:"
  echo "  security set-key-partition-list -S apple-tool:,apple: -s -l \"$name\" login.keychain"
  who="-"
  requirement="=designated => identifier \"$id\""
fi
sign() { codesign --force "$stamp" --options runtime --sign "$who" "$@"; }

# From the inside out: libraries, then programs, then the app around them.
work="$(mktemp -d)"
trap 'rm -rf "${work:?}"' EXIT
libraries="$work/libraries"
programs="$work/programs"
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
[ -z "$dev" ] || echo "This is a DEVELOPER build. Never give it away."

[ "$mode" != build ] || exit 0

# Everything that bundle/build.sh adds to what Tauri makes, in the app inside this image.
look_into() {
  mkdir "$work/image"
  hdiutil attach -quiet -nobrowse -readonly -mountpoint "$work/image" "$1"
  missing=""
  for part in MacOS/engine-guard Resources/engines/splash/splash Resources/engines/llama/llama-server Resources/voice Resources/sound Resources/licences/THIRD-PARTY-NOTICES.txt; do
    [ -e "$work/image/Tippamitt.app/Contents/$part" ] || missing="$missing $part"
  done
  codesign --verify --deep --strict "$work/image/Tippamitt.app" || missing="$missing a-valid-signature"
  hdiutil detach -quiet "$work/image"
  [ -z "$missing" ] || stop "The app in $1 lacks$missing."
}

# Finder keeps the picture and the places in the image itself. The sizes are those of dmg/background.svg.
arrange() {
  osascript - "$1" <<'FINDER'
on run argv
  tell application "Finder"
    tell disk (item 1 of argv)
      open
      set current view of container window to icon view
      set toolbar visible of container window to false
      set statusbar visible of container window to false
      set the bounds of container window to {200, 120, 860, 568}
      set choices to the icon view options of container window
      set arrangement of choices to not arranged
      set icon size of choices to 128
      set background picture of choices to file ".background:background.png"
      set position of item "Tippamitt.app" of container window to {180, 220}
      set position of item "Applications" of container window to {480, 220}
      update without registering applications
      delay 2
      close
    end tell
  end tell
end run
FINDER
}

# Apple looks at it, which takes some minutes, and gives a ticket that is fastened to the file. Then it opens offline, too.
notarise() {
  what="$1"
  sent="$what"
  if [ -d "$what" ]; then
    sent="$work/app.zip"
    ditto -c -k --keepParent "$what" "$sent"
  fi
  xcrun notarytool submit "$sent" --keychain-profile "$NOTARY_PROFILE" --wait
  xcrun stapler staple "$what" || stop "Apple did not accept $what. \"xcrun notarytool log\" with the id above says why."
  xcrun stapler validate "$what"
}

if [ -n "$for_others" ]; then
  # The app gets a ticket of its own, because the one of the image does not go with it into the Applications folder.
  if [ "$mode" = release ]; then
    notarise "$app"
    spctl --assess --verbose=2 --type execute "$app"
  fi
  version="$(plutil -extract CFBundleShortVersionString raw "$contents/Info.plist")"
  image="$to/Tippamitt-$version.dmg"
  [ "$mode" = release ] || image="$to/Tippamitt-$version-rehearsal.dmg"
  inside="$target/release/bundle/image"
  rm -rf "${inside:?}" "${image:?}"
  mkdir -p "$inside/.background"
  cp -Rc "$app" "$inside/"
  ln -s /Applications "$inside/Applications"
  cp "$app_dir/dmg/background.png" "$inside/.background/"
  hdiutil create -quiet -volname Tippamitt -fs HFS+ -format UDRW -srcfolder "$inside" "$work/draft.dmg"
  rm -rf "${inside:?}"
  if [ -z "${CI:-}" ]; then
    disk="$(hdiutil attach -noautoopen "$work/draft.dmg" | sed -n 's|.*\(/Volumes/.*\)$|\1|p')"
    arrange "$(basename "$disk")" || echo "Finder did not arrange the window of the image. It works all the same." >&2
    hdiutil detach -quiet "$disk" || { sleep 5; hdiutil detach -quiet "$disk"; }
  fi
  hdiutil convert -quiet "$work/draft.dmg" -format ULFO -o "$image"
  if [ "$mode" = release ]; then
    codesign --force --timestamp --sign "$who" "$image"
    notarise "$image"
    spctl --assess --verbose=2 --type open --context context:primary-signature "$image"
  fi
  look_into "$image"
  echo "Made $image"
  [ "$mode" = release ] || echo "This is a REHEARSAL. macOS refuses to open it on any other Mac."
  exit 0
fi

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
