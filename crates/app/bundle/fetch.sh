#!/bin/sh
# Downloads the engines and the small voice models that ship inside the app, checks each one against sources.txt, and
# lays them out in vendor/ as they will be in Contents/Resources. Nothing is installed. Does nothing when all is there.
#
# FETCH_CACHE names a folder with files that were downloaded before. They are checked like any other.
set -eu
cd "$(dirname "$0")"
vendor="${PWD:?}/vendor"
cache="$vendor/cache"
mark="$vendor/complete"
wanted="$(cat sources.txt fetch.sh | shasum -a 256 | cut -d' ' -f1)"
[ "$(cat "$mark" 2>/dev/null)" = "$wanted" ] && exit 0
mkdir -p "$cache"
: > "$mark"

good() { [ -f "$1" ] && [ "$(shasum -a 256 "$1" | cut -d' ' -f1)" = "$2" ]; }

grep -v '^#' sources.txt | while read -r sum name url; do
  good "$cache/$name" "$sum" && continue
  if [ -n "${FETCH_CACHE:-}" ] && good "$FETCH_CACHE/$name" "$sum"; then
    cp "$FETCH_CACHE/$name" "$cache/$name"
    continue
  fi
  echo "Downloading $name"
  curl --fail --location --silent --show-error --proto '=https' --proto-redir '=https' --output "$cache/$name.part" "$url"
  good "$cache/$name.part" "$sum" || { echo "$name is not the file that was expected. It was left as $cache/$name.part" >&2; exit 1; }
  mv "$cache/$name.part" "$cache/$name"
done

for part in engines voice licences unpack; do
  rm -rf "${vendor:?}/${part:?}"
done
mkdir -p "$vendor/engines/llama" "$vendor/voice" "$vendor/licences" "$vendor/unpack"

# Splash is a folder with its own Python. The small program beside it starts it from wherever the app is.
tar -xzf "$cache/splash-1.9.3-arm64-macos26.tar.gz" -C "$vendor/unpack"
mv "$vendor/unpack/splash-1.9.3-arm64-macos26" "$vendor/engines/splash"
cat > "$vendor/engines/splash/splash" <<'START'
#!/bin/sh
here="$(cd "$(dirname "$0")" && pwd)"
# Writing into the app would break its signature.
export PYTHONDONTWRITEBYTECODE=1
exec "$here/python/bin/python3" -s -u "$here/install/launcher.py" "$@"
START
chmod 755 "$vendor/engines/splash/splash"
cp "$vendor/engines/splash/LICENSE" "$vendor/licences/splash-LICENSE.txt"
cp "$vendor/engines/splash/THIRD_PARTY_NOTICES" "$vendor/licences/splash-THIRD_PARTY_NOTICES.txt"

# Of llama.cpp only the server and the libraries that it loads.
tar -xzf "$cache/llama-b13368-bin-macos-arm64.tar.gz" -C "$vendor/unpack"
from="$vendor/unpack/llama-b13368"
take() {
  [ -e "$vendor/engines/llama/$1" ] && return 0
  cp -L "$from/$1" "$vendor/engines/llama/$1"
  for library in $(otool -L "$from/$1" | sed -n 's|^[[:space:]]*@rpath/\([^ ]*\).*|\1|p'); do
    take "$library"
  done
}
take llama-server
cp "$from/LICENSE" "$vendor/licences/llama.cpp-LICENSE.txt"

cp "$cache/silero-vad-v6.2-F32.gguf" "$cache/smart-turn-v3.2-Q8_0.gguf" "$vendor/voice/"
cp "$cache/silero-vad-LICENSE.txt" "$cache/silero-vad-NOTICE.txt" "$cache/smart-turn-LICENSE.txt" "$vendor/licences/"
rm -rf "${vendor:?}/unpack"
echo "$wanted" > "$mark"
