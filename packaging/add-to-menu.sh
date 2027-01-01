#!/bin/sh
set -eu
cd "$(dirname "$0")"
app=$(pwd -P)
data=${XDG_DATA_HOME:-"$HOME/.local/share"}
id=io.github.tinyasr.Gui
test -x ./tinyasr-gui || { echo "请在解压后的程序目录运行此脚本。"; exit 1; }
mkdir -p "$data/applications" "$data/icons/hicolor/scalable/apps"
install -m644 tinyasr.svg "$data/icons/hicolor/scalable/apps/$id.svg"
escaped=$(printf '%s' "$app" | sed 's/[%]/%%/g;s/["$`\\]/\\\\&/g')
cat > "$data/applications/$id.desktop" <<END
[Desktop Entry]
Type=Application
Name=TinyASR
Comment=Offline dictation and audio transcription
Comment[zh_CN]=离线听写和音频转写
Exec="$escaped/tinyasr-gui" %f
Icon=$id
Terminal=false
Categories=AudioVideo;Audio;
StartupNotify=false
END
