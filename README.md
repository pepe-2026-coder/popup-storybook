# 纸上漫游 · 绘本小导演

把短分镜、纸偶和声音做成能在公共播放器里翻阅的 `.pbook` 绘本。Rust 编辑器负责管理工程、编排矢量和骨骼动作、制作校样与生成书包。Agent 通过命令行或 MCP 调用同一套编辑器。

**工具和配套技能在同一个仓库里。** [纸上漫游/](纸上漫游/) 是工具源码，[popup-storybook/](popup-storybook/SKILL.md) 是给 Agent 的操作指南、命令入口和审核流程。只下载技能无法制书。克隆一次即可取得两者，不需要另找技能包。

**绘本工具 2.2.0 使用 Rust 实现。**旧版 Python 制书引擎已弃用。请使用本分支的 Rust 源码和配套技能。

## 给 Agent 的安装说明

以下命令在 **Windows x64 的 PowerShell 7** 中执行。先安装 Git、通过 rustup 管理的稳定版 Rust MSVC 工具链，以及 Visual Studio Build Tools 的「使用 C++ 的桌面开发」工作负载和 Windows SDK。首次构建需要访问 Rust 组件、Cargo 依赖和 Skia 预编译库。

### 1. 获取源码并构建

```powershell
git clone https://github.com/pepe-2026-coder/popup-storybook.git
Set-Location .\popup-storybook
rustup target add wasm32-unknown-unknown
.\build.ps1
```

已经下载源码的 Agent 从仓库根目录执行最后两行。[构建脚本](build.ps1) 先从源码编译浏览器用的 WebAssembly 解码器，再编译嵌入它的编辑器、播放器和解码工具。程序位于 `纸上漫游/rust/target/release/`，启动脚本会自动查找。更新时在同一目录运行 `git pull --ff-only`，再运行 `.\build.ps1`。

### 2. 验证工具和技能能互相找到

在仓库根目录打开 [SKILL.md](popup-storybook/SKILL.md)，再通过技能入口执行以下命令。此步骤无需语音模型、FFmpeg 或现成书包。

```powershell
$pb = '.\popup-storybook\scripts\pbook.ps1'
& $pb projects
& $pb find 灯笼 --view ids --limit 5
& $pb help studio
& $pb prepare .\纸上漫游\骨骼示例.json
```

新目录的项目列表可以是 `[]`。素材检索应包含 `@lamp`。最后一条命令用静音示例《提灯的小树》生成检查图。返回 `state: inspect` 表示等待复核。打开返回的 `path`，查看 `assets.jpg` 和全部 `poses-*.jpg`。**安装验证到此结束，不能自动执行 `accept`。**

### 3. 让 Agent 在其他目录调用

能读取仓库文件的 Agent 可直接遵循 [SKILL.md](popup-storybook/SKILL.md)，用上面的脚本绝对路径调用。要让 Codex 在其他工作区也能发现技能，可在仓库根目录执行以下首次安装命令。它只复制配套技能，使用本机的 `.pbook-home` 文件指向这份工具源码。

```powershell
$homeDir = if ($env:CODEX_HOME) { $env:CODEX_HOME } else { Join-Path $HOME '.codex' }
$skills = Join-Path $homeDir 'skills'
$dest = Join-Path $skills 'popup-storybook'
if (Test-Path -LiteralPath $dest) { throw "已有同名技能，请先检查并保留本地配置 $dest" }
New-Item -ItemType Directory -Force -Path $skills | Out-Null
Copy-Item -LiteralPath '.\popup-storybook' -Destination $dest -Recurse -ErrorAction Stop
$app = (Resolve-Path -LiteralPath '.\纸上漫游').Path
Set-Content -LiteralPath (Join-Path $dest '.pbook-home') -Value $app -Encoding utf8NoBOM
& (Join-Path $dest 'scripts\pbook.ps1') help
```

最后一行应返回编辑器版本和命令列表。重新打开 Codex 会话后，用 `$popup-storybook` 指定技能。更新工具后，也要从仓库同步技能的 `SKILL.md`、`agents/`、`references/` 和 `scripts/`，保留本机的 `.pbook-home`。仓库搬家后更新该文件。

若设置了 `PBOOK_HOME`，它优先于 `.pbook-home`。该变量应指向含 `pbook.ps1` 的 **纸上漫游** 目录。发现项目或素材与预期不符时，先检查它是否指向另一套工具。

### 可选的 MCP 接入

在仓库根目录运行 `& .\popup-storybook\scripts\pbook.ps1 mcp-config`。将输出中的 `mcpServers.pbook` 配置合并到支持 stdio 的 MCP 客户端，保留已有服务。输出包含本机编辑器的绝对路径和参数 `mcp`。移动仓库后重新生成配置。使用 MCP 时同样遵循配套技能的审核流程。

## 让 Agent 制作第一本绘本

可以直接把这段话交给已安装技能的 Agent。

> 用 $popup-storybook 为 3 至 5 岁孩子策划一本 1 分钟的双版绘本《晚风送信》。先查项目和素材，给出分幕提案，等我确认后再制作。只交付 PBook 和公共播放器入口。

1. **确认提案。** 先查 `projects`、`find` 和 `help studio`。按[制片计划](popup-storybook/references/studio.md)登记故事、画幅、分工和交付规格，等用户确认。续作先用 `studio show 工程名`。
2. **起稿和试摆。** 用 `example --out 新稿.json` 或 `rig example --out 新稿.json` 起稿，新稿加 `"reviewRequired": true`。按[准备检查](popup-storybook/references/preflight.md)逐集检查图集、横竖构图、关节方向、动作规律、道具接触与遮挡。发现异常先修复再检查，只有实际看过的 Agent 才能用本次编号和具体说明签收。
3. **配音与审核。** 定稿段可用 `record` 或导入录音。按[剧组分工与逐段听审](popup-storybook/references/crew.md)由独立审核员完整实听。Agent 听不了音频时，用 `board 新稿.json --no-open` 把本机看板交给人工审核员。用 `crew 新稿.json` 检查整稿进度。
4. **校样和交付。** 准备检查与听审通过后，用 `proof 新稿.json --mix` 核对整片声音、字幕和画面。再执行 `build 新稿.json`、`check 书名` 和 `play 书名`。所有书共用 `纸上漫游/书架` 与 `纸上漫游/绘本播放器.cmd`。仅按要求另导出视频。

## 可选依赖和开发验证

- **语音**仅用于配音。仓库提供音色预设。合成需要自备模型和 ONNX Runtime，安装位置见[音色与剪辑](纸上漫游/音色与剪辑.md)。也可导入 PCM WAV 或使用静音分镜。
- **FFmpeg** 用于视频导出、离线网页音频编码及紧凑旁白等功能。将支持所需编码器的 `ffmpeg.exe` 放到 `纸上漫游/bin/`。普通书包的播放无需安装语音模型。
- **开发测试**在完成构建后运行。Windows 的紧凑旁白测试需要上述 FFmpeg。WebAssembly 验证需要 Node.js。

```powershell
$previousHome = $env:PBOOK_HOME
try {
    $env:PBOOK_HOME = (Resolve-Path -LiteralPath '.\纸上漫游').Path
    cargo test --manifest-path .\纸上漫游\rust\Cargo.toml --release --locked
    if ($LASTEXITCODE -ne 0) { throw 'Rust tests failed' }
} finally {
    $env:PBOOK_HOME = $previousHome
}
node .\纸上漫游\rust\web-decoder\verify.cjs
```

本仓库提供源码、配套技能、文档及示例输入。工程、私人录音、语音模型、成品书包、视频和应用安装包均不随源码发布。

[使用说明](纸上漫游/使用说明.md) · [短分镜与命令](popup-storybook/references/pbook.md) · [矢量画室](纸上漫游/矢量画室.md) · [骨骼动作](popup-storybook/references/rig.md) · [Web 解码器](纸上漫游/rust/web-decoder/README.md) · [Android TV](纸上漫游/android-tv/README.md) · [绿联 NAS](纸上漫游/ugos/README.md)
