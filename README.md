# TinyASR GUI · 中文离线转写

Windows 10/11 x64 便携预览版。完整解压后运行 TinyASR.exe，保留旁边的 models 目录。选择简体或繁体，再拖入一个本地音频文件。转写完成后可直接修改文字、复制全文或导出 UTF-8 TXT。关闭时不保存草稿。取消会保留原文。程序未签名。

使用 Windows Media Foundation 解码，格式支持取决于系统编解码器。优先使用 PCM WAV，亦可尝试 MP3、M4A 等。Windows N 版需要 Media Feature Pack。模型仅在转写时加载，工作线程最多使用 4 个推理线程。首版仅做单文件转写，无录音或全局热键。请核对数字、人名等关键信息。

## 构建

在 Windows x64 上安装 Rust stable 和 MSVC C++ 生成工具，在项目根目录运行 cargo build --release --locked。将 target/release/tinyasr-gui.exe 放到便携包目录，可改名 TinyASR.exe。源码包不含模型。可复制离线包的 models 目录，或从下方链接下载、解压，保留以下相对路径。括号内为解压后 SHA-256。

- models/zh.tzf (77e634e6b16298862169df056b9f279dc9d4fd13f982eccc4f690c86a35e1bdd)
  https://huggingface.co/TelegramMessenger/TinyASR/resolve/main/models/zh.tzf.gz
- models/silero_vad.onnx (f6f4407b41e05e277e7f5cfd9b9ae957b1dfe763c6076a934734c0b448e09b31)
  https://huggingface.co/TelegramMessenger/TinyASR/resolve/main/models/silero_vad.onnx.gz

## 验证与来源

设置 MODEL_DIR 指向解压后的模型目录，TEST_PCM 指向含普通话的 16 kHz 单声道有符号 16 位小端裸 PCM 文件。运行 cargo test --release --lib -- --ignored --nocapture 验证简繁体识别核心。此测试不覆盖 Windows 媒体解码和窗口操作。

TinyASR v10 接口，源码取自 https://github.com/dkaraush/tinyasr 提交 caecfc07cc1ebc5cc13337642ae7641c56455a6d。上游引擎与模型按 Apache-2.0 分发，详见 vendor/tinyasr/LICENSE 或便携包的 LICENSE-TinyASR.txt。Windows Rust 绑定来自 Microsoft windows-rs，采用 MIT 或 Apache-2.0 许可。此 GUI 为独立项目。
