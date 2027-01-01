# VoxDock 设计规范（macOS Native Tahoe & Windows 11 Fluent · `gpui-kit`）

> **版本**：`v0.1.0`  
> **核心语言**：Apple 原生分层美学（Journal / Shortcuts 暖色表面 + 浮动毛玻璃工具栏）× Windows 11 Fluent 一体化标题栏兼容 + 严格控件职责分层 + 极简无文字悬浮层  
> **源码事实源**：
> - 主题令牌：`crates/vox-app/src/theme/tokens.rs`
> - 外壳与跨平台 Header：`crates/vox-app/src/lib.rs`、`crates/vox-app/src/app_shell.rs`、`crates/vox-app/src/app_chrome.rs`、`crates/vox-app/src/components/window_controls.rs`
> - 通用原生控件：`crates/vox-app/src/components/{controls.rs, status_pill.rs, brand_mark.rs, nav_icons.rs}`
> - 核心视图：`crates/vox-app/src/views/{dictation/, models/, settings/, onboarding/}`
> - 非抢焦悬浮层：`crates/vox-app/src/overlay/{mod.rs, floating_orb.rs}`、`crates/vox-app/src/components/waveform.rs`

---

## 1. 核心设计原则

1. **暖色原生表面与克制阴影（Native Tahoe Surfaces）**：
   - 浅色模式采用微暖石膏画布（`#FAF9F8`）与浅暖灰侧边栏（`#F2F1EF`），纯白卡片（`#FFFFFF`）配 `1px` 发丝边（`border_subtle`）与轻盈 `shadow_sm()`；深色模式采用原生碳灰分层（`#141416` → `#1C1C1E` → `#222225`）。
   - 顶部工具栏采用半透明毛玻璃胶囊（`glass_bg` + `glass_border` + `shadow_sm()`），与内容区控件清晰区分。
2. **严格的控件语义分层（Status vs. Button vs. Switch vs. Primary CTA）**：
   - **只读状态徽章（`render_status_pill`）**：`20px` 高、`6px` 圆角、浅色语义底（绿/蓝/琥珀/中性）+ `5.5px` 状态圆点 + 语义文字，绝不与按钮混淆。
   - **次级可点击按钮（`render_secondary_button`）**：`28px` 高、`8px` 圆角、纯白表面底（`bg_surface`）+ `1px` 默认边框（`border_default`）+ `shadow_sm()`，悬停微沉至 `bg_elevated`。
   - **已选中/当前使用指示器（`render_active_indicator`）**：`28px` 高、`8px` 圆角、浅蓝底（`badge_accent_bg`）+ `accent_border` + `✓` 图标 + 蓝字，不再使用刺眼的实心蓝块。
   - **布尔开关（`render_native_switch`）**：`34×20px` 胶囊滑轨（开启 `accent_fill` / 关闭 `switch_track_off`）+ `16×16px` 纯白圆钮（`switch_thumb`），用于所有二元开关（`AI 纠错排版`、`自动上屏`、`显示悬浮球`）。
   - **主操作按钮（Primary CTA）**：实心系统蓝（Light `#007AFF` / Dark `#0A84FF`），每个页面或区块严格控制在 **至多 1 个**（如 `开始听写`、`预热当前 ASR`、`添加热词`）。
3. **信息去重与单动作清晰度**：
   - 运行态信息只在「顶部摘要栏」与「对应模型行」展示，不在分组卡片标题栏重复堆砌 `运行中 · <model_id>` 徽章。
   - 未安装的模型行仅展示单一的 `下载模型` 按钮（配下载图标），不并排显示尚未可用的 `设为默认`；下载过程中行内直接展示进度条。
4. **macOS 与 Windows 视觉一等兼容**：
   - 双平台均采用 `appears_transparent: true` 一体化无割裂标题栏：macOS 左上角避让红绿灯，Windows/Linux 左上角展示品牌标识、最右上角原生尺寸集成 `— / ☐(❐) / ✕` 窗口控制框并支持 Snap Layouts。
5. **浮层零文字干扰**：
   - 桌面悬浮胶囊与悬浮球不显示多余文案与计时数字，仅通过形状、色彩、声波与微动效传达状态，且永不抢占前台焦点。

---

## 2. 色彩系统（`VoxPalette`）

所有颜色由 `crates/vox-app/src/theme/tokens.rs` 统一导出，视图代码禁止硬编码色值。

### 2.1 表面、边框与文字令牌

| 语义令牌 | Light | Dark | 用途 |
|---|---|---|---|
| `bg_sidebar` | `#F2F1EF` | `#1C1C1E` | `228px` 左侧边栏底色 |
| `bg_sidebar_active` | `rgba(0,0,0,0.063)` | `rgba(255,255,255,0.102)` | 侧边栏当前导航选中项底色 |
| `bg_canvas` | `#FAF9F8` | `#141416` | 主工作台内容画布与内嵌列表行底色 |
| `bg_surface` | `#FFFFFF` | `#222225` | 卡片、原生次级按钮、模态窗底色 |
| `bg_elevated` | `#F5F4F2` | `#2C2C30` | 次级按钮与列表项悬停抬升底色 |
| `bg_hover` | `rgba(0,0,0,0.039)` | `rgba(255,255,255,0.063)` | 侧栏导航项与 Windows 窗口按钮悬停底色 |
| `bg_active` | `rgba(0,122,255,0.078)` | `rgba(10,132,255,0.141)` | 当前激活模型行浅蓝底色 |
| `control_track` | `#ECECEB` | `#2C2C30` | 分段器轨道、进度条底轨、热词标签底色 |
| `glass_bg` | `rgba(255,255,255,0.91)` | `rgba(44,44,48,0.90)` | 顶部浮动毛玻璃胶囊底色 |
| `glass_border` | `rgba(0,0,0,0.086)` | `rgba(255,255,255,0.118)` | 顶部浮动毛玻璃胶囊描边 |
| `backdrop` | `rgba(29,29,31,0.322)` | `rgba(0,0,0,0.549)` | 新手引导模态遮罩层 |
| `fg_primary` | `#1D1D1F` | `#F5F5F7` | 主标题、正文、按钮主文案 |
| `fg_secondary` | `#6E6E73` | `#AEAEB2` | 副标题、说明文案、次级图标 |
| `fg_muted` | `#8E8E93` | `#8E8E93` | 分组标题、占位提示、时间戳 |
| `border_subtle` | `rgba(0,0,0,0.051)` | `rgba(255,255,255,0.071)` | 卡片外框、侧栏分割线、列表分隔线 |
| `border_default` | `rgba(0,0,0,0.110)` | `rgba(255,255,255,0.133)` | 原生次级按钮描边、快捷键芯片边框 |

### 2.2 强调色、语义徽章、开关与窗口控制色

| 语义令牌 | Light | Dark | 用途 |
|---|---|---|---|
| `accent` / `accent_fill` | `#007AFF` | `#0A84FF` | 系统蓝强调色、唯一主操作按钮、Switch 开启轨 |
| `accent_border` | `rgba(0,122,255,0.333)` | `rgba(10,132,255,0.40)` | 激活行、`✓ 当前使用` 指示器与选中芯片描边 |
| `on_accent` | `#FFFFFF` | `#FFFFFF` | 主按钮与关闭红底上的文字/图标色 |
| `recording` / `danger` | `#FF3B30` | `#FF453A` | 录音红点/波形、错误边框、删除悬停 |
| `success` | `#28A745` | `#30D158` | 引擎就绪、已下载、权限已授权 |
| `warning` | `#D97706` | `#FFD60A` | 权限待授权、热键未激活 |
| `badge_success_bg` | `rgba(52,199,89,0.118)` | `rgba(48,209,88,0.149)` | 成功状态徽章浅底 |
| `badge_accent_bg` | `rgba(0,122,255,0.094)` | `rgba(10,132,255,0.165)` | 运行中徽章与 `✓ 当前使用` 浅蓝底 |
| `badge_warning_bg` | `rgba(255,149,0,0.118)` | `rgba(255,214,10,0.141)` | 警告状态徽章浅底 |
| `badge_neutral_bg` | `rgba(0,0,0,0.043)` | `rgba(255,255,255,0.078)` | 待机/未适用徽章中性浅底 |
| `switch_track_off` | `rgba(0,0,0,0.110)` | `rgba(255,255,255,0.157)` | 原生 Switch 关闭态滑轨底色 |
| `switch_thumb` | `#FFFFFF` | `#FFFFFF` | 原生 Switch 圆形滑块 |
| `win_close_hover` | `#E81123` | `#E81123` | Windows 11 右上角关闭按钮悬停红 |

### 2.3 Shortcuts 风格多彩圆角瓦片令牌

| 语义令牌 | Light | Dark | 用途 |
|---|---|---|---|
| `card_indigo` | `#8A8BF4` | `#6366E8` | 侧边栏「听写概览」Journal 风格摘要卡 |
| `card_blue` | `#4B6BF5` | `#3B5BDB` | 听写页 KPI 瓦片（语速） |
| `card_coral` | `#FF7E67` | `#E0604A` | 听写页 KPI 瓦片（节省时间） |
| `card_amber` | `#F5B800` | `#D99B00` | 听写页 KPI 瓦片（累计字数） |
| `card_slate` | `#8C94A0` | `#5A616E` | 备用中性多彩瓦片 |
| `card_badge_bg` | `rgba(255,255,255,0.22)` | `rgba(255,255,255,0.157)` | 瓦片左上角圆形图标底 |
| `card_on_color` / `_muted` | `#FFFFFF` / `86%` | `#FFFFFF` / `80%` | 彩色瓦片文字与副标题 |

---

## 3. 字阶规范（`typo`）

全端采用系统原生无衬线字体，收敛为 8 档语义字阶（`tokens.rs::typo`）：

| 常量 | 字号（px） | 用途 |
|---|---:|---|
| `PAGE_TITLE` | `22.0` | 主 Header 页面大标题 |
| `HERO_VALUE` | `24.0` | 听写页多彩 KPI 瓦片核心数值 |
| `SECTION_TITLE` | `15.0` | 卡片分区主标题 |
| `BODY` | `13.5` | 识别结果正文、引导页正文 |
| `UI` | `13.0` | 导航项、主操作按钮、列表项主标题 |
| `META` | `12.0` | 卡片副说明、Switch 标签、错误提示 |
| `CAPTION` | `11.0` | 状态徽章、次级按钮、顶部毛玻璃胶囊、模型元信息 |
| `BADGE` | `10.0` | 微标签与快捷键角标 |

---

## 4. 跨平台窗口外壳与 Header 规范（`1220×780`）

主窗口采用「`228px` 左侧边栏 + 右侧主画布」两栏结构，双平台均开启透明标题栏（`appears_transparent: true`）：

### 4.1 左侧边栏（`228px`，`bg_sidebar`）
- **顶部条（`48px`，`WindowControlArea::Drag`）**：
  - **macOS**：`pl(78px)` 避让红绿灯（`point(14, 15)`），右侧放置 `30×30px` 毛玻璃星芒按钮（随时重开新手引导）。
  - **Windows / Linux**：`px(14px)`，左侧展示白底圆角方框彩色双胶囊 V 图标（`voxdock/mark-color.png`，视觉重心补偿 `+32px` 至 `y=512`）+ `VoxDock` 品牌标题，右侧放置星芒按钮。应用图标、新手引导欢迎图标与菜单栏托盘图标统一采用同源双胶囊 V 轮廓（托盘单色版采用 `760×760` 紧凑比例与系统状态栏视觉等大）。
- **听写概览卡**：Journal 风格 `card_indigo` 圆角卡（`rounded(18px)`），展示累计字数与纯本地离线运行说明，点击直达听写页。
- **分组导航**：`工作台`（听写与输入 + 历史计数、个人词典 + 热词计数）与 `资源与配置`（模型中心、系统设置），每项 `34px` 高、`10px` 圆角、采用系统蓝 Lucide 图标。

### 4.2 主区域顶部 Header（`52px`）
- **左侧**：`pl(28px)` 页面大标题（`PAGE_TITLE`，22px Bold），占满弹性空间并绑定 `WindowControlArea::Drag` 支持拖拽。
- **右侧毛玻璃工具栏**：`30px` 高圆角毛玻璃胶囊依次为「引擎状态/当前模型」（点击直达模型中心）、「中/EN 切换」、「浅/深主题切换」。
- **平台差异对齐**：
  - **macOS**：工具栏右侧留白 `pr(28px)`，与下方内容区右边距严格对齐。
  - **Windows / Linux**：工具栏右侧间隔 `12px` → `1×18px` 细竖分割线（`border_subtle`）→ 最右上角紧贴窗口边缘的 `138×52px` Windows 11 窗口控制框（`46px` 最小化 `—`、`46px` 最大化/还原 `☐`/`❐`、`46px` 关闭 `✕`），分别绑定 `WindowControlArea::Min / Max / Close`，悬停最大化按钮自动支持 Windows 11 Snap Layouts。

---

## 5. 核心控件原语与页面布局

### 5.1 通用控件原语（`components/controls.rs` & `status_pill.rs`）

| 控件函数 | 尺寸与圆角 | 视觉特征 | 适用场景 |
|---|---|---|---|
| `render_status_pill` | `h(20px)` / `r(6px)` | 浅语义底 + `5.5px` 圆点 + 语义文字 | 已下载、运行中、已授权、待授权、延时标签 |
| `render_secondary_button` | `h(28px)` / `r(8px)` | 白底 `bg_surface` + `1px` `border_default` + `shadow_sm()` + 可选图标 | 下载模型、设为默认、重新检测、在访达中显示、前往授权、复制 |
| `render_active_indicator` | `h(28px)` / `r(8px)` | 浅蓝底 `badge_accent_bg` + `accent_border` + `✓` + 蓝字 | 当前使用（不可再点的主选中态） |
| `render_native_switch` | `34×20px` 胶囊 + `16px` 滑块 | 开启 `accent_fill` / 关闭 `switch_track_off` + 纯白滑块 | AI 纠错排版、自动上屏、显示悬浮球 |

### 5.2 核心页面与 4 步可跳过新手引导
- **听写与输入页（`views/dictation/mod.rs`）**：3 列 Shortcuts 风格多彩圆角 KPI 瓦片 → 并排等高双控制卡（全局热键卡 `flex_1` + 本地精修引擎卡 `340px`）→ 全宽最新识别结果卡 → 全宽听写历史流。
- **模型中心页（`views/models/{mod,model_hub}.rs`）**：顶部精简运行态摘要栏（唯一实心蓝主按钮 `预热当前 ASR`）→ 语音识别模型组卡 & 自定义润色微调模型组卡（标题栏右侧为原生 Switch，无冗余状态胶囊；行内按「当前使用 / 下载模型 / 设为默认」三态互斥呈现，下载中展示行内进度条）。
- **系统设置页（`views/settings/mod.rs`）**：系统权限检查卡片（可见时每 1 秒自动轮询刷新；顶部提供白底次级按钮 `在访达中显示应用` / `重新检测`，每条权限行在未授权时显示系统蓝主按钮 `请求授权`，已授权时显示白底次级按钮 `打开设置`）→ 运行时设置卡片（原生 Switch：`显示悬浮球`）→ 新手引导入口卡片。
- **4 步可跳过新手引导（`views/onboarding/{mod,steps_intro,steps_setup}.rs`）**：居中模态卡（`backdrop` 遮罩），覆盖 **欢迎（彩色双胶囊 V 品牌徽标）→ 拖动授权引导（支持原生麦克风弹窗、一键打开访达与系统设置并 1 秒实时轮询权限状态）→ 模型下载与选择 → 快捷键上手**，任意步骤均可点击「跳过引导」，完成后写入 `onboarding_completed`，且可随时从侧边栏或系统设置重新唤起。

---

## 6. 极简非抢焦悬浮层与动效规范

动效驱动位于 `app_shell.rs`：浮层可见或悬浮球处于活动态时自动切换为 **`16ms`（~60fps）** 刷新，待机态回落至 `40ms` 节电。

| 浮层 | 尺寸 / 形态 | 状态视觉表现（零文字） |
|---|---|---|
| **悬浮语音胶囊**（`overlay/mod.rs`） | `204×38` 全圆角深色浮层 | **录音**：`[×]` + 呼吸红点 + 11 柱钟形包络 EMA 平滑声波 + `[✓]`<br>**处理**：`[×]` + 7 柱蓝色正弦谐波律动<br>**完成**：居中绿色 `[✓]` 闪现 `650ms` 后收起 |
| **可拖拽悬浮球**（`overlay/floating_orb.rs`） | 单层 `46px` 圆形浮层（待机白底 `rgba(0xFFFFFFF7)` + 轻阴影；活动态深色浮层 + 外圈光晕） | **待机**：居中 `26px` 彩色双胶囊 V 图标（`voxdock/mark-color.png`）<br>**录音**：音量响应外环光晕 + 5 柱红色 EMA 实时声波<br>**处理**：3 点谐波律动 |

---

## 7. 双语与视觉验收要求

- 所有可见文案走 `vox-i18n`（`zh-CN` / `en-US` 100% 键对齐，单测强制校验），视图层零硬编码色值与可见文案。
- 每次 UI 改动须在 Light / Dark 双主题下检查圆角边缘、卡片对齐、按钮/徽章层级对比与长文本换行。
- 快捷键保持跨平台一致：`⌘/Ctrl+1..4` 切换页面、`⌘/Ctrl+,` 打开设置、`Esc` 取消当前听写或关闭引导。
