#!/usr/bin/env bash
# Build from the repository root on x86_64 Ubuntu/Debian.
set -euo pipefail
: "${MODEL_DIR:?Set MODEL_DIR to the uncompressed model directory}"
root=$PWD
version=$(awk -F'"' '/^version = /{print $2;exit}' Cargo.toml)
out="$root/Tachygrophos-$version-Linux-x86_64.AppImage"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
app=$work/AppDir
bin=$app/usr/bin
lib=$app/usr/lib
share=$app/usr/share
prefix=${GTK_PREFIX:-/usr}
system=/usr/lib/x86_64-linux-gnu
pixbuf=$system/gdk-pixbuf-2.0
mkdir -p "$bin/models" "$lib/loaders" "$share"/{icons,glib-2.0/schemas,licenses}
install -m755 packaging/AppRun "$app/"
install -m755 "${CARGO_TARGET_DIR:-target}/release/tinyasr-gui" "$pixbuf/gdk-pixbuf-query-loaders" "$bin/"
install -m644 "$MODEL_DIR"/{zh.tzf,silero_vad.onnx} "$bin/models/"
(cd "$bin/models"; sha256sum --strict -c "$root/packaging/models.sha256")
cp "$pixbuf"/2.10.0/loaders/*.so "$lib/loaders/"
if [[ ! -s $lib/loaders/libpixbufloader_svg.so && ! -s $lib/loaders/libpixbufloader-svg.so ]]; then
  echo "Missing GdkPixbuf SVG loader (install librsvg2-common)" >&2
  exit 1
fi
cp -a /usr/share/icons/Adwaita "$share/icons/"
# hicolor can contain unrelated applications on a developer's desktop.
mkdir -p "$share/icons/hicolor/scalable/apps"
cp /usr/share/icons/hicolor/index.theme "$share/icons/hicolor/"
id=io.github.JasonL111.Tachygrophos
cp packaging/tinyasr.svg "$app/$id.svg"
cp "$app/$id.svg" "$share/icons/hicolor/scalable/apps/"
ln -s "$id.svg" "$app/.DirIcon"
cat > "$app/$id.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Tachygrophos
Exec=tinyasr-gui %f
Icon=$id
Terminal=false
Categories=AudioVideo;Audio;
StartupWMClass=$id
DESKTOP
install -Dm644 "$app/$id.desktop" "$share/applications/$id.desktop"
cp "$prefix"/share/glib-2.0/schemas/org.gtk.gtk4.*.xml "$share/glib-2.0/schemas/"
glib-compile-schemas "$share/glib-2.0/schemas"
for locale in zh_CN zh_TW zh_HK; do
  for mo in "$prefix/share/locale/$locale/LC_MESSAGES"/{gtk40,libadwaita,glib20}.mo; do
    if [[ -f $mo ]]; then install -Dm644 "$mo" "$share/locale/$locale/LC_MESSAGES/${mo##*/}"; fi
  done
done
# Follow transitive dependencies, including the runtime-loaded PulseAudio
# and SVG modules. Leave glibc, graphics drivers and the dynamic loader to the host.
pulse=$system/libpulse-simple.so.0
cp -L "$pulse" "$lib/"
ldd "$bin/tinyasr-gui" "$bin/gdk-pixbuf-query-loaders" "$pulse" "$lib"/loaders/*.so >"$work/deps"
if grep 'not found' "$work/deps"; then exit 1; fi
awk '$2=="=>" && $3 ~ /^\// {print $1, $3}' "$work/deps" | sort -u |
while read -r name path; do
  case "$name" in
    libc.so.*|libm.so.*|libdl.so.*|librt.so.*|libpthread.so.*|libresolv.so.*|libutil.so.*|libGL*.so.*|libEGL*.so.*|libvulkan.so.*) continue ;;
  esac
  cp -L "$path" "$lib/$name"
done
# Vulkan's loader is a direct GTK dependency on some distributions.
if grep -q 'libvulkan.so.1 =>' "$work/deps"; then cp -L "$system/libvulkan.so.1" "$lib/"; fi
cp vendor/tinyasr/LICENSE "$share/licenses/TinyASR.txt"
cp README.md Cargo.lock "$share/"
dpkg-query -S "$system/*.so*" >"$work/owners" 2>/dev/null || true
awk -F'[:/]' 'NR==FNR {lib[$NF]=1;next} $NF in lib {print $1}' <(find "$lib" -type f) "$work/owners" |
sort -u | while read -r pkg; do
  if [[ -f /usr/share/doc/$pkg/copyright ]]; then cp -L "/usr/share/doc/$pkg/copyright" "$share/licenses/$pkg.txt"; fi
done
# Pin the static Type 2 runtime rather than tracking the moving continuous tag.
curl --retry 3 -fsSL https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64 -o "$work/runtime"
echo "2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d  $work/runtime" | sha256sum -c -
mksquashfs "$app" "$work/root.squashfs" -noappend -all-root -comp zstd -Xcompression-level 5 -b 1M -no-progress
cat "$work/runtime" "$work/root.squashfs" > "$out"
chmod +x "$out"
