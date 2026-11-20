#!/usr/bin/env bash
# Builds dine-desktop and packs it as a .deb and an AppImage. Runs inside the
# builder sandbox (scripts/build-desktop.sh), as root, with /src the repo.
set -euo pipefail
cd /src/desktop
export CARGO_TARGET_DIR=/root/target
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
out=/src/target/desktop
work=/root/pkg
rm -rf "$work" "$out"
mkdir -p "$work" "$out"

cargo build -j2 --locked --release
bin=$CARGO_TARGET_DIR/release/dine-desktop

# Icons in the sizes desktops ask for, from the brand SVG.
icons=$work/icons
for s in 32 48 64 128 256 512; do
	mkdir -p "$icons/${s}x${s}/apps"
	rsvg-convert -w "$s" -h "$s" ../web/public/brand/app-icon-rounded.svg -o "$icons/${s}x${s}/apps/dine-desktop.png"
done
# 32 px is the mark hinted to whole pixels (web/public/brand/favicon-32.png), sharper than the scaled drawing.
cp ../web/public/brand/favicon-32.png "$icons/32x32/apps/dine-desktop.png"
mkdir -p "$icons/scalable/apps"
cp ../web/public/brand/app-icon-rounded.svg "$icons/scalable/apps/dine-desktop.svg"

# ---------- .deb ----------
deb=$work/deb
install -Dm755 "$bin" "$deb/usr/bin/dine-desktop"
install -Dm644 dine-desktop.desktop "$deb/usr/share/applications/dine-desktop.desktop"
mkdir -p "$deb/usr/share/icons"
cp -r "$icons" "$deb/usr/share/icons/hicolor"
install -Dm644 ../LICENSE "$deb/usr/share/doc/dine-desktop/copyright"
# Library dependencies with the versions this build needs, as dpkg works them out.
mkdir -p "$work/shlibs/debian"
printf 'Source: dine-desktop\n\nPackage: dine-desktop\nArchitecture: amd64\n' >"$work/shlibs/debian/control"
depends=$(cd "$work/shlibs" && dpkg-shlibdeps -O "$deb/usr/bin/dine-desktop" 2>/dev/null | sed -n 's/^shlibs:Depends=//p')
mkdir -p "$deb/DEBIAN"
cat >"$deb/DEBIAN/control" <<EOF
Package: dine-desktop
Version: $version
Architecture: amd64
Maintainer: dine <https://github.com/aktech/dinery>
Depends: $depends
Recommends: xdg-utils
Section: devel
Priority: optional
Homepage: https://github.com/aktech/dinery
Description: dine in a native window
 Your coding agents, in sandboxes on your own machines, listed and steered
 from one window. The dine web app, bundled; added on the machine with dine device add.
EOF
dpkg-deb --root-owner-group --build "$deb" "$out/dine-desktop_${version}_amd64.deb" >/dev/null

# ---------- AppImage ----------
# The AppImage carries WebKitGTK and GTK, so it runs where they are not
# installed. Left out, as AppImages do, are the libraries every desktop has
# and that must match its drivers: glibc, the C++ runtime, GL, X11, fonts.
app=$work/AppDir
lib=$app/usr/lib
mkdir -p "$app/usr/bin" "$lib"
install -m755 "$bin" "$app/usr/bin/dine-desktop"
arch=/usr/lib/x86_64-linux-gnu
webkit=$arch/webkit2gtk-4.1
mkdir -p "$app/usr/lib/x86_64-linux-gnu"
cp -r "$webkit" "$app/usr/lib/x86_64-linux-gnu/"
mkdir -p "$lib/gio/modules"
cp $arch/gio/modules/libgiognutls.so "$lib/gio/modules/"
exclude='^(ld-linux.*|libc|libm|libdl|libpthread|librt|libresolv|libutil|libanl|libnss_.*|libstdc\+\+|libgcc_s|libGL|libGLX|libGLdispatch|libEGL|libOpenGL|libgbm|libdrm|libX11|libX11-xcb|libxcb|libICE|libSM|libfontconfig|libfreetype|libharfbuzz|libfribidi|libthai|libexpat|libz|libasound|libjack|libusb-1\.0|libuuid|libcom_err|libgpg-error|libp11-kit)\.so'
deps() {
	ldd "$@" 2>/dev/null | awk '/=> \//{print $3}' | sort -u
}
for f in $(deps "$bin" "$webkit"/WebKit*Process "$webkit"/injected-bundle/*.so "$lib"/gio/modules/*.so); do
	name=$(basename "$f")
	[[ $name =~ $exclude ]] || cp -L "$f" "$lib/$name"
done
# WebKitGTK looks for its helper processes and injected bundle at fixed
# /usr paths. Making them relative ("/usr" -> "././", the same length) and
# starting from usr/ inside the AppImage points them at the bundled ones.
sed -i 's|/usr|././|g' "$lib"/libwebkit2gtk-4.1.so.0
install -m644 dine-desktop.desktop "$app/dine-desktop.desktop"
cp "$icons/256x256/apps/dine-desktop.png" "$app/dine-desktop.png"
ln -sf dine-desktop.png "$app/.DirIcon"
mkdir -p "$app/usr/share/icons"
cp -r "$icons" "$app/usr/share/icons/hicolor"
install -m755 AppRun "$app/AppRun"
# The AppImage runtime: the pinned upstream release, checked by its digest.
runtime=/root/runtime-x86_64
runtime_url=https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64
runtime_sha256=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d
[ -f "$runtime" ] || curl -fsSL -o "$runtime" "$runtime_url"
echo "$runtime_sha256  $runtime" | sha256sum -c --quiet
mksquashfs "$app" "$work/app.squashfs" -root-owned -noappend -comp zstd -quiet >/dev/null
cat "$runtime" "$work/app.squashfs" >"$out/dine-desktop-${version}-x86_64.AppImage"
chmod 755 "$out/dine-desktop-${version}-x86_64.AppImage"

chmod -R a+rX "$out"
ls -la "$out"
