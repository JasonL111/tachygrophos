# TinyASR GUI 0.3 · Linux x86_64

Rust + egui 桌面预览版。界面参考 GNOME HIG，使用 egui 自绘控件。支持中文简体、繁体，音频在本机处理。模型只在任务中加载。程序不保存录音。未导出的文字会保存在本机以供异常退出后恢复。

## 在 openSUSE 上使用

在下载目录中运行

```sh
tar -xzf Tachygrophos-0.3-Linux-x86_64.tar.gz
cd TinyASR
./tinyasr-gui
```

可选运行 ./add-to-menu.sh 添加当前用户的应用菜单入口，不需要 root。若移动解压目录，请重新运行此脚本。删除入口时，移除 ~/.local/share/applications/io.github.tinyasr.Gui.desktop 和 ~/.local/share/icons/hicolor/scalable/apps/io.github.tinyasr.Gui.svg 即可。若设置了 XDG_DATA_HOME，路径以该目录为准。

- 听写时，点击“开始听写”或按 Ctrl+R，等到“正在听写”和红色电平表出现后再说话。浅蓝色或蓝色为临时文字，停顿时模型会修订。再次按 Ctrl+R 或点击“停止听写”结束。使用系统默认麦克风，无全局按键监听。
- 导入时，选择“音频文件”或按 Ctrl+O，也可以拖入单个本地文件。支持 PCM WAV、MP3、FLAC、AAC 编码 M4A 和 Ogg Vorbis。格式取决于内部编码。不包含 Opus 解码。也可用 ./tinyasr-gui /path/to/audio.mp3 打开。
- 两页各保留一份结果。转写结束后可以编辑，复制全文或用 Ctrl+S 导出 UTF-8 TXT。取消文件任务时已显示的部分结果可保留。请核对数字和人名。
- 预编译包面向现代 x86_64 Linux 桌面，需 glibc 2.35 以上、OpenGL、X11 或 Wayland、fontconfig 和中文字体（如 Noto Sans CJK）。默认输入由 PulseAudio 或 PipeWire 的 PulseAudio 兼容服务提供，需 libpulse-simple.so.0。无需 FFmpeg。未在 openSUSE 实机验证。若需排查字体，可运行 fc-match 'sans-serif:lang=zh-cn:charset=4e2d'。如系统版本太旧，请本地编译。

## 0.3 录音和异常恢复

点击听写后先打开麦克风，独立线程以 20 毫秒为单位采集音频，后台加载模型。系统打开设备前的声音无法获取。内存队列最多容纳约 30 秒的待处理音频，识别跟不上且队列已满时会停止采集并提示。点击停止后，按 PulseAudio 报告的延迟补读剩余音频（上限两秒），处理完队列再定稿。设备无法报告延迟或延迟超过上限时会提示。

听写和文件转写只向界面传递追加文字和当前临时句。处理期间界面显示最近约 8 KiB 正文和临时句，复制仍包含全文。任务结束后可查看并编辑全文。

听写和文件转写各有一份恢复文件。默认目录为 `~/.local/state/tachygrophos/`，设置了绝对路径 XDG_STATE_HOME 时使用其下的 tachygrophos 目录。文件只允许当前用户读写，文字以未加密形式存储。崩溃重启会恢复到最近一次完整写入的文字，最后一句可能还在修订。原始声音、尚未识别的部分和任务进度不会恢复。恢复针对进程异常退出，不保证断电恢复。

成功导出 TXT 后清除对应页的恢复文件。仅复制文字会保留恢复文件。选择“关闭并丢弃”会清除两页恢复文件。确认替换后，新结果会覆盖该页之前的文字。只有第一个占用恢复目录的进程启用恢复，其他实例会显示提示。

## 源代码与测试

在 Linux 上使用当前稳定版 Rust、C 链接器和 pkg-config，运行 cargo build --release --locked。将 models 放在 target/release/tinyasr-gui 旁。源码包保留原 Windows 文件转写实现，Android 尚未接入。

测试时将 MODEL_DIR 指向解压后的模型目录，TEST_AUDIO 指向普通话音频，TEST_PCM 指向 16 kHz 单声道有符号 16 位小端裸 PCM 普通话语音，运行 cargo test --release --locked -- --include-ignored --nocapture。测试覆盖简繁体、文件解码与流式临时输出。另在 Debian X11 虚拟桌面用 PulseAudio 虚拟输入验证了麦克风、剪贴板和文本导出。没有测试实体麦克风或 Wayland。

## 模型与许可

完整便携包已包含模型。源码用户可下载并解压以下文件。括号为解压后 SHA-256。识别引擎来自 https://github.com/dkaraush/tinyasr 。依赖版本见 Cargo.lock。Symphonia 使用 MPL 2.0，未修改的源代码可从 https://github.com/pdeljanov/Symphonia/tree/v0.5.5 获取。

- models/zh.tzf (77e634e6b16298862169df056b9f279dc9d4fd13f982eccc4f690c86a35e1bdd)
  https://huggingface.co/TelegramMessenger/TinyASR/resolve/main/models/zh.tzf.gz
- models/silero_vad.onnx (f6f4407b41e05e277e7f5cfd9b9ae957b1dfe763c6076a934734c0b448e09b31)
  https://huggingface.co/TelegramMessenger/TinyASR/resolve/main/models/silero_vad.onnx.gz

## 验证与来源

设置 MODEL_DIR 指向解压后的模型目录，TEST_PCM 指向含普通话的 16 kHz 单声道有符号 16 位小端裸 PCM 文件。运行 cargo test --release --lib -- --include-ignored --nocapture 验证简繁体识别核心。此测试不覆盖 Windows 媒体解码和窗口操作。

TinyASR v10 接口，源码取自 https://github.com/dkaraush/tinyasr 提交 caecfc07cc1ebc5cc13337642ae7641c56455a6d。上游引擎与模型按 Apache-2.0 分发，详见 vendor/tinyasr/LICENSE 或便携包的 LICENSE-TinyASR.txt。Windows Rust 绑定来自 Microsoft windows-rs，采用 MIT 或 Apache-2.0 许可。此 GUI 为独立项目。
