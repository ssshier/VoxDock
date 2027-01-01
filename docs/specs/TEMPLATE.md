# Feature Spec: <功能名称>

- **日期**：YYYY-MM-DD
- **状态**：Draft / Approved / Implemented

---

## 1. 目标与非目标

### Goals
- 明确本次要解决的核心问题、可验证目标及延迟/稳定性指标。

### Non-Goals
- 明确不做范围，确保不违背 `docs/PRODUCT.md` 中的极简纯离线定位。

---

## 2. 接口与协议变更

- **领域类型与配置（`vox-core`）**：新增或调整的结构体、枚举与默认值。
- **Worker IPC（`vox-core/src/ipc.rs`）**：仅末尾追加并保持 `#[serde(default)]` 向后兼容。
- **平台适配（`vox-os` / `vox-app`）**：同步考虑 macOS 与 Windows 行为及回退路径。
- **持久化与本地文件（`vox-store` / `vox-models`）**：SQLite Schema 迁移或 `~/.VoxDock/` 目录变更。

---

## 3. 模块归属与文件预算（≤ 500 行/文件）

| Crate | 文件路径 | 职责说明 | 预计行数 |
|---|---|---|---:|
| `vox-core` | `crates/vox-core/src/...` | | |
| `vox-engine` | `crates/vox-engine/src/...` | | |
| `vox-worker` | `crates/vox-worker/src/...` | | |
| `vox-app` | `crates/vox-app/src/...` | | |
| `vox-i18n` | `crates/vox-i18n/locales/...` | `zh-CN` 与 `en-US` 同步键 | |

---

## 4. 验收测试矩阵

| 编号 | 层级 | 测试场景与前置条件 | 期望断言 |
|---|---|---|---|
| T1 | 单元测试 | | |
| T2 | 集成 / 契约测试 | | |
| T3 | 跨平台 / 双主题验证 | macOS / Windows、Light / Dark、中英文 | `cargo xtask ci` 全绿 |
