# Tachygrophos 0.4 · Linux / Windows x86_64

基于 TinyASR 的离线中文转写工具。Linux 和 Windows 共用 Rust、GTK 4 和 Libadwaita。支持中文简体、繁体，音频在本机处理。模型只在任务中加载。程序不保存录音。默认在本机明文保存未导出的文字，以供异常退出后恢复。敏感听写可用 `./tinyasr-gui --no-recovery` 启动。

## 在 Windows 上使用

将 Windows x64 ZIP 完整解压到自己的目录，打开 `Tachygrophos\bin\Tachygrophos.exe`。请保留相邻 DLL、models 和上级目录的 lib、share、etc。包内含 GTK、Libadwaita 和两个模型，无需另装 MSYS2。使用系统中文字体，如果缺失请安装简体中文补充字体。Windows N 版本需要 Media Feature Pack。

两端使用同一套 GTK 窗口、图标、导航、文本编辑器和快捷键。Windows 用 WASAPI 采集默认麦克风，需在系统隐私设置里允许桌面应用使用麦克风。WMA、MP4 和裸 AAC 使用 Media Foundation 解码。其他支持格式使用共享解码器。

Windows 模型位置依次为 MODEL_DIR、程序旁的 models、`%LOCALAPPDATA%\Tachygrophos\models`。恢复副本保存在 `%LOCALAPPDATA%\Tachygrophos\state`，以明文存储。可加 `--no-recovery` 关闭。导出的 TXT 使用目标目录的 Windows 权限，请选择仅自己能访问的目录。

### Windows 开发者构建

在 MSYS2 UCRT64 终端安装 UCRT64 版 Rust、GCC、pkgconf、gtk4、libadwaita、librsvg、adwaita-icon-theme、Python 和 binutils。使用支持 Fontconfig 的 Pango。构建时需要 glib-compile-resources。将 MODEL_DIR 设为解压后的模型目录后执行

```sh
cargo build --release --locked
gdk-pixbuf-query-loaders.exe > loaders.cache
python packaging/package-windows.py --prefix "$(cygpath -m /ucrt64)" \
  --exe target/release/tinyasr-gui.exe --cache loaders.cache --models "$MODEL_DIR"
```

打包脚本依照 PE 导入表收集动态库、复制运行资源并校验两个模型。第三方许可见包内 share/licenses。GTK 等运行库使用 MSYS2 UCRT64 二进制包，构建配方见 https://github.com/msys2/MINGW-packages 。

## 在 openSUSE 上使用

需要 GTK 4.12+ 和 Libadwaita 1.5+。预编译包已包含两个模型，GTK 和 Libadwaita 使用系统共享库。在较新的 openSUSE 上可用以下命令安装运行依赖并启动程序。

```sh
sudo zypper install libgtk-4-1 libadwaita-1-0 libpulse0 curl
```

在下载目录中运行

```sh
tar -xzf Tachygrophos-0.4-Linux-x86_64.tar.gz
cd Tachygrophos
./tinyasr-gui
```

可选运行 ./add-to-menu.sh 添加当前用户的应用菜单入口，不需要 root。若移动解压目录，请重新运行此脚本。删除入口时，移除 ~/.local/share/applications/io.github.JasonL111.Tachygrophos.desktop 和 ~/.local/share/icons/hicolor/scalable/apps/io.github.JasonL111.Tachygrophos.svg 即可。若设置了 XDG_DATA_HOME，路径以该目录为准。

- 窗口较宽时从标题栏切换听写和音频文件，窄窗口使用底部导航。Ctrl+1 和 Ctrl+2 切换页面，F10 打开主菜单，可查看模型位置、隐私说明和键盘快捷键。
- 听写时，点击“开始听写”或按 Ctrl+R，等到“正在听写”和红色电平表出现后再说话。带下划线的部分是临时文字，停顿时模型会修订。再次按 Ctrl+R 或点击“停止听写”结束。使用系统默认麦克风，无全局按键监听。
- 导入时，选择“音频文件”或按 Ctrl+O，也可以拖入单个本地文件。支持 PCM WAV、MP3、FLAC、AAC 编码 M4A 和 Ogg Vorbis。格式取决于内部编码。不包含 Opus 解码。也可用 ./tinyasr-gui /path/to/audio.mp3 打开。
- 两页各保留一份结果。转写结束后可以编辑，用 Ctrl+Shift+C 复制全文或用 Ctrl+S 导出 UTF-8 TXT。取消文件任务时已显示的部分结果可保留。请核对数字和人名。
- 预编译包面向现代 x86_64 Linux 桌面，需 X11 或 Wayland 和中文字体（如 Noto Sans CJK）。默认输入由 PulseAudio 或 PipeWire 的 PulseAudio 兼容服务提供，需 libpulse-simple.so.0。无需 FFmpeg。未在 openSUSE 实机验证。若需排查字体，可运行 fc-match 'sans-serif:lang=zh-cn:charset=4e2d'。若二进制与本机系统库不兼容，请在满足上述版本要求的环境本地编译。

## 录音和异常恢复

点击听写后先打开麦克风，独立线程以 20 毫秒为单位采集音频，后台加载模型。系统打开设备前的声音无法获取。内存队列最多容纳约 30 秒的待处理音频，识别跟不上且队列已满时会停止采集并提示。点击停止后，按 PulseAudio 报告的延迟补读剩余音频（上限两秒），处理完队列再定稿。设备无法报告延迟或延迟超过上限时会提示。

听写和文件转写使用 GTK 文本缓冲区。临时句修订时只更新末尾，模型要求整体修订时才重写已确认的文字。转写过程中可以向上滚动查看和选择全文，回到底部后自动跟随新文字。任务结束后可编辑全文。

听写和文件转写各有一份恢复文件。默认目录为 `~/.local/state/tachygrophos/`，设置了绝对路径 XDG_STATE_HOME 时使用其下的 tachygrophos 目录。文件只允许当前用户读写，文字以未加密形式存储。崩溃重启会恢复到最近一次完整写入的文字，最后一句可能还在修订。原始声音、尚未识别的部分和任务进度不会恢复。恢复针对进程异常退出，不保证断电恢复。

### 隐私与清理

- 用 `./tinyasr-gui --no-recovery [音频路径]` 启动时，本窗口跳过草稿读取、自动保存和清理。已有草稿仍保留，正常启动后可恢复。复制全文会把临时句一起交给系统剪贴板，剪贴板管理器可能保存副本。
- Linux 新建与覆盖 TXT 时均使用同目录私有临时文件，完整写入后替换目标。支持 Unix 权限的文件系统上，导出文件为 0600。覆盖会替换原有权限。如果共享，请只给需要的接收者授权。
- 导出后程序尝试清理对应页的恢复副本。若提示 TXT 已保存但副本未清除，按界面路径检查权限后点击“重试清理”。未清除的文件可能会在重启后重新出现。关闭并丢弃时，两页分别清理。读取失败的旧草稿受保护，不会被自动覆盖或删除，请检查提示路径。另一个窗口无法取得锁时，该窗口不读写草稿。
- 应用删除文件无法清除系统快照、备份或外部剪贴板历史。

## Linux 源代码与测试

需要 Rust stable、C 链接器、pkg-config、GTK 4 和 Libadwaita 开发包，以及 GLib 的 glib-compile-resources。openSUSE 安装构建依赖后，从仓库根目录执行

```sh
sudo zypper install gcc 'pkgconfig(gtk4) >= 4.12' 'pkgconfig(libadwaita-1) >= 1.5' glib2-devel curl
pkg-config --modversion gtk4 libadwaita-1
cargo build --release --locked
./target/release/tinyasr-gui
```

编译不下载语音模型。第一次运行时若缺少模型，点击“下载并安装”。此操作通过系统 curl 从 Hugging Face 下载约 37.4 MiB，解压后校验 SHA-256。安装位置默认为 `~/.local/share/tachygrophos/models/`，设置 XDG_DATA_HOME 时改用其下的 `tachygrophos/models/`。模型可跨构建复用。仅下载模型时需要联网，识别在本机完成。

离线安装时，将解压后的 `zh.tzf` 和 `silero_vad.onnx` 放在同一目录，点击“重新检测”。程序按顺序查找包含这两个文件的目录，依次为启动时传入的 `MODEL_DIR`、可执行文件旁的 `models/` 和用户数据目录。若已有模型，可运行 `MODEL_DIR=/path/to/models ./target/release/tinyasr-gui`。文件版本不匹配时拒绝加载，请更换对应模型。

Android 尚未接入。

默认回归测试运行 `cargo test --locked`。发布前分别在 `umask 0022` 和 `umask 0077` 下运行，检查恢复失败、私有导出和模型拒绝用例。另用 `cargo audit` 检查锁定依赖的安全公告。

完整测试还包括 GTK 文本缓冲区测试，需要可用的图形会话（也可使用 Xvfb）。语音测试使用合成普通话，不要提供真实会议或个人录音。设置 MODEL_DIR 指向解压模型目录，TEST_AUDIO 指向合成 WAV，TEST_PCM 指向对应的 16 kHz 单声道有符号 16 位小端裸 PCM，运行 `cargo test --release --locked -- --include-ignored`。语音测试仅报告字符数和断言结果，不打印转写原文。程序曾在 Debian X11 虚拟桌面使用 PulseAudio 虚拟输入验证麦克风、剪贴板和文本导出。未验证实体麦克风、Wayland 或 Windows 桌面交互。

在仓库根目录运行 `MODEL_DIR=/path/to/models ./packaging/package-linux.sh` 生成 Linux 便携包。打包脚本核验暂存的解压模型。Linux 和 Windows 加载器均按编译时内置的 [发行清单](packaging/models.sha256) 核验传给识别引擎的字节，校验失败时拒绝加载。更换模型版本前需独立确认来源、更新清单并重新构建。摘要无法保护已被替换的应用程序本身。

## 模型与许可

完整便携包已包含模型。源码用户可下载并解压以下文件。括号为解压后 SHA-256。识别引擎来自 https://github.com/dkaraush/tinyasr 。依赖版本见 Cargo.lock。Symphonia 使用 MPL 2.0，未修改的源代码可从 https://github.com/pdeljanov/Symphonia/tree/v0.5.5 获取。

- models/zh.tzf (77e634e6b16298862169df056b9f279dc9d4fd13f982eccc4f690c86a35e1bdd)
  https://huggingface.co/TelegramMessenger/TinyASR/resolve/main/models/zh.tzf.gz
- models/silero_vad.onnx (f6f4407b41e05e277e7f5cfd9b9ae957b1dfe763c6076a934734c0b448e09b31)
  https://huggingface.co/TelegramMessenger/TinyASR/resolve/main/models/silero_vad.onnx.gz

## 来源

TinyASR v10 接口，源码取自 https://github.com/dkaraush/tinyasr 提交 caecfc07cc1ebc5cc13337642ae7641c56455a6d。上游引擎与模型按 Apache-2.0 分发，详见 vendor/tinyasr/LICENSE 或便携包的 LICENSE-TinyASR.txt。Windows Rust 绑定来自 Microsoft windows-rs，采用 MIT 或 Apache-2.0 许可。此 GUI 为独立项目。
