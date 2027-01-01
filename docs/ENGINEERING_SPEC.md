# VoxDock 工程架构与实现规范

> **版本**：`v0.1.0`  
> **技术栈**：Rust Edition 2024 · `gpui-kit 1.1.0` · `cpal 0.15` · `rusqlite 0.32` · `tinyasr` · `qwen3-asr 0.2.2` · `llama-server` · `candle 0.9.2`

---

## 1. Workspace 模块架构（11 Crates）

```text
VoxDock/
├── Cargo.toml                  # 11-crate workspace（Edition 2024）
├── models/manifest.toml        # 5 ASR + 2 润色微调模型清单
├── assets/icons/               # 应用图标与彩色双胶囊 V 品牌资产（SVG / PNG / .icns / .ico）
├── .github/workflows/ci.yml    # macos-14 + windows-latest 双平台 CI
├── xtask/                      # 质量门禁与打包（check-loc / ci / bundle-macos / bundle-windows）
└── crates/
    ├── vox-core/               # 领域模型、设置（含 onboarding_completed 与旧 ID 迁移）、IPC 协议、错误类型
    ├── vox-i18n/               # Fluent (zh-CN / en-US) 双语资源与键对齐单测
    ├── vox-store/              # SQLite 持久化（dictation_history / hotwords / schema）
    ├── vox-audio/              # cpal 采集、16kHz 重采样、能量 VAD、WAV 编解码
    ├── vox-os/                 # macOS / Windows 系统适配（热键、粘贴、托盘、浮层、单实例、权限引导）
    ├── vox-models/             # manifest 解析、硬件探测、断点续传下载与 SHA256 校验
    ├── vox-worker/             # 独立推理子进程（TinyASR / Qwen3-ASR / llama-server & Candle Qwen3 GGUF）
    ├── vox-engine/             # 听写状态机、Worker Supervisor、热词替换、本地路径管理
    ├── vox-app/                # gpui-kit UI（壳层、跨平台 Header、4 页面视图、引导向导、悬浮层）
    └── voxdock/                # 桌面应用入口二进制
```

### 依赖方向约束
- `vox-core` 与 `vox-i18n` 不依赖任何上层业务或 UI crate。
- `vox-worker` 仅依赖 `vox-core`、`vox-audio`、`vox-models` 与推理后端库，不依赖 `gpui-kit` 或系统 UI。
- `vox-app` 通过 `vox-engine` 驱动业务与 Worker，不直接加载模型权重。

---

## 2. 独立推理子进程架构（`vox-worker`）

为隔离推理内存占用与潜在底层异常，所有模型加载与推理都在独立的 `vox-worker` 子进程中执行：

- **通信协议（`crates/vox-core/src/ipc.rs`）**：基于 `stdin` / `stdout` 的换行分隔 JSON（NDJSON），命令与事件均具备结构化类型定义。
- **进程监管与诊断（`crates/vox-engine/src/supervisor/process.rs` & `crates/vox-engine/src/lib.rs`）**：
  - 主进程按需拉起与健康检查 `vox-worker`（透传 `stderr` 便于实时排查底层推理与音频日志），异常退出时自动回收并支持重建。
  - 录音结束时输出峰值/RMS 电平、VAD 裁剪前后帧数与 ASR 耗时诊断；检测到全静音音频时在 UI 返回明确提示以协助排查麦克风权限或输入设备异常。
  - Windows 下启动子进程附加 `CREATE_NO_WINDOW` (`0x0800_0000`) 标志，避免弹出黑色控制台窗口；强制终止通过 Win32 `OpenProcess` + `TerminateProcess` 完成。
- **推理后端（`crates/vox-worker/src/backends/`）**：
  - `tinyasr.rs`：纯 Rust INT4 语音识别（支持 `tinyasr-zh`、`tinyasr-en`、`tinyasr-yue`），低内存、毫秒级响应；结束识别前自动追加 `300ms` 静音尾垫以防止短句尾字截断。
  - `qwen3_asr.rs`：基于 `qwen3-asr 0.2.2` 的本地高精度识别（`0.6B` / `1.7B`）；macOS 条件依赖同时为 `candle-core`、`candle-transformers` 与 `qwen3-asr` 启用 `metal`（含 `candle-nn/metal`），CUDA 通过 `--features cuda` 透传至三者；GPU 探测包裹 `catch_unwind`，失败时自动回退 CPU；首次加载自动由 `vocab.json` + `merges.txt` + `tokenizer_config.json` 合成缺失的 `tokenizer.json`。
  - `llama_server.rs` + `local_llm.rs` + `polish_prompt.rs`：本地润色采用双后端策略——优先拉起 `llama-server` sidecar（启用 Metal/CUDA FlashAttention、KV 前缀缓存 `--cache-reuse 32`、N-gram Prompt Lookup `--spec-type ngram-simple`，macOS 走 Unix domain socket、Windows 走 localhost TCP，纯 CPU 场景附加 `--device none`）；当 `llama-server` 不可用时自动回退至 `candle-core` + `candle-transformers` 加载 Qwen3 GGUF + `tokenizer.json`。推理输出结合固定 `BASE_ASR_SYSTEM_PROMPT` 与含 `new_ascii_bonus` 的音译/长度护栏确保不吞字、不乱改专业术语。
  - `mock.rs`：用于端到端集成测试（`vox-engine/tests/dictation_e2e_test.rs`）的无权重假后端。
- **音频采集与尾音保护（`crates/vox-audio/`）**：
  - `capture.rs` 在停止 `cpal::Stream` 前保留 `220ms` 尾音缓冲排空，避免说话刚结束即松手丢字。
  - `vad.rs` 默认使用 `rms_threshold = 0.008` 与 `pad_frames = 8`（`240ms`）前后留白，兼顾静音裁剪与轻声尾音保留。

---

## 3. UI 分层与前端模块拆分（`vox-app`）

为确保所有 `.rs` 文件严格满足 `≤ 500` 行并保持跨平台一致，`vox-app` 按职责拆分为：

- **壳层与跨平台 Header**：
  - `lib.rs`：双平台均配置 `TitlebarOptions { appears_transparent: true, .. }`（macOS 额外指定 `traffic_light_position: Some(point(14, 15))`）。
  - `app_shell.rs`：主壳层状态、事件轮询（浮层动画 `16ms` / 待机 `40ms`）与页面分发。
  - `app_chrome.rs`：`228px` 左侧边栏（Journal 概览卡 + 分组导航）与 `52px` 主 Header（拖拽区 + 浮动毛玻璃工具栏）。
  - `components/window_controls.rs`：Windows / Linux 专属右上角 `46×52px × 3` 窗口控制框（`WindowControlArea::Min / Max / Close`），与 macOS 同库编译以保证跨平台零回归。
- **原生设计系统原语**：
  - `theme/tokens.rs`：`VoxPalette`（Light / Dark 全套语义令牌、浅底徽章、开关轨道、Windows 关闭红与多彩 KPI 瓦片色）与 `typo` 8 档字阶。
  - `components/status_pill.rs`：`20px` 浅语义底只读状态徽章。
  - `components/controls.rs`：`render_secondary_button`（白底描边按钮）、`render_active_indicator`（浅蓝勾号选中态）与 `render_native_switch`（胶囊开关）。
- **新手引导与权限实时轮询**：
  - `actions_onboarding.rs` + `views/onboarding/{mod,steps_intro,steps_setup}.rs`：4 步可跳过引导向导，状态持久化于 `AppSettings::onboarding_completed`。
  - `overlay_host.rs`：引导向导开启或停留在系统设置页时，每 1 秒轮询一次 `vox_os::check_permissions()` 实时更新权限徽章。

---

## 4. 硬件加速与模型管理（`vox-models`）

- **硬件后端探测（`crates/vox-models/src/hardware.rs`）**：
  - macOS：Apple Silicon 默认选择 `ComputeBackend::Metal`，否则 `Cpu`。
  - Windows：检测 `CUDA_PATH` 或系统 `nvcuda.dll`，命中且启用 `cuda` 特性时选择 `ComputeBackend::Cuda`，否则回退 `ComputeBackend::Cpu`。
- **模型存储路径与校验（`crates/vox-engine/src/paths.rs`）**：
  - 模型根目录：`~/.VoxDock/models/<model_id>/`（Windows 为 `%USERPROFILE%\.VoxDock\models\<model_id>\`）。
  - 权重就绪检测同时兼容 TinyASR（`.tzf` + `silero_vad.onnx`）与 Qwen3-ASR（`config.json` + `.safetensors` + `tokenizer.json` 或原生 `vocab.json`/`merges.txt`/`tokenizer_config.json`）。
  - 数据库与配置目录：同位于 `~/.VoxDock/` 下。
- **下载与校验（`downloader.rs` / `downloader_extra.rs`）**：
  - 使用 `ureq` (`rustls` + `gzip`) 同步流式下载 Hugging Face 权重，支持断点续传、取消令牌与文件完整性校验；润色微调模型对应 `ssshier/VoxDock-Polish-Qwen3-{0.6B,1.7B}-GGUF`（下载 `Q6_K` GGUF 并优先拉取同仓 `tokenizer.json`），同时也兼容直接扫描本地目录中手动放置的 `.gguf` 与 `tokenizer.json`。

---

## 5. 跨平台系统集成（`vox-os` 与 `vox-app`）

| 能力 | macOS (`macos.rs` / `macos_onboarding.rs`) | Windows (`windows.rs`) |
|---|---|---|
| 粘贴注入 | `CGEvent` 合成 `⌘V` | 零额外依赖 Win32 `user32::SendInput` 合成 `Ctrl+V` |
| 窗口显隐与唤醒 | `NSApplication` / `NSWindow` | Win32 `ShowWindow` / `SetForegroundWindow` / `EnumWindows` |
| 权限引导与定位 | `AVFoundation` 真实麦克风状态查询与 `'static` global block 原生弹窗（`AVCaptureDevice`）/ `AXIsProcessTrustedWithOptions` / `CGRequestListenEventAccess` / `reveal_app_in_finder` / `open_drag_permission_setup` | 自动返回 `NotApplicable` 或打开对应设置页 |
| 非抢焦浮层样式 | `NSPanel` 非激活置顶圆角（`setBecomesKeyOnlyIfNeeded` + `resign_popup_key_focus`） | Win32 `SetWindowLongPtrW` 设置 `WS_EX_TOOLWINDOW \| WS_EX_NOACTIVATE` |
| 托盘图标 (`tray.rs`) | 双胶囊 V 字轮廓（`760×760` 紧凑视窗 + `y=512` 重心校准），`44×44` 超采样抗锯齿 Template Image | 同源双胶囊 V 高对比 `#3B82F6` 图标 |
| 单实例保护 (`single_instance.rs`) | 本地锁文件 + 唤醒已有实例 | 本地锁文件 + 唤醒已有窗口 |
| 主窗口外壳 (`vox-app`) | 透明标题栏、红绿灯 `point(14,15)`、侧栏左留白 `78px`、`⌘Q/⌘W` | 透明一体化标题栏、侧栏左上品牌标识、右上 `138px` 原生控制框、`Ctrl+Q/Ctrl+W` |
| GUI 子系统 (`voxdock/src/main.rs`) | 标准 `.app` 启动 | Release 下启用 `#![windows_subsystem = "windows"]` |

> Windows FFI 均直接通过 `#[link(name = "user32")]` / `#[link(name = "kernel32")]` 声明，不引入额外 Cargo 依赖，确保 `--locked` 离线构建稳定。

---

## 6. 数据持久化（`vox-store`）

使用内嵌 SQLite（`rusqlite` `bundled`）持久化两类核心数据：
- `dictation_history`：保存听写结果、所用模型 ID、音频时长（ms）与时间戳，支持分页读取、单条删除与统计汇总（总字数、WPM、节省时长）。
- `hotwords`：保存用户个人词典词条（原词 / 目标词），在听写后处理阶段通过 `vox-engine/src/rules.rs` 执行替换。

---

## 7. 质量门禁、CI 与跨平台打包

### 本地门禁与 GitHub Actions
`.github/workflows/ci.yml` 在 `macos-14` 与 `windows-latest` 双平台矩阵运行：
1. `cargo xtask ci`：依次执行 `check-loc`（所有手写 `.rs` `≤ 500` 行，0 豁免）、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`。
2. `cargo build --locked --release --bin vox-worker --bin voxdock`：验证双二进制 Release 构建。

### 打包命令（`xtask`）
- **macOS**：`cargo xtask bundle-macos [--install] [--dmg] [--adhoc] [--identity NAME]`
  - 产出 `dist/VoxDock.app`（内置 `voxdock` 与同级 `vox-worker`、`Info.plist`、`voxdock.icns`），默认自动检测钥匙串中的 `"VoxDock Local"` 证书签名（保持辅助功能/输入监控权限跨构建不失效），支持 `--adhoc` 显式 ad-hoc 签名与 `--dmg` 镜像打包。
- **Windows**：`cargo xtask bundle-windows [--cuda] [--zip]`
  - 产出 `dist/VoxDock-windows/`（内置 `voxdock.exe`、`vox-worker.exe` 与运行说明），可选 `--cuda` 编译 CUDA 特性、`--zip` 生成压缩分发包。
