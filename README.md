# VoxDock（声坞）

极简、纯本地离线的跨平台桌面语音输入工具（macOS / Windows），基于 **Rust Edition 2024 + `gpui-kit 1.1.0`** 构建。

> 零云端推理 · 零账号体系 · 零遥测上报。除在模型中心手动下载权重外，运行期不发起任何网络请求。

---

## 核心特性

- **即按即说、无感上屏**：全局热键（`⌥Space` / `⌃Space` / `F8`）或非抢焦桌面悬浮球触发录音，识别完成后自动保护并恢复系统剪贴板快照，直接粘贴至前台光标处。
- **跨平台原生界面与新手引导**：macOS Tahoe（Journal / Shortcuts 风格）与 Windows 11 Fluent 一体化透明标题栏双平台兼容（macOS 左上角红绿灯避让、Windows 右上角 `— ☐ ✕` 窗口控制框与 Snap Layouts）；内置 4 步可跳过新手引导（支持拖动授权、1 秒实时权限检测与模型下载）。
- **独立推理子进程隔离（`vox-worker`）**：所有模型加载与推理运行在独立进程中（NDJSON stdio IPC），异常自动回收重建，不拖垮主界面。
- **多本地 ASR 引擎**：
  - **TinyASR（INT4）**：`tinyasr-zh` / `tinyasr-en` / `tinyasr-yue`，极轻量、低内存、毫秒级响应。
  - **Qwen3-ASR（BF16）**：`qwen3-asr-0.6b` / `qwen3-asr-1.7b`，高精度本地语音识别，macOS 支持 Metal 加速，Windows 支持 CUDA / CPU。
- **可选本地微调 LLM 纠错排版**：内置 Hugging Face 一键下载的自微调 Qwen3 GGUF（`voxdock-polish-qwen3-0.6b` / `1.7b`，`Q6_K`），也支持本地手动放置；优先使用 `llama-server` 独立 sidecar 加速（Metal/CUDA FlashAttention、KV 前缀缓存、N-gram Prompt Lookup），缺失时自动回退至 Candle。
- **4 页面极简工作台**：听写与输入（`⌘/Ctrl+1`）、个人词典热词（`⌘/Ctrl+2`）、模型中心（`⌘/Ctrl+3`）、系统设置（`⌘/Ctrl+4` / `⌘/Ctrl+,`），支持中英文切换与浅/深色双主题。

---

## 目录结构（11 Crates）

```text
VoxDock/
├── crates/
│   ├── vox-core/        # 领域类型、设置、状态机、IPC 协议与错误类型
│   ├── vox-i18n/        # Fluent (zh-CN / en-US) 双语本地化
│   ├── vox-store/       # SQLite 持久化（听写历史、个人热词表）
│   ├── vox-audio/       # cpal 16kHz 录音、尾音缓冲、能量 VAD 与 WAV 编解码
│   ├── vox-os/          # macOS / Windows 系统集成（热键、粘贴、托盘、非抢焦浮层、权限引导、单实例）
│   ├── vox-models/      # 模型清单、硬件加速探测与断点续传下载器
│   ├── vox-worker/      # 独立推理子进程（TinyASR / Qwen3-ASR / llama-server & Candle Qwen3 GGUF）
│   ├── vox-engine/      # 会话编排、Worker Supervisor、热词替换与本地路径管理
│   ├── vox-app/         # gpui-kit 桌面壳层、跨平台 Header、4 页面视图、新手引导与悬浮层
│   └── voxdock/         # 桌面应用入口二进制
├── xtask/               # 本地 CI 门禁、LOC 检查与 macOS / Windows 打包脚本
├── models/manifest.toml # 内置 5 ASR + 2 润色微调模型清单
└── docs/                # 产品规格、工程架构、设计规范与功能模板
```

---

## 快速开始

### 运行本地质量门禁
```bash
cargo xtask ci
```
包含单文件行数检查（所有手写 `.rs` `≤ 500` 行，0 豁免）、`cargo clippy --workspace --all-targets -- -D warnings` 与全量测试。

### 打包桌面应用

**macOS（Apple Silicon）**：
```bash
# 生成 dist/VoxDock.app 并直接安装至 /Applications/VoxDock.app
# （自动检测钥匙串中的 "VoxDock Local" 证书签名，以保持麦克风/辅助功能/输入监控权限跨构建不失效；未找到时回退 ad-hoc）
cargo xtask bundle-macos --install

# 一键构建 dist/VoxDock.app + dist/VoxDock-<ver>-macos-arm64.dmg + .zip + SHA256SUMS
./scripts/build-macos.sh

# 仅生成 dist/VoxDock.app / 显式 ad-hoc 签名 / 生成 .dmg / 指定签名证书
cargo xtask bundle-macos
cargo xtask bundle-macos --adhoc
cargo xtask bundle-macos --dmg
cargo xtask bundle-macos --identity "VoxDock Local"
```

**Windows（x64）**（构建安装程序需安装 [Inno Setup 6](https://jrsoftware.org/isinfo.php)，可通过 `winget install JRSoftware.InnoSetup` 安装）：
```powershell
# 一键生成 Inno Setup 安装程序（dist/VoxDock-<ver>-windows-x64-setup.exe）与便携 ZIP
# 自动检测并随包打入 llama-server.exe 及同目录 DLL（支持 -LlamaDir、VOXDOCK_LLAMA_DIR、assets/llama-server/windows/ 或 PATH）
.\scripts\build-windows.ps1
# 指定预编译 llama.cpp（CUDA / Vulkan）目录打包：
.\scripts\build-windows.ps1 -LlamaDir "C:\tools\llama-cpp"
# 或直接调用 xtask：
cargo xtask bundle-windows --installer --zip --llama-dir "C:\tools\llama-cpp"

# 启用 NVIDIA CUDA 加速（需安装 CUDA Toolkit 并配置 nvcc）
.\scripts\build-windows.ps1 -Cuda
cargo xtask bundle-windows --cuda --installer --zip
```

### 本地模型目录
默认数据与模型目录位于 `~/.VoxDock/models/<model_id>/`（Windows 为 `%USERPROFILE%\.VoxDock\models\<model_id>\`）。ASR 与润色微调模型（`voxdock-polish-qwen3-0.6b` / `voxdock-polish-qwen3-1.7b`）均可在应用内「模型中心」一键从 Hugging Face 下载，也支持手动将 `.gguf` 与 `tokenizer.json` 放入对应目录自动识别。

---

## 权威文档

- [`AGENTS.md`](AGENTS.md) — 仓库开发与质量门禁规范
- [`docs/PRODUCT.md`](docs/PRODUCT.md) — 产品规格说明书
- [`docs/ENGINEERING_SPEC.md`](docs/ENGINEERING_SPEC.md) — 工程架构与跨平台实现规范
- [`docs/DESIGN_SYSTEM.md`](docs/DESIGN_SYSTEM.md) — macOS Tahoe & Windows 11 Fluent 设计规范
- [`docs/specs/TEMPLATE.md`](docs/specs/TEMPLATE.md) — 新功能轻量规格模板
