<h1 align="center">Tachygrophos</h1>

<p align="center">
  <strong>离线中文听写与音频转写</strong><br>
  边说边看文字，或拖入一段录音。支持简体和繁体，音频始终留在本机。
</p>

<p align="center">
  <a href="https://github.com/JasonL111/tachygrophos/releases/download/v0.5.0/Tachygrophos-0.5.0-Windows-x86_64.exe"><strong>下载 Windows 便携版</strong></a>
  &nbsp; · &nbsp;
  <a href="https://github.com/JasonL111/tachygrophos/releases/download/v0.5.0/Tachygrophos-0.5.0-Linux-x86_64.AppImage"><strong>下载 Linux AppImage</strong></a>
</p>

<p align="center">
  <img src="docs/images/dictation.png" width="66%" alt="浅色宽窗口中的语音听写页，中央是开始听写按钮">
  <img src="docs/images/audio-file.png" width="30%" alt="深色窄窗口中的音频文件页，底部导航可切换到听写">
</p>

<p align="center">
  <a href="https://github.com/JasonL111/tachygrophos/releases/tag/v0.5.0">v0.5.0 发行说明</a>
  &nbsp; · &nbsp;
  <a href="https://github.com/JasonL111/tachygrophos/releases/download/v0.5.0/SHA256SUMS">SHA-256 校验值</a>
  &nbsp; · &nbsp;
  <a href="#从源码构建">从源码构建</a>
  &nbsp; · &nbsp;
  <a href="https://github.com/JasonL111/tachygrophos/issues">反馈问题</a>
</p>

## 第一次使用

下载与你的系统对应的**一个文件**即可。两个版本都内置中文识别模型、语音活动检测模型、GTK 4 和 Libadwaita，第一次启动就能离线使用。

| 系统 | 下载大小 | 启动方式 |
| --- | ---: | --- |
| Windows x64 | 70.8 MiB | 双击 `.exe`，首次启动自动解压，之后复用缓存 |
| Linux x86_64 | 78.1 MiB | 在文件属性中勾选“允许作为程序执行”，然后双击 `.AppImage` |

> [!IMPORTANT]
> **0.5.1 测试版默认不保存录音或转写草稿**，也不会读取或删除旧草稿。关闭前请手动导出，程序异常退出后未导出的文字无法找回。需要自动保存时，请用 `--recovery` 启动。
>
> 上方下载链接仍指向 **v0.5.0**。该版本默认会明文保存草稿，请加 `--no-recovery` 关闭。新版测试包见 [Actions 构建记录](https://github.com/JasonL111/tachygrophos/actions/workflows/release.yml)。

### 听写、导入与导出

| 想做什么 | 操作 |
| --- | --- |
| 实时听写 | 按 <kbd>Ctrl</kbd> + <kbd>R</kbd>，看到红色电平表和“正在听写”后开始说话。半透明的文字可能随识别结果修订，定稿后会淡入。再按一次结束听写。 |
| 转写录音 | 把一个本地音频文件拖进窗口，或按 <kbd>Ctrl</kbd> + <kbd>O</kbd> 选择文件。中途取消也能保留已显示的文字。 |
| 校对与导出 | 结束后可直接编辑。按 <kbd>Ctrl</kbd> + <kbd>Shift</kbd> + <kbd>C</kbd> 复制全文，或按 <kbd>Ctrl</kbd> + <kbd>S</kbd> 导出 UTF-8 文本。 |

听写和文件转写各自保留一份结果。用 <kbd>Ctrl</kbd> + <kbd>1</kbd> 和 <kbd>Ctrl</kbd> + <kbd>2</kbd> 切换，按 <kbd>F10</kbd> 查看模型位置、隐私说明和快捷键。快捷键只在应用内生效。

支持的**音频格式**包括 PCM WAV、MP3、FLAC、M4A（AAC）和 Ogg Vorbis。能否打开取决于实际编码，暂不支持 Opus。Windows 还可通过 Media Foundation 读取 WMA、MP4 和裸 AAC。

## 启动与常见问题

<details>
<summary><strong>Linux</strong> · 终端启动、FUSE、麦克风与中文字体</summary>

在下载目录中运行以下命令。

```sh
chmod +x Tachygrophos-0.5.0-Linux-x86_64.AppImage
./Tachygrophos-0.5.0-Linux-x86_64.AppImage
```

如果 FUSE 挂载失败，可临时解压运行。

```sh
APPIMAGE_EXTRACT_AND_RUN=1 ./Tachygrophos-0.5.0-Linux-x86_64.AppImage
```

AppImage 在 Ubuntu 24.04 上构建，需要现代 x86_64 Linux 桌面和 X11 或 Wayland。尚未在 openSUSE 实机验证。系统库不兼容时可按下方说明从源码构建。

- **没有声音**　检查 PulseAudio 或 PipeWire 的 PulseAudio 兼容服务及默认输入设备。AppImage 自带 `libpulse-simple.so.0`，无需 FFmpeg。
- **中文显示为方框**　安装 Noto Sans CJK 等中文字体。可用 `fc-match 'sans-serif:lang=zh-cn:charset=4e2d'` 检查字体匹配。

</details>

<details>
<summary><strong>Windows</strong> · 麦克风权限、音频解码与缓存清理</summary>

Windows 通过 WASAPI 使用默认麦克风。请在隐私设置中允许桌面应用访问麦克风。Windows N 版需要 Media Feature Pack 才能使用 Media Foundation。若中文显示为方框，请检查系统是否已安装中文字体。

首次启动会解压到 `%LOCALAPPDATA%\Tachygrophos\portable`，无需管理员权限。升级时会复用内容未变的模型。退出所有窗口后可删除 `portable` 目录释放空间，下次启动会重建缓存。清理缓存不会删除已有草稿。

模型搜索顺序为 `MODEL_DIR`、程序旁的 `models`、便携启动器指定的内置模型目录、`%LOCALAPPDATA%\Tachygrophos\models`。启用恢复时，草稿明文保存在 `%LOCALAPPDATA%\Tachygrophos\state`。导出的 TXT 使用目标目录的 Windows 权限，请选择仅自己能访问的目录。

</details>

<details>
<summary>录音与异常恢复 · 草稿位置、导出权限与清理</summary>

点击听写后先打开麦克风，独立线程以 20 毫秒为单位采集音频，后台加载模型。系统打开设备前的声音无法获取。内存队列最多容纳约 30 秒的待处理音频，识别跟不上且队列已满时会停止采集并提示。点击停止后，Linux 版按 PulseAudio 报告的延迟补读剩余音频（上限两秒），处理完队列再定稿。设备无法报告延迟或延迟超过上限时会提示。

听写和文件转写使用 GTK 文本缓冲区。临时句修订时只更新末尾，模型要求整体修订时才重写已确认的文字。转写过程中可以向上滚动查看和选择全文，回到底部后自动跟随新文字。任务结束后可编辑全文。

### 按需开启草稿恢复（0.5.1 起）

每次启动时单独选择。要自动保存或找回上次异常退出前的草稿，请在程序名后加 `--recovery`。可在参数后接音频路径。

| 平台 | 启动命令 |
| --- | --- |
| Linux | `./Tachygrophos-0.5.1-Linux-x86_64.AppImage --recovery` |
| Windows PowerShell | `.\Tachygrophos-0.5.1-Windows-x86_64.exe --recovery` |
| 源码构建 | `cargo run --release -- --recovery` |

开启后，听写和文件转写各有一份恢复文件。Linux 默认目录为 `~/.local/state/tachygrophos/`，设置了绝对路径 XDG_STATE_HOME 时使用其下的 tachygrophos 目录。文件只允许当前用户读写，文字以未加密形式存储。崩溃后再次用 `--recovery` 启动，可恢复到最近一次完整写入的文字，最后一句可能还在修订。原始声音、尚未识别的部分和任务进度不会恢复。恢复针对进程异常退出，不保证断电恢复。

### 隐私与清理

- 默认启动不碰旧草稿。旧快捷方式中的 `--no-recovery` 仍然有效，同时传入两个开关时优先关闭恢复。
- 复制全文会把临时句一起交给系统剪贴板，剪贴板管理器可能保存副本。
- Linux 新建与覆盖 TXT 时均使用同目录私有临时文件，完整写入后替换目标。支持 Unix 权限的文件系统上，导出文件为 0600。覆盖会替换原有权限。如果共享，请只给需要的接收者授权。
- 启用恢复后，导出时程序尝试清理对应页的恢复副本。若提示 TXT 已保存但副本未清除，按界面路径检查权限后点击“重试清理”。未清除的文件可能会在重启后重新出现。关闭并丢弃时，两页分别清理。读取失败的旧草稿受保护，不会被自动覆盖或删除，请检查提示路径。另一个窗口无法取得锁时，该窗口不读写草稿。
- 应用删除文件无法清除系统快照、备份或外部剪贴板历史。

</details>

## 从源码构建

桌面端使用 Rust、GTK 4 和 Libadwaita。源码构建不会自动下载模型。首次运行时可在应用内安装，也可以指定已有的模型目录。

<details>
<summary>Linux · openSUSE 构建、测试与 AppImage 打包</summary>

需要 Rust stable、C 链接器、pkg-config、GTK 4 和 Libadwaita 开发包，以及 GLib 的 glib-compile-resources。openSUSE 安装构建依赖后，克隆仓库并构建

```sh
sudo zypper install git gcc 'pkgconfig(gtk4) >= 4.12' 'pkgconfig(libadwaita-1) >= 1.5' glib2-devel curl
pkg-config --modversion gtk4 libadwaita-1
git clone https://github.com/JasonL111/tachygrophos.git
cd tachygrophos
cargo build --release --locked
./target/release/tinyasr-gui
```

编译不下载语音模型。第一次运行时若缺少模型，点击“下载并安装”。此操作通过系统 curl 从 Hugging Face 下载约 37.4 MiB，解压后校验 SHA-256。安装位置默认为 `~/.local/share/tachygrophos/models/`，设置 XDG_DATA_HOME 时改用其下的 `tachygrophos/models/`。模型可跨构建复用。仅下载模型时需要联网，识别在本机完成。

离线安装时，将解压后的 `zh.tzf` 和 `silero_vad.onnx` 放在同一目录，点击“重新检测”。程序按顺序查找包含这两个文件的目录，依次为启动时传入的 `MODEL_DIR`、可执行文件旁的 `models/` 和用户数据目录。若已有模型，可运行 `MODEL_DIR=/path/to/models ./target/release/tinyasr-gui`。文件版本不匹配时拒绝加载，请更换对应模型。

默认回归测试运行 `cargo test --locked`。发布前分别在 `umask 0022` 和 `umask 0077` 下运行，检查恢复失败、私有导出和模型拒绝用例。另用 `cargo audit` 检查锁定依赖的安全公告。

完整测试还包括 GTK 文本缓冲区测试，需要可用的图形会话（也可使用 Xvfb）。语音测试使用合成普通话，不要提供真实会议或个人录音。设置 MODEL_DIR 指向解压模型目录，TEST_AUDIO 指向合成 WAV，TEST_PCM 指向对应的 16 kHz 单声道有符号 16 位小端裸 PCM，运行 `cargo test --release --locked -- --include-ignored`。语音测试仅报告字符数和断言结果，不打印转写原文。程序曾在 Debian X11 虚拟桌面使用 PulseAudio 虚拟输入验证麦克风、剪贴板和文本导出。未验证实体麦克风、Wayland 或 Windows 桌面交互。

在 Ubuntu 24.04 上安装构建依赖及 `squashfs-tools librsvg2-common libpulse0 adwaita-icon-theme hicolor-icon-theme`，运行 `cargo build --release --locked` 后在仓库根目录运行 `MODEL_DIR=/path/to/models ./packaging/appimage.sh` 生成 AppImage。可用 `./packaging/package-linux.sh` 制作依赖系统 GTK 的传统压缩包，同样需要设置 MODEL_DIR。打包脚本核验暂存的解压模型。Linux 和 Windows 加载器均按编译时内置的 [发行清单](packaging/models.sha256) 核验传给识别引擎的字节，校验失败时拒绝加载。更换模型版本前需独立确认来源、更新清单并重新构建。摘要无法保护已被替换的应用程序本身。

</details>

<details>
<summary>Windows · 使用 MSYS2 UCRT64 构建</summary>

安装 [MSYS2](https://www.msys2.org/)，从开始菜单打开 **MSYS2 UCRT64**。下列命令使用 Bash 语法，全程在同一类终端运行。使用 UCRT64 自带的 Rust 和 GTK，避免与 Visual Studio 的 MSVC 工具链混用。

先更新 MSYS2。如果提示关闭终端，更新结束后重新打开 UCRT64，再执行一次，直到系统更新完毕。

```bash
pacman -Syu
```

安装编译工具和界面依赖。

```bash
pacman -S --needed git mingw-w64-ucrt-x86_64-{rust,gcc,pkgconf,glib2,gtk4,libadwaita,gdk-pixbuf2,librsvg,adwaita-icon-theme}
```

首次克隆、构建并运行。已有本地仓库时，进入仓库目录并确认工作区干净，用 `git switch main` 和 `git pull --ff-only origin main` 代替前两行。

```bash
git clone https://github.com/JasonL111/tachygrophos.git
cd tachygrophos
cargo build --release --locked
./target/release/tinyasr-gui.exe
```

首次启动若缺少模型，点击“下载并安装”。程序调用系统 curl 下载约 37.4 MiB，校验后即可离线使用。也可将解压后的 `zh.tzf` 和 `silero_vad.onnx` 放入 `target/release/models/`，点击“重新检测”。下载地址见下方“模型与许可”。

**找不到 GTK、链接失败或提示缺少 DLL 时**，在构建终端检查以下输出。应看到 UCRT64、位于 /ucrt64/bin 的工具、GNU 目标以及 GTK 4.12+ 和 Libadwaita 1.5+。源码构建的 EXE 依赖终端中的 DLL 搜索路径。如需双击运行，请使用本文开头的便携版。

```bash
echo "$MSYSTEM"
which cargo rustc gcc pkg-config glib-compile-resources
rustc -vV
pkg-config --modversion gtk4 libadwaita-1
```

</details>

<details>
<summary>Windows · 制作自解压 EXE 或运行库 ZIP</summary>

复现正式版 EXE 时，在已配置 Rust stable、MinGW-w64 GCC、Python 3 和 curl 的 Windows PowerShell 中执行以下命令。

```powershell
rustup target add x86_64-pc-windows-gnu
python packaging/portable.py Tachygrophos-0.5.1-Windows-x86_64.exe
```

脚本按 SHA-256 锁定 v0.4.1 发行包中的 GTK 运行库、资源、许可和模型，排除旧 EXE，从当前源码编译启动器和主程序。修改图标后用 `glib-compile-resources packaging/resources.xml --sourcedir=packaging --target packaging/icons.gresource` 同步便携版资源。

若要自行更新运行库，仍可使用 MSYS2 制作原始 ZIP。在仓库根目录执行。以下示例使用首次启动后安装的模型。如果模型位于其他目录，把 MODEL_DIR 改成该目录的路径。

```bash
pacman -S --needed mingw-w64-ucrt-x86_64-{python,binutils}
MODEL_DIR="$(cygpath -m "$LOCALAPPDATA")/Tachygrophos/models"
gdk-pixbuf-query-loaders.exe > loaders.cache
python packaging/package-windows.py --prefix "$(cygpath -m /ucrt64)" \
  --exe target/release/tinyasr-gui.exe --cache loaders.cache --models "$MODEL_DIR"
```

将生成的 `Tachygrophos-Windows-x86_64.zip` 完整解压，运行 `Tachygrophos\bin\Tachygrophos.exe`。保留全部 DLL 和 lib、share、etc 目录。目标电脑无需安装 MSYS2。第三方许可见 share/licenses，运行库构建配方见 [MSYS2 MINGW-packages](https://github.com/msys2/MINGW-packages)。

</details>

## 模型与许可

Tachygrophos 是独立开发的桌面应用，使用 [TinyASR v10](https://github.com/dkaraush/tinyasr/tree/caecfc07cc1ebc5cc13337642ae7641c56455a6d) 进行语音识别。上游引擎与模型按 [Apache-2.0](vendor/tinyasr/LICENSE) 分发。Windows 缓存中的 `LICENSE-TinyASR.txt` 和 AppImage 内的 `usr/share/licenses/TinyASR.txt` 均包含许可文本。

源码用户可手动下载 [中文识别模型](https://huggingface.co/TelegramMessenger/TinyASR/resolve/main/models/zh.tzf.gz) 和 [语音活动检测模型](https://huggingface.co/TelegramMessenger/TinyASR/resolve/main/models/silero_vad.onnx.gz)，解压到同一目录，按 [SHA-256 清单](packaging/models.sha256) 核对解压后的文件。

依赖版本见 [Cargo.lock](Cargo.lock)。[Symphonia](https://github.com/pdeljanov/Symphonia/tree/v0.5.5) 使用 MPL 2.0，项目未修改其源码。Windows Rust 绑定来自 [windows-rs](https://github.com/microsoft/windows-rs)，采用 MIT 或 Apache-2.0 许可。
