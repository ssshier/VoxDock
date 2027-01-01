# VoxDock 设计规范（Tonal Borderless Workbench · `gpui-kit`）

> **版本**：`v0.1.0`  
> **核心语言**：少线条色阶分层（Tonal Surfaces）+ 单一电光蓝强调色 + 极简无文字悬浮层  
> **源码事实源**：
> - 主题令牌：`crates/vox-app/src/theme/tokens.rs`
> - 外壳布局：`crates/vox-app/src/app_shell.rs`
> - 品牌与图标：`crates/vox-app/src/components/{brand_mark.rs, nav_icons.rs}`、`assets/icons/`、`crates/vox-os/src/tray.rs`
> - 听写视图：`crates/vox-app/src/views/dictation/{mod.rs, stats.rs, polish_bar.rs, history.rs, hotwords.rs}`
> - 非抢焦悬浮层：`crates/vox-app/src/overlay/{mod.rs, floating_orb.rs}`、`crates/vox-app/src/components/waveform.rs`

---

## 1. 设计原则

1. **少线条、色阶分层（Tonal Surfaces over Borders）**：
   - 通过清晰的明度层级（外框 `bg_sidebar` → 主画布 `bg_canvas` → 卡片 `bg_surface` → 内嵌控件 `control_track`）建立视觉层次，避免冗余 `1px` 分割线与硬边框。
   - 仅在选中高亮（`accent_border`）或错误提示框上使用克制的语义描边。
2. **中性骨架 + 单一电光蓝强调色**：
   - 完整支持 **Light（冰蓝冷灰）** 与 **Dark（黑曜石）** 双主题。
   - 全站统一使用电光蓝强调色（浅色 `#0169CC`，深色 `#3B82F6` / `#2563EB`）；录音红、成功绿、警告琥珀、危险红仅用于真实状态反馈。
3. **三区一体化外壳 + 四角倒角画布**：
   - 顶栏（`42px`）、左侧图标轨（`60px`）与右/底 `12px` 留白共享 `bg_sidebar`，主内容区（`bg_canvas`）以四角统一 `14px` 圆角嵌入其中。
4. **浮层零文字干扰**：
   - 桌面悬浮胶囊与悬浮球移除一切多余文案、模式标签与计时数字，仅通过形状、色彩、声波与微动效传达状态，且永不抢占前台焦点。

---

## 2. 色彩系统（`VoxPalette`）

所有颜色由 `crates/vox-app/src/theme/tokens.rs` 统一导出，视图代码禁止硬编码色值。

### 2.1 表面与文字令牌

| 语义令牌 | Light | Dark | 用途 |
|---|---|---|---|
| `bg_sidebar` | `#EDF2F7` | `#0B0B0E` | 顶栏、左侧图标轨及主画布右/底外框底色 |
| `bg_canvas` | `#F3F6FA` | `#111114` | 主工作台内容画布底色、卡片内嵌文本气泡底色 |
| `bg_surface` | `#FFFFFF` | `#18181C` | KPI 卡片、控制卡、历史卡、模型与设置卡片底色 |
| `bg_elevated` | `#F8FAFC` | `#202026` | 悬停抬升底色 |
| `bg_hover` | `rgba(15,23,42,0.04)` | `rgba(255,255,255,0.05)` | 顶栏图标钮、侧栏导航项悬停底色 |
| `bg_active` | `rgba(1,105,204,0.09)` | `rgba(59,130,246,0.13)` | 侧栏当前激活项、预设选中项淡蓝底色 |
| `control_track` | `#E8EEF5` | `#212127` | 次要按钮、状态胶囊、分段轨道与进度底轨 |
| `fg_primary` | `#18181B` | `#F4F4F5` | 主标题、正文、激活项文字 |
| `fg_secondary` | `#52525B` | `#A1A1AA` | 副标题、次级说明、默认图标色 |
| `fg_muted` | `#8E8E93` | `#71717A` | 占位提示、弱信息文案 |
| `border_subtle` | `rgba(15,23,42,0.04)` | `rgba(255,255,255,0.03)` | 极微弱发丝边 |
| `border_default` | `rgba(15,23,42,0.08)` | `rgba(255,255,255,0.07)` | 弹窗外框与次级确认框轮廓 |

### 2.2 强调色与语义状态色

| 语义令牌 | Light | Dark | 用途 |
|---|---|---|---|
| `accent` | `#0169CC` | `#3B82F6` | 激活导航图标、KPI 数值、处理态谐波 |
| `accent_fill` | `#0169CC` | `#2563EB` | 主操作按钮、激活开关底色 |
| `accent_border` | `rgba(1,105,204,0.33)` | `rgba(59,130,246,0.40)` | 高亮语义描边 |
| `on_accent` | `#FFFFFF` | `#FFFFFF` | 实心强调按钮文字与图标 |
| `recording` | `#DC2626` | `#F87171` | 录音呼吸点、实时录音波形 |
| `success` | `#15803D` | `#4ADE80` | 引擎就绪、权限已授权、完成态对勾 |
| `warning` | `#B45309` | `#FBBF24` | 权限待授权、模型未就绪提示 |
| `danger` | `#B91C1C` | `#EF4444` | 删除操作与错误提示 |

---

## 3. 字阶规范（`typo`）

全端采用系统原生无衬线字体，收敛为 8 档语义字阶（`tokens.rs::typo`）：

| 常量 | 字号（px） | 用途 |
|---|---:|---|
| `PAGE_TITLE` | `20.0` | 模块页标题 |
| `HERO_VALUE` | `20.0` | 听写页 3 列 KPI 核心数值 |
| `SECTION_TITLE` | `14.0` | 卡片分区主标题 |
| `BODY` | `13.5` | 顶栏标题、识别结果正文 |
| `UI` | `13.0` | 主操作按钮、列表项标题 |
| `META` | `12.0` | 次级说明、历史记录正文 |
| `CAPTION` | `11.0` | 状态胶囊、快捷键芯片、模型元信息 |
| `BADGE` | `10.0` | 微标签与快捷键后缀 |

---

## 4. 品牌标识与 Lucide 图标体系

- **应用图标（`assets/icons/`）**：6 柱圆角声波（青蓝至电光蓝渐变），第 4 柱顶部融合四角 AI 星芒，导出 `voxdock.icns`、`voxdock.ico`、`voxdock-icon-{1024,512,256}.png` 与内嵌单色 `voxdock/mark.svg`。
- **系统托盘图标（`crates/vox-os/src/tray.rs`）**：`44×44`（`4×4` 超采样抗锯齿）六柱星芒图标；macOS 使用 Template Image 自动适配浅/深色菜单栏，Windows / Linux 使用高对比电光蓝 `#3B82F6`。
- **左侧 4 项导航图标（`components/nav_icons.rs`，基于 `gpui_kit::assets::AllAssets` Lucide SVG）**：
  - 听写与输入：`icons/mic.svg`
  - 个人词典：`icons/book-open.svg`
  - 模型中心：`icons/box.svg`
  - 系统设置：`icons/settings.svg`（底部固定）

---

## 5. 窗口外壳与核心页面布局

### 5.1 跨平台主窗口外壳（`1220×780`）
- **顶栏（`42px`，`bg_sidebar`）**：
  - 左侧留白按平台自适应：macOS `pl(80px)` 避让透明标题栏红绿灯（`point(14, 15)`）；Windows / Linux 采用原生标题栏，顶栏左留白 `pl(16px)`。
  - 左侧内容：`24×24` 品牌标识 + `VoxDock` + 引擎状态/当前模型胶囊；右侧：`globe.svg` 双语切换 + `sun/moon.svg` 主题切换。
- **左侧图标轨（`60px`，`bg_sidebar`）**：顶部 3 个 `40×40` 圆角图标钮 + 底部 1 个设置图标钮。
- **主画布（`bg_canvas`，`rounded(14px)`）**：右/底 `12px` 外边距，内容区内边距 `px(28px) pt(22px) pb(28px)`，卡片间距 `16px`。

### 5.2 听写与输入页（`views/dictation/mod.rs`）
采用全宽流式分层，彻底消除右栏挤压与左下留白：
1. **3 列等宽 KPI 条**（`语音输入速度`、`预计节省时间`、`累计成文字数`）。
2. **并排等高双控制卡**（`全局听写快捷键` `flex_1` + `本地精修引擎` `w(340px)`）。
3. **全宽最新识别结果卡** + **全宽听写历史流**。

---

## 6. 极简非抢焦悬浮层与动效规范

动效驱动位于 `app_shell.rs`：浮层可见或悬浮球处于活动态时自动切换为 **`16ms`（~60fps）** 刷新，待机态回落至 `40ms` 节电。

| 浮层 | 尺寸 / 形态 | 状态视觉表现（零文字） |
|---|---|---|
| **悬浮语音胶囊**（`overlay/mod.rs`） | `204×38` 全圆角深色浮层 | **录音**：`[×]` + 呼吸红点 + 11 柱钟形包络 EMA 平滑声波 + `[✓]`<br>**处理**：`[×]` + 7 柱蓝色正弦谐波律动<br>**完成**：居中绿色 `[✓]` 闪现 `650ms` 后收起 |
| **可拖拽悬浮球**（`overlay/floating_orb.rs`） | 单层 `46px` 圆形深色浮层 + 外圈光晕 | **待机**：居中 `20px` 单色 `voxdock/mark.svg`<br>**录音**：音量响应外环光晕 + 5 柱红色 EMA 实时声波<br>**处理**：3 点谐波律动 |

---

## 7. 双语与视觉验收要求

- 所有可见文案走 `vox-i18n`（`zh-CN` / `en-US` 100% 键对齐，单测强制校验）。
- 每次 UI 改动须在 Light / Dark 双主题下检查圆角边缘、卡片对齐与长文本换行。
- 快捷键保持跨平台一致：`⌘/Ctrl+1..4` 切换页面、`⌘/Ctrl+,` 打开设置、`Esc` 取消当前听写。
