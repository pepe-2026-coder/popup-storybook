# PBook 1.0 精简编排

Windows 使用 `powershell.exe -NoProfile -ExecutionPolicy RemoteSigned -File <技能目录>/scripts/pbook.ps1`，后接下列命令。输出在绘本小导演的应用目录下，执行 `home` 获取根路径。默认走 CLI，无需发现或加载 MCP。用户明确要求 MCP 时调用同名 PBook 工具。

1. 用 `find 阿禾` 或 `find --style 山谷纸雕 --kind 动物`，结果依次为 ID、名称、类别、风格、使用书数。用 `@ID` 引用纸件、背景、音乐和音效。缺少的图片或 PCM WAV 放进根目录的 `素材/`。登记时用 `asset register 信息.json`，例如 `{"id":"hut","file":"草屋.png","style":"山谷纸雕","kind":"建筑","title":"山坡草屋","tags":"草房 山村"}`。图集加 `rect:[左,上,右,下]`，使用返回的 ID。尊重用户对声音和素材的复用范围。
2. 写 UTF-8 配方，一幕一个完整意群。简例为 `{"title":"晚风","scenes":[{"id":"s1","text":"风停了，小羊抬头看了看。","actors":["@idle","@sheep"],"move":"靠近","light":"黄昏"}]}`。多本可写成数组。非山谷风格指定 `style`、`sky` 并设 `decor:false`，另备同画风布景。可填 `music`。用 voices 查看音色，单本用 voice 指定，默认跟随音色管理。整轨用 `narration` 并给每幕 `seconds`，单幕可用 `audio`。字幕列表配 `timing:[[起秒,止秒],…]`，相对本幕，省略时按字数估算，检查后微调。
3. 分镜可选 `place` 山坡、树林、村口、自设；`move` 靠近、全景、对话、穿行、停驻；`light` 白天、黄昏、夜晚、暖光；`turn:true` 横屏翻页。演员可写成 `{"asset":"@lamb","action":"跳跃","x":1,"side":0.8}`，x 为横屏偏移，side 为竖屏偏移。其他动作有呼吸、出现、静止、跑入。
4. `build 配方.json` 制书，`preview 工程名 s1 --tall` 抽查竖屏，`export 书名` 导出双版，也可直接 `build 配方.json --mode both`。只改一幕用 `call scene 改动.json`，内容为 `{"project":"晚风","scene":{完整单幕}}`，然后 `build` 只传包含 project 的 JSON 文件。配音和视频都按内容复用。每次只读当前所需的片段。
5. `list` 列出书架，`play 书名` 在本机打开集成播放器。旧工程可用 `pack 工程路径/book.json`。文件格式、MCP 接入和故障说明见应用目录的 `使用说明.md`。

使用视频片段时先读应用目录的「音色与剪辑.md」。cut 剪辑.json --preview 检查合成与构图，cut 剪辑.json 打包，export 输出。
