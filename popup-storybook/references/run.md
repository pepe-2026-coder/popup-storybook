# 制作与检查

在故事工程的父目录工作。示例中以 `story/book.json` 为工程路径，将 `$skill` 设为实际技能目录。Windows 可使用以下命令。普通运行不需要管理员权限。中文默认用 [本机 Vivian](vivian.md) 连续讲述。脚本不修改系统设置。

```powershell
$skill = Join-Path $HOME '.codex/skills/popup-storybook'
$run = Join-Path $skill 'scripts/run.ps1'
powershell.exe -NoProfile -ExecutionPolicy RemoteSigned -File $run --help
```

入口优先使用 `STORYBOOK_PYTHON`，其次用本机 Codex 配套 Python，再找系统 Python。需要 Python 3.10+、NumPy、skia-python 和 FFmpeg。缺少依赖时在可写的项目父目录执行以下命令，安装到该处的 `.runtime`。同目录已有依赖就复用。可选 glcontext 用于显卡加速，驱动不可用时可加 `--cpu`。

```powershell
powershell.exe -NoProfile -ExecutionPolicy RemoteSigned -File $run --prepare
```

先用以下入口生成 Vivian 音轨，量出语音时刻再填 `book.json` 和 [竖屏路线](trail.md)。已有成片录音时复用。旧工程明确要求 WinRT 逐句试读时才用 Windows PowerShell 5.1 运行 `scripts/speak.ps1 -Book story/book.json`。

```powershell
powershell.exe -NoProfile -ExecutionPolicy RemoteSigned -File $run --narrate story/sound/Vivian/takes.json
powershell.exe -NoProfile -ExecutionPolicy RemoteSigned -File $run story/book.json --preview
powershell.exe -NoProfile -ExecutionPolicy RemoteSigned -File $run story/book.json --still 2.4 --short 540
powershell.exe -NoProfile -ExecutionPolicy RemoteSigned -File $run story/book.json
```

其他平台用配置好的 Python 环境安装 `scripts/requirements.txt`，直接执行 `python /path/to/scripts/render.py story/book.json --preview`。用 `scripts/narrate.py` 生成 Vivian 配音，指定本机可显示该语言的字体。FFmpeg 可以在 PATH 或通过 imageio-ffmpeg 获取。

## 检查顺序

1. 用临时副本在配乐前实测时长。未制作的音轨先不填。检查每镜时间、原音、`checks/mix.wav`、独立竖屏混音（如有）和 `checks/captions.srt`。配音或音乐缺失时先查找实际路径。补齐后重新混音。
2. `--preview` 在 `checks/` 导出两张分镜联系表，顺序为每镜约 26% 和 82% 的画面。`--still` 以全片秒数抽取特定画面。`--check` 渲染各镜首、中、末帧做快速排错。两版都要看翻页、主体走位、换姿势和字幕，留意突然出现的边角、裁切和乱码。
3. 无预览参数时默认将 1920×1080 的 `wide.mp4`、1080×1920 的 `tall.mp4`、`mix.wav`、`captions.srt`、`storyboard.md` 写到 `export/`。指定 `trail.skipFx` 时竖屏另用 `mix-tall.wav`。视频为 H.264、yuv420p、AAC 双声道 48 kHz。可选 `--mode wide` 或 `--mode tall`、`--short 720`、`--no-captions`。短边用 18 的正整数倍。默认重写同名输出，保留旧版时加 `--out story/v2`。
4. 用 FFmpeg 检查两个输出流并完整解码。时长应与帧数除以帧率一致，字幕末尾在片内。解码回听旁白、角色、配乐和拟音。导出后从实际 MP4 再抽查首镜、中段、结尾和一次翻页。示例命令中的 `ffmpeg` 可换成 `imageio_ffmpeg.get_ffmpeg_exe()` 返回的路径。

```text
ffmpeg -hide_banner -xerror -i story/export/wide.mp4 -map 0:v:0 -map 0:a:0 -f null -
ffmpeg -hide_banner -xerror -i story/export/tall.mp4 -map 0:v:0 -map 0:a:0 -f null -
```

## 常见调整

- 修改台词后重录变动的文件。用 `@id` 触发动作和音效。如果段落时长有明显变化，重新核对后半段的音乐转折。
- 字幕不完整时缩短显示文字、换行或改字体。若音量突变，检查源文件是否含长段杂音和爆音。
- 页底与故事不匹配时提供 `paper` 自定义页。遇到黑帧、显卡驱动问题或无头服务器不支持 OpenGL 时用 `--cpu`。不同平台想固定输出时，固定字体文件、依赖版本、素材和渲染方式。
