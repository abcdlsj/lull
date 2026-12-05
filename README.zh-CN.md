<p align="center">
  <img src="assets/icon/appicon.svg" width="112" alt="Lull 图标">
</p>

<h1 align="center">Lull</h1>

<p align="center">
  <b>一款安静、克制、真正防打扰的 macOS 护眼助手。</b><br>
  基于 Rust、macOS 原生框架与按需加载的 Tauri v2 视图构建。
</p>

<p align="center">
  <a href="README.md"><img src="https://img.shields.io/badge/English-52525b?style=for-the-badge" alt="English"></a>
  <a href="README.zh-CN.md"><img src="https://img.shields.io/badge/%E7%AE%80%E4%BD%93%E4%B8%AD%E6%96%87-141416?style=for-the-badge" alt="简体中文"></a>
</p>

<p align="center">
  <a href="https://github.com/abcdlsj/lull/releases/latest">
    <img src="https://img.shields.io/github/v/release/abcdlsj/lull?style=flat-square&color=141416&labelColor=27272a" alt="最新版本">
  </a>
  <a href="https://github.com/abcdlsj/lull/releases">
    <img src="https://img.shields.io/github/downloads/abcdlsj/lull/total?style=flat-square&color=141416&labelColor=27272a" alt="总下载量">
  </a>
  <img src="https://img.shields.io/badge/macOS-13%2B%20Apple%20Silicon-141416?style=flat-square&logo=apple&logoColor=white&labelColor=27272a" alt="macOS 13+ Apple Silicon">
  <img src="https://img.shields.io/badge/Rust-Tauri%20v2-141416?style=flat-square&logo=rust&logoColor=white&labelColor=27272a" alt="Rust + Tauri v2">
  <a href="https://github.com/abcdlsj/lull/actions/workflows/ci.yml">
    <img src="https://img.shields.io/github/actions/workflow/status/abcdlsj/lull/ci.yml?branch=main&style=flat-square&label=CI&labelColor=27272a" alt="CI 状态">
  </a>
  <a href="LICENSE">
    <img src="https://img.shields.io/github/license/abcdlsj/lull?style=flat-square&color=141416&labelColor=27272a" alt="MIT 协议">
  </a>
</p>

<p align="center">
  <a href="https://github.com/abcdlsj/lull/releases/latest">下载 macOS 安装包</a>
  &nbsp;·&nbsp;
  <a href="#核心特性">核心特性</a>
  &nbsp;·&nbsp;
  <a href="#界面预览">界面预览</a>
  &nbsp;·&nbsp;
  <a href="https://github.com/abcdlsj/lull/issues">问题反馈</a>
</p>

<p align="center">
  <code>brew install --cask abcdlsj/tap/lull</code>
</p>

<p align="center">
  <img src="assets/social/social-preview-2400x1260.png" width="840" alt="Lull — 面向 macOS 的 20-20-20 护眼休息提醒">
</p>

<p align="center">
  <img src="assets/social/demo.webp" width="840" alt="Lull 14 秒功能演示：休息遮罩、防肌肉记忆解锁、会议与投屏自动静默">
</p>

---

## 为什么做 Lull

市面上大多数护眼提醒软件，用久了往往会遇到两个问题：

1. **肌肉记忆秒关** — 固定位置的「跳过」按钮或一键 `Esc`，会让你在视线还没离开屏幕前就下意识关掉休息提醒。
2. **开会和投屏时突然弹屏** — 刚走进会议室接上投影，或在共享屏幕、静音开会时，突然弹出全屏锁屏遮罩非常尴尬。

Lull 专门解决这两个痛点，同时保持极致克制：**零音效、零打卡说教、零遥测上报，专注期间不常驻任何 WebView**。

---

## 界面预览

<table>
  <tr>
    <td width="50%" align="center">
      <img src="assets/screenshots/zh/settings-rhythm.png" alt="Lull 设置 - 护眼节律"><br>
      <sub><b>护眼节律与反习惯</b> — 清晰直观的参数调节，支持深/浅外观与中英文切换</sub>
    </td>
    <td width="50%" align="center">
      <img src="assets/screenshots/zh/settings-shield.png" alt="Lull 设置 - 防打扰"><br>
      <sub><b>智能防打扰</b> — 内置 48 组会议/投屏应用可搜索列表，支持直接拖拽 .app 添加全屏静默</sub>
    </td>
  </tr>
</table>

---

## 核心特性

### 真正能让你休息下来的护眼机制
- **20-20-20 护眼节律**：默认每 20 分钟远眺 20 秒、每 4 轮进入 3 分钟长休，并附带 5 套轮换的低对比度暗色呼吸引导主题。
- **自然离屏抵扣**：离开座位或停止操作达到阈值后自动归零计时，不会刚回到工位就立刻催你休息。
- **打字节奏缓冲**：不会在你敲代码或打字正顺时突然打断。仅统计击键频率（绝不记录按键内容），等待自然停顿后再进入休息。
- **顶部轻量预告胶囊**：休息前 15 秒静默浮现，支持 `⌘.` 一键顺延 2 分钟，不抢编辑器和中文输入法焦点。
- **有意识的解锁退出**：休息初期短暂隐藏退出入口，帮你真正把视线移向远处；确需中断时可通过随机字母序列（如 `K · P · M`）或长按 `Esc` 退出。

### 开箱即用的开会 / 投屏 / 全屏防打扰
- **硬件麦克风与摄像头监听**：基于 CoreAudio 与 CoreMediaIO 原生监听，自带 4 秒防抖（过滤短语音消息，真实通话自动静默）。
- **内置 48 组国内外会议、投屏与共享应用**：覆盖 **企业微信（独立会议进程 `wwmapp` 与无线投屏 `TCDApp`）**、**腾讯会议 / VooV**、**飞书 / Lark**、**钉钉**、**Zoom**、**Microsoft Teams**、**Slack**、**Discord**、**华为 WeLink / IdeaShare**、**巴可可立享 ClickShare**、**MAXHUB 传屏**、**乐播投屏**、**Chrome / Edge / Arc 网页共享横幅**、**OBS**、**Loom**、**ToDesk / 向日葵** 等——平时 IM 聊天窗挂在后台不会误触，真正开会或投屏时立即静默，且支持在设置页随时搜索查看。
- **陌生外接屏与镜像投屏保护**：检测到屏幕镜像、AirPlay 或未信任的外接大屏/投影仪时即时静默；工位和家里的常用显示器可一键设为「受信任工位屏」。
- **会后软着陆**：会议或投屏结束后自动留出 2.5 分钟缓冲期，方便整理纪要后再恢复提醒。
- **可视化拖拽全屏静默应用**：直接把任意 `.app`（如 Keynote、视频播放器、游戏）拖入设置页图标区，或点击 `+` 从「应用程序」选择；仅在这些应用进入全屏时自动静默，不影响平时全屏写代码或看网页。

### 极致轻量、安全且尊重隐私
- **极低内存占用（空闲 `< 15 MB`）**：专注时 0 个 WebView 常驻，仅在休息前按需拉起，结束后 3 秒自动销毁回收。
- **多屏与全屏 Space 友好**：覆盖全部显示器，不会触发 macOS 桌面切换动画，休息结束后自动将焦点交还给原应用。
- **双重兜底永不卡死**：独立 Rust 看门狗计时器 + 硬件级紧急逃生快捷键（`⌃⌥⌘⇧ + Esc` 连续按 3 次），极端情况下也能确保退出。
- **离线优先与零隐私收集**：无任何埋点统计、不录制音视频、不记录键码、字体全部本地打包。支持基于 Ed25519 签名校验的应用内平滑更新。

---

## 安装方式

1. 前往 [GitHub Releases](https://github.com/abcdlsj/lull/releases/latest) 下载最新的 `Lull-vX.Y.Z-aarch64.dmg`。
2. 将 **Lull.app** 拖入 **Applications（应用程序）** 文件夹并打开。
3. Lull 会安静地常驻在顶部菜单栏，点击图标即可打开「偏好设置」、信任工位显示器或随时预览微休效果。

> **macOS 首次打开提示**：目前安装包为自签名，若系统提示「无法验证开发者 / 已损坏」，在终端执行以下命令即可正常打开：
> ```sh
> xattr -dr com.apple.quarantine /Applications/Lull.app
> ```

---

## 配置文件

所有配置保存在 `~/.config/lull/config.toml`，修改后自动热加载生效（完整注释见 [docs/config.example.toml](docs/config.example.toml)）：

```toml
language = "zh"        # 界面语言："zh" 或 "en"
appearance = "system"  # 外观主题："system"、"light" 或 "dark"

[schedule]
micro_interval_sec = 1200
micro_duration_sec = 20
long_every_n_micros = 4
long_duration_sec = 180
natural_idle_reset_sec = 180

[anti_habit]
pre_cue_sec = 15
max_defer_count = 1
typing_burst_max_wait_sec = 30
locked_calm_micro_sec = 5
locked_calm_long_sec = 8
unlock_mode = "random_keys" # 或 "hold_esc"

[suppression]
suppress_on_mic_or_camera = true
mic_debounce_sec = 4
suppress_on_meeting_or_sharing = true
suppress_on_mirror_or_airplay = true
suppress_on_unfamiliar_display = true
post_meeting_grace_sec = 150
trusted_displays = []
presentation_apps = ["com.apple.iWork.Keynote", "com.microsoft.Powerpoint"]
```

---

## 本地开发与构建

需要 **macOS 13+**、**Rust (stable)**、**Node.js 22+** 与 **pnpm 10+**。

```sh
pnpm install
pnpm build
cargo test --workspace
APPLE_SIGNING_IDENTITY="-" pnpm tauri build --config apps/daemon/src-tauri/tauri.conf.json --bundles app,dmg
```

---

## 反馈与开源协议

如果遇到 Bug、希望新增某个会议/投屏软件的防打扰支持，或有任何产品建议，欢迎提交 [GitHub Issue](https://github.com/abcdlsj/lull/issues) —— 也可以直接点击 Lull 设置页右下角的 GitHub 图标跳转反馈。

本项目基于 [MIT License](LICENSE) 开源。
