# QuestNote — 桌面游戏风任务随记 & AI 实况工作台

面向多项目并行与多 AI Agent 协作的轻量级 RPG「任务追踪面板（Quest Tracker）」，基于 **Tauri 2.0 + Vue 3 + TypeScript + Tailwind CSS** 构建，支持 Windows 10/11 与 macOS。

## 核心特性

- **无边框毛玻璃 HUD**：透明无边框窗口 + 深色毛玻璃质感 + 1px 微亮边框，支持标题栏拖拽、边缘缩放与位置尺寸自动记忆。
- **低干扰交互**：失焦自动半透明（默认 65%，设置页 30%–100% 可调），鼠标悬停平滑恢复 100%；一键置顶；防误触鼠标穿透锁定。
- **AI 军团实况工作台（Agent Party HUD）**：
  - 支持 **Antigravity / Codex / Claude Code** 等多 Agent 多会话并发显示在面板顶部；
  - 实时展示每个会话的运行状态（`执行中` / `待确认` / `已完成` / `执行出错`）、耗时与进展摘要；
  - 任务完成或需要人工确认时触发轻量提示音与系统右下角弹窗，卡片保留直至人工验收手动关闭。
- **键盘流极速录入与多行备注**：支持 `@项目名` 快速归类、`Shift+Enter` 多行注意事项备注、项目与任务拖拽排序、自定义任务状态标签。
- **游戏划线动效与每日流转**：勾选播放 250ms 线性删除线动画并记录完成时间，跨天自动归档并支持一键导出 Markdown 工作日报。
- **离线备份与云盘同步**：支持 JSON 一键导出 / 覆盖或合并导入；也可将存储目录指向 OneDrive / 坚果云 / iCloud 实现双端同步。

## 单文件原生 MCP 与生命周期 Hooks

QuestNote 将原生 Rust **MCP Server**（`--mcp`）与 **Agent 生命周期 Hook**（`--agent-hook`）直接内置于主程序中，无需 Node.js 运行时：

- **Windows 默认路径**：`C:\Program Files\QuestNote\questnote.exe`（安装时可自由修改盘符与目录）
- **macOS 默认路径**：`/Applications/QuestNote.app/Contents/MacOS/questnote`

打开应用内 **「设置 → AI 军团实况 & MCP 接入」**，即可一键复制自动识别本机路径的：
- `Codex TOML`（MCP + `notify` 钩子）
- `Claude Hooks`（`~/.claude/settings.json`）
- `AGY Hooks`（`~/.gemini/config/hooks.json`）
- `通用 MCP JSON` 与 `全局汇报规则`

## 本地开发与构建

```bash
# 安装前端依赖
npm install

# 启动 Tauri 桌面开发模式
npm run tauri dev

# 前端类型检查与构建
npm run build

# 打包当前平台安装包
npx tauri build --bundles nsis        # Windows (NSIS 中文安装程序)
npx tauri build --bundles dmg         # macOS (.dmg)
```

## GitHub Actions 双端自动打包

仓库已内置纯官方命令的 [.github/workflows/release.yml](.github/workflows/release.yml)：

1. **手动触发**：进入仓库 **Actions → Build & Release QuestNote → Run workflow**，即可同时编译 Windows（`.exe`）与 macOS Universal（M 芯片 + Intel 通用 `.dmg`）安装包并直接下载。
2. **发版触发**：推送 `v*` 标签（例如 `git tag v0.1.0 && git push origin v0.1.0`），构建完成后会自动创建 GitHub Release 并挂载双端安装包。

> **macOS 首次打开提示**：未签名安装包首次拖入「应用程序」后，如系统提示“无法验证开发者”，在终端执行一次 `xattr -cr /Applications/QuestNote.app` 即可正常打开。
