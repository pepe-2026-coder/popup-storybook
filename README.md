# 绘本小导演 · Popup Storybook

用一个故事做一本可以播放的立体绘本，再从同一份分镜导出横屏和竖屏视频。横屏在摊开的书页上演故事，竖屏让镜头沿路线向前走。

![《留一盏灯》横屏首帧](docs/cover.jpg)

仓库包含 [Codex Skill](popup-storybook/SKILL.md)、[PBook 创作工具](绘本小导演/使用说明.md)、[本地播放器](绘本小导演/绘本制作器/界面) 和[示例分镜](绘本小导演/示例分镜.json)。可直接运行 CLI，也可让 Agent 通过 Skill 或 MCP 制书。

## 先做一本示例书

使用 Windows、Python 3.12 x64 和中文字体。以下命令在仓库根目录的 PowerShell 中运行。示例《留一盏灯》使用随仓库提供的纸件、字幕、羊铃和翻页声，无需模型权重或云端密钥。

```powershell
Set-Location .\绘本小导演
py -3.12 -m venv .venv
.\.venv\Scripts\python.exe -m pip install -r .\引擎\requirements.txt
.\pbook.cmd build .\示例分镜.json
.\pbook.cmd play 留一盏灯
```

关闭播放器后，在同一目录导出两版视频。首次试用可将短边改为 540。

```powershell
.\pbook.cmd check .\书架\留一盏灯.pbook
.\pbook.cmd export 留一盏灯 --mode both --short 1080
```

- **书架** 保存独立的 `.pbook` 文件，包含时间轴、所用素材、音轨、缩略图和校验清单。
- **导出** 保存 MP4、字幕、分镜稿，以及带首镜标题的成片在 3:4 和 4:3 下的封面裁切图。播放器的「封面预览」可显示标题安全区。
- **工程** 保存草稿和历史版本。**素材** 用于登记和复用纸件，也可放入自己的图片和 WAV 文件。运行时生成的私人数据默认由 Git 忽略。

## 安装 Skill

保留这份仓库。在仓库根目录用 PowerShell 执行下面的命令，将 Skill 和工具目录关联。若同名 Skill 已存在，请先备份并自行合并，避免覆盖现有设置。

```powershell
$target = Join-Path $HOME '.codex\skills\popup-storybook'
if (Test-Path -LiteralPath $target) { throw '同名 Skill 已存在' }
New-Item -ItemType Directory -Force -Path (Split-Path $target) | Out-Null
Copy-Item -LiteralPath '.\popup-storybook' -Destination $target -Recurse
(Resolve-Path '.\绘本小导演').Path | Set-Content -Encoding UTF8 -LiteralPath (Join-Path $target '.pbook-home')
```

在新的 Codex 会话中试试这句指令。

> 用 $popup-storybook 把《留一盏灯》改写成四幕新故事。复用山谷里的牧童、小羊和提灯，用字幕讲述，横屏翻书，竖屏沿山路前进。先检查两种首帧裁切，再导出双版视频。

## 选择工作方式

| 目的 | 在「绘本小导演」目录下操作 |
| --- | --- |
| 搜索角色和道具 | `.\pbook.cmd find 小羊` |
| 本地讲述和音色管理 | `.\pbook.cmd voices`，详见[配音与视频剪辑](绘本小导演/音色与剪辑.md) |
| 剪辑本地视频和录屏 | `.\pbook.cmd cut .\剪辑.json --preview` |
| 连接 MCP 客户端 | `.\pbook.cmd mcp-config`，配置方法见[使用说明](绘本小导演/使用说明.md#MCP-接入) |
| 自定义镜头 | [工程格式](popup-storybook/references/format.md) · [竖屏路线](popup-storybook/references/trail.md) |

## 可选依赖

- **合成新旁白** 需要另外安装本地语音模型。已有配音的 PBook 可直接播放。使用下面的命令准备 Qwen3-TTS 预设和 ONNX CPU 权重，首次下载约 1.74 GB。模型由原发布者提供，脚本按固定版本下载并校验。可用 `STORYBOOK_VOICE_HOME` 指定缓存目录。详见[语音配置](popup-storybook/references/vivian.md)。
- **图像生成与原创配乐** 由使用者的 Agent 环境提供。也可以导入已有的合法素材。
- **GPU 加速** 默认关闭。在支持 OpenGL 的环境中可额外安装 `glcontext`，再设置 `$env:PBOOK_GPU = '1'`。远程桌面或无显示器环境建议使用默认 CPU 模式。

```powershell
.\.venv\Scripts\python.exe -m pip install onnxruntime tokenizers
.\.venv\Scripts\python.exe .\引擎\voice_model.py --fetch
```

将示例另存为新工程，给 `project` 和 `title` 换名，去掉每幕中的 `silent`、`seconds` 和 `timing`，并在顶层添加 `"voice": "vivian"`，即可按新录音重排时间。还可使用 `uncle_fu` 和 `serena`。

## 本地验证

构建示例后在「绘本小导演」目录执行。仅导入可信来源的工程与媒体。发布自己的作品前，请检查素材授权和分镜中是否包含私人信息。

```powershell
.\.venv\Scripts\python.exe .\测试\voice_test.py
.\.venv\Scripts\python.exe .\测试\cover_test.py
```
