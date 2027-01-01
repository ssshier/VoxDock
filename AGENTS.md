# AGENTS.md — VoxDock 开发与协作规范

> 本文件是 `/Users/zekee/mywork/VoxDock` 仓库的权威工程约束。任何功能改动、重构与文档更新均须以当前代码与本文件为准。

---

## 1. 项目定位与当前架构

**VoxDock（声坞）** 是一款极简、纯本地离线的跨平台桌面语音输入工具（macOS / Windows），采用 **Rust Edition 2024 + `gpui-kit 1.1.0`** 构建。

- **核心链路**：全局热键 / 悬浮球触发 → `cpal` 16kHz 单声道录音 → 独立子进程 `vox-worker` 执行本地 ASR（TinyASR / Qwen3-ASR）与可选本地微调 LLM 纠错排版（Qwen3 GGUF）→ 剪贴板快照保护并自动粘贴至前台应用。
- **隐私边界**：零云端推理、零遥测、零账号体系；除用户在模型中心手动触发的权重下载外，运行期不发起任何网络请求。
- **4 页面极简工作台 + 4 步可跳过新手引导**：
  1. `Dictation`（听写与输入，`⌘/Ctrl+1`）
  2. `Dictionary`（个人词典 / 热词，`⌘/Ctrl+2`）
  3. `Models`（模型中心，`⌘/Ctrl+3`）
  4. `Settings`（系统设置，`⌘/Ctrl+4` 或 `⌘/Ctrl+,`）

### Workspace Crate 列表（共 11 个 Crate）

| Crate | 职责 |
|---|---|
| `vox-core` | 领域类型、配置结构（含 `onboarding_completed`）、状态机、错误类型与 Worker IPC 协议 |
| `vox-i18n` | Fluent (`zh-CN` / `en-US`) 双语本地化与键对齐校验 |
| `vox-store` | SQLite 持久化（听写历史、个人热词表、Schema 迁移） |
| `vox-audio` | `cpal` 麦克风采集、重采样、能量 VAD 与 WAV 编解码 |
| `vox-os` | 跨平台系统集成（macOS / Windows 全局热键、剪贴板快照与粘贴、托盘、非抢焦浮层、权限拖动引导、单实例） |
| `vox-models` | 模型清单（`models/manifest.toml`）、硬件后端探测（Metal / CUDA / CPU）与断点续传下载器 |
| `vox-worker` | 独立推理子进程（NDJSON stdio IPC）：TinyASR、Qwen3-ASR (`0.6B`/`1.7B`)、Candle Qwen3 GGUF 精修 |
| `vox-engine` | 会话编排、Worker 生命周期监管（Supervisor）与热词替换引擎 |
| `vox-app` | `gpui-kit` 主窗口、跨平台 Header（macOS 红绿灯 / Windows 右上控制框）、原生控件库、4 页面视图、新手引导与悬浮层 |
| `voxdock` | 桌面入口二进制（含 Windows GUI 子系统配置与资源绑定） |
| `xtask` | 本地质量门禁与跨平台打包脚本（CI、LOC 检查、macOS `.app`/`.dmg`、Windows 便携包） |

---

## 2. 权威文档索引

| 文档 | 内容 |
|---|---|
| `README.md` | 项目概览、目录结构、快速构建与双平台打包入口 |
| `docs/PRODUCT.md` | 产品定位、页面结构、新手引导、交互链路、模型目录与明确非目标 |
| `docs/ENGINEERING_SPEC.md` | 11-Crate 架构、Worker IPC 隔离、UI 分层、macOS/Windows 平台适配与 CI/打包规范 |
| `docs/DESIGN_SYSTEM.md` | macOS Tahoe & Windows 11 Fluent 设计令牌、跨平台 Header、控件分层原语与极简悬浮层规范 |
| `docs/specs/TEMPLATE.md` | 新功能轻量规格模板 |

---

## 3. 硬性质量门禁（提交/交付前必过）

1. **单文件行数上限（零豁免）**：所有手写 `.rs` 文件必须 `≤ 500` 行（`xtask/loc_baseline.txt` 保持 0 豁免）。超过前先按职责拆分模块。
2. **零编译与 Clippy 警告**：`cargo clippy --workspace --all-targets -- -D warnings` 必须 0 警告。
3. **测试全绿**：`cargo test --workspace` 全通过，核心逻辑变更须同步补充单元测试或契约测试。
4. **双语 100% 键对齐**：`crates/vox-i18n/locales/zh-CN/main.ftl` 与 `en-US/main.ftl` 键集合必须完全一致，视图层禁止硬编码可见文案与十六进制色值。
5. **跨平台编译安全**：修改平台相关代码（`vox-os`、`vox-engine`、`vox-models`、`vox-app`、`voxdock`）时，保持 `#[cfg(target_os = "macos")]`、`#[cfg(target_os = "windows")]` 与 fallback 分支完整，不引入破坏 `--locked` 离线构建的无必要依赖。
6. **Git 操作纪律**：除非用户明确指令，禁止执行 `git commit` 或 `git push`。

---

## 4. 常用命令（`cargo xtask`）

```bash
# 完整本地 CI（LOC 检查 + clippy -D warnings + 全量测试）
cargo xtask ci

# 单独检查单文件行数门禁
cargo xtask check-loc

# 打包 macOS .app（可选 --install / --dmg / --adhoc / --identity NAME）
cargo xtask bundle-macos

# 打包 Windows 便携目录（可选 --cuda / --zip）
cargo xtask bundle-windows --zip
```

> **macOS 本地重启提示**：重新打包 `dist/VoxDock.app` 后，可在本地终端执行：
> `pkill -x voxdock; open /Users/zekee/mywork/VoxDock/dist/VoxDock.app`
