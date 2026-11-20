#!/bin/sh
# The shell macOS runs as /bin/sh (GNU bash 3.2.57), prebuilt: taken from
# Docker's official bash:3.2.57 image (GNU's source with its 57 patches,
# built on Alpine), not compiled here. Two layers of the image are
# downloaded by digest and checked against it: the bash layer (bash and the
# ncurses it links) and the Alpine base (musl's loader). Prints a folder
# holding `sh`, which starts that bash in POSIX mode as macOS does.
# Usage: scripts/macos-sh.sh <cache dir>
#
# Pinned from https://hub.docker.com/_/bash, tag 3.2.57, linux/amd64:
# image index sha256:c96e207d53f6a1cd1758e53319fb534940b0715547f0db50b498e36db743015a
# manifest    sha256:c23252a99b7e8b9d2bac92e79fde3baaf4eb06cf93427a11f3d95acbf4ff2525
set -eu
BASE_LAYER=916b0eb93fdee80c2fba4dbe91e5d1bec47c7d8424a3a15ad7f7526b3032a30b
BASH_LAYER=f260509879ac237430bf85291845991d823e31da465a6b4c1e3d04977e903933
dir=${1:?usage: scripts/macos-sh.sh <cache dir>}
mkdir -p "$dir"
dir=$(cd "$dir" && pwd -P)
ok() { [ -x "$dir/bin/sh" ] && "$dir/bin/sh" -c 'echo "$BASH_VERSION"' 2>/dev/null | grep -qx '3.2.57(.*)-release'; }
if ok; then
  echo "$dir/bin"
  exit 0
fi
[ "$(uname -sm)" = "Linux x86_64" ] || { echo "macos-sh: the prebuilt is for x86_64 Linux" >&2; exit 1; }
for c in curl sha256sum tar python3; do
  command -v $c >/dev/null || { echo "macos-sh: this needs $c" >&2; exit 1; }
done

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
token=$(curl -fsSL --retry 3 "https://auth.docker.io/token?service=registry.docker.io&scope=repository:library/bash:pull" |
  python3 -I -c 'import json, sys; print(json.load(sys.stdin)["token"])')
layer() { # digest
  curl -fsSL --retry 3 -H "Authorization: Bearer $token" -o "$work/$1.tgz" \
    "https://registry-1.docker.io/v2/library/bash/blobs/sha256:$1"
  echo "$1  $work/$1.tgz" | sha256sum -c --quiet - || { echo "macos-sh: layer $1 does not match its digest" >&2; exit 1; }
}
layer "$BASE_LAYER"
layer "$BASH_LAYER"
mkdir -p "$work/x"
tar -xzf "$work/$BASE_LAYER.tgz" -C "$work/x" lib/ld-musl-x86_64.so.1
tar -xzf "$work/$BASH_LAYER.tgz" -C "$work/x" usr/local/bin/bash usr/lib/libncursesw.so.6.6

rm -rf "$dir/bin" "$dir/lib"
mkdir -p "$dir/bin" "$dir/lib"
cp "$work/x/lib/ld-musl-x86_64.so.1" "$work/x/usr/lib/libncursesw.so.6.6" "$dir/lib/"
ln -s libncursesw.so.6.6 "$dir/lib/libncursesw.so.6"
ln -s ld-musl-x86_64.so.1 "$dir/lib/libc.musl-x86_64.so.1"
cp "$work/x/usr/local/bin/bash" "$dir/lib/bash"
# musl's loader runs it with this folder's libraries and argv[0] "sh", the
# name that puts bash in POSIX mode, as macOS's /bin/sh is.
cat > "$dir/bin/sh" <<EOF
#!/bin/sh
exec "$dir/lib/ld-musl-x86_64.so.1" --library-path "$dir/lib" --argv0 sh "$dir/lib/bash" "\$@"
EOF
chmod +x "$dir/bin/sh"
ok || { echo "macos-sh: the prebuilt bash does not start as bash 3.2.57" >&2; exit 1; }
echo "$dir/bin"
