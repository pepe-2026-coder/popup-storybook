# 用短分镜制作书包

下文命令通过本技能的 `scripts/pbook.ps1` 执行。参数文件用 UTF-8，命令行用 `-` 可从标准输入传 JSON。优先用项目名和局部字段。无需读取引擎源码、展开整本书或自写制书脚本。

按[剧组协作与交接](crew.md)先完成导演沟通。2.2.0 起新作用 [studio](studio.md) 登记提案、确认、分工和续作。确认前不执行以下步骤。定稿后先用 `bind` 登记全稿再分批录音，改稿后重新登记。

1. `projects 关键词`，`find 关键词 --view brief --limit 5`，按需 `help asset` 或查[矢量和动作](vector.md)。图片、音轨路径相对应用的素材目录。登记后用 `@ID`。用 `example --out 新稿.json` 或 `rig example --out 新稿.json` 起稿。每幕用稳定的 id，改动作无需重录原台词。
2. 写逐幕故事。习惯养成类最后一幕用 `lesson` 显示简短提示，`text` 用孩子听得懂的话说清做法和原因，必须配音和字幕。系列共用的角色放在 defaults.cast，骨骼放 rigs，动作放 motions。用 `series 系列.json --out 新目录` 展开，单幕可用 `[台词,模板,演员,可选设置]`，演员可用预设名或带 use 的对象。
3. 每一集先按[准备检查](preflight.md)复核并签收。新分镜会强制检查。定稿段提前后台 `record 稿.json`，未录音时检查图采用临时时长。独立审核员用 [listen](#听审命令) 或[人工审核看板](crew.md#人工审核)逐段实听通过后再交给对位。`crew 稿.json` 查全片，确认可合片再 `proof 稿.json --mix`。
4. 验收横竖画面、关键接触、嘴型、字幕和声音。用 `build 稿.json` 生成书包，`check 书名` 校验，`play 书名` 播放。只有要求视频才用 `export`。封面比例不得套用到播放窗口。
5. 用 `see 项目 s2 actors.0` 读取局部，`tune 项目 修改.json` 局部改稿。示例为 `{"s2":{"actors.0.action":"点头"}}`。改后重新检查、签收、校样、制书。已有精调书用 `restore 书名 新项目名` 保留机位与录音。新版本保留旧成品。

## 中篇与长卷

Windows 版从 2.1.3 起，单卷最多 30 分钟。超过 15 分钟的书需要同步升级公共播放器。每幕短分镜最长 180 秒，整卷计入每幕停顿、片尾以及向上取整到整帧的时间。用 `help build` 确认上限，先用 `prepare 稿.json` 查布局，配音听审通过后用 `proof 稿.json --mix` 确认实际时长。制书后用 `check 书名` 核对总秒数与帧数，再在播放器跳到 15 分钟以后复查音画和字幕。原有单项素材 160 MiB 上限仍适用，长讲述可以逐幕录制。

只需要横版时，在短稿顶层写 `"wideOnly":true`，系列可放在 defaults 中。用 `help template` 核对支持情况。例 `{"title":"小树醒了","reviewRequired":true,"wideOnly":true,"scenes":[{"id":"s1","silent":true,"seconds":4,"text":"小树点点头。","actors":["@oak"]}]}`。默认仍是双版。仅横版省去竖屏路线、竖版缩略图、第二份混音和校样，`prepare` 仍查两种窗口，`preview 稿.json s1 --tall` 检查横画面等比居中。仅横版用 2.1.3 起的公共播放器，播放器只开放横版。仅在要求视频时用 `export 书名 --mode wide`。

仅横版可在转入的新一幕设置叠化。例 `{"id":"s2","dissolve":1.2,"text":"天慢慢暗了。","actors":["@oak"]}`。第二幕起可用，取值为 0.4 到 2 秒，不与 turn 并用。转场以切点为中心，各占前后半段，时长不超过较短一幕。字幕、讲述、总帧数不变。用 `preview 稿.json s2 --at 0` 检查交接，再查前后单独的构图。

## 紧凑旁白

Windows 2.1.3 可在短稿顶层或系列 defaults 中加 `"compactVoice":true`。例如 `{"title":"晚安","reviewRequired":true,"wideOnly":true,"compactVoice":true,"scenes":[{"id":"s1","text":"小树，晚安。","actors":["@oak"]}]}`。配音齐备后用 `help build`、`prepare`、人工检查和签收、`proof 稿.json --mix`、`build 稿.json`。首次构建比较同一时间轴的常规书包 pcmBookBytes 与实际书包 bookBytes，临时对照包自动清理。再用 `check 书名` 和 `play 书名` 听压缩后的声音。

压缩仅适用于 24 kHz 单声道、16 位 PCM 讲述，1 至 180 个不同文件，合计最长 30 分钟。用 Opus 32 kb/s 可变码率有损存储，重新打开时按原采样数量切回各段，音效、字幕与矢量保持原样。默认关闭。播放和解包均需 Windows 版公共目录下的 bin/ffmpeg.exe，旧版及 Android TV 2.1.2 不支持。保留工程和原录音，紧凑包 restore 只还原解码后的声音，返回 exact 为 false，再次压缩请用原工程。

## 离线网页

Windows 2.1.5 起，用户需要免安装分享版时用 `html 米米的梦幻海底冒险` 或 `html 书包.pbook`。MCP 用 `pbook_edit` 传 `{"action":"html","args":{"book":"米米的梦幻海底冒险"}}`。文件输出到公共「导出」，重名自动编号。仅从通过验收的书包导出。只导出横屏路线，含视频素材的剪辑用 MP4。独立网页可和原书包同时保留，不含公共播放器程序。

用新版 Chrome 或 Edge 双击本地 HTML，点播放。WebAssembly、矢量路径、骨骼动作、字幕和 Ogg Opus 混音都在文件内，无需网络或本机服务器。支持选幕、拖动、全屏、字幕和音量。不要把制作看板的 localhost 地址当成分享链接。断网实测本地文件，查声音、字幕、转场、遮挡、随机跳转和结尾，记录秒数、字节数及导出耗时。浏览器字体和透视绘制可能与原生版本略有差异，定版画面需用原生 MP4 验收。已压缩的讲述会在混音导出时再编码一次。

## 显卡加速导出

仅在用户要求视频时使用。Windows 2.1.4 起，编辑器和公共播放器将多帧并行绘制，再按时间顺序编码。默认 `auto` 在目标尺寸试编一帧，依次尝试 NVIDIA NVENC、Intel QSV，均不可用时用 CPU x264。指定硬件后试编失败会报错。使用同一套矢量画面、字幕和音轨，硬件加速的是 H.264 编码，矢量绘制仍使用 CPU。保留公共 bin 下的 FFmpeg。公共播放器更新后重新打开，在「导出 → 视频 MP4 → 视频编码」中选择。

用 `help export` 查参数。例 `export 米米的梦幻海底冒险 --mode wide --short 1080 --fps 24 --encoder nvenc --progress`，其他 H.264 选择为 `--encoder auto`、`--encoder qsv` 和 `--encoder cpu`。省略 `--workers` 或填 0 自动决定绘制线程，手动允许 1 至 16。内存紧张时可调低。2.1.5 的进度区分混音、当前画幅编码、音画复核和成品提交，预计剩余时间只含当前画幅编码。用最终返回结果判断成功，分阶段数据见 encoding 中的 mixSeconds、encodeSeconds、verifySeconds 和 bytes。

用户只要 HEVC 或明确不需母版时，2.1.5 可用 `export 书名 --mode wide --short 1080 --encoder hevc --progress` 从原始帧直接生成 H.265，保存到独立的 -HEVC 目录。MCP 用 `encoder:"hevc"`。需要 NVIDIA HEVC 硬件和兼容播放端，试编失败会报错。已有 H.264 母版需要压缩时继续用下节，不重画所有帧。

MCP 的 pbook_edit 可传 `{"action":"export","args":{"book":"米米的梦幻海底冒险","mode":"wide","short":1080,"fps":24,"encoder":"nvenc","workers":0}}`，pbook_batch 同样接受 encoder 和 workers。用结果的 encoding.wide 或 encoding.tall 核对实际编码器、线程数及含校验的秒数。cached 为 true 时沿用上次记录，不计为新导出的速度。相同书包、版本和导出参数会复用通过文件校验的成品。

## 先生成后压缩

用户要求导出 MP4 时，默认先保留高清 H.264 母版，再另存较小的 HEVC 分发版。只处理要求的画幅。用户指定编码、只要一份或要求广泛兼容时，按要求取舍。只做书包时跳过本节。已有同一终稿、画幅、字幕和清晰度的母版就直接复用，每次调参都从母版开始。保留书包和原视频，避免反复转码。

**第一步，取得母版。** 按上节通过技能脚本或 MCP 导出。以结果里的 `files.wide` 或 `files.tall` 为准，双版分开处理。示例在技能目录下执行，替换书名、画幅和规格。已有母版时只设置 `$cli` 和 `$master`，跳过导出。

```powershell
$cli = (Resolve-Path -LiteralPath './scripts/pbook.ps1').Path
$job = & $cli export 米米的梦幻海底冒险 --mode wide --short 1080 --fps 24 --encoder nvenc | ConvertFrom-Json
if ($LASTEXITCODE -ne 0 -or !$job.files.wide) { throw '请检查母版导出结果' }
$master = $job.files.wide
```

**第二步，单独压缩。** 用公共目录里的 FFmpeg。下面是本机 RTX 4070 SUPER 实测设置，保留分辨率、帧时间、画面字幕和 AAC 原声。HEVC 是有损视频编码，播放端需要支持 H.265。两阶段流程的第二步由技能执行。

```powershell
$config = & $cli mcp-config | ConvertFrom-Json
$ff = Join-Path (Split-Path -Parent $config.mcpServers.pbook.command) 'ffmpeg.exe'
$source = Get-Item -LiteralPath $master -ErrorAction Stop
$dst = Join-Path $source.DirectoryName ($source.BaseName + '-HEVC.mp4')
$decode = @('-hide_banner','-nostdin','-n','-stats_period','10','-hwaccel','cuda','-hwaccel_output_format','cuda')
$encode = @(
    '-map','0:v:0','-map','0:a:0','-c:v','hevc_nvenc','-preset','p6','-tune','hq',
    '-rc','vbr','-b:v','0','-cq','26','-rc-lookahead','32','-bf','4','-b_ref_mode','middle',
    '-multipass','fullres','-g','120','-tag:v','hvc1','-fps_mode','passthrough',
    '-c:a','copy','-movflags','+faststart'
)
```

先挑有运动、纸纹、字幕和暗部的代表段试压。例中从第 5 秒起取 5 秒，用临时文件查看。CQ 26 是起点，细节发糊可试 23，体积优先可试 29。先确认本机硬件可用，放大比较同帧边缘、纹理，再看连续动作。若 HEVC 试编失败或播放端不支持，保留并交付可用的 H.264，说明原因。

```powershell
$sample = Join-Path ([IO.Path]::GetTempPath()) ("pbook-" + [guid]::NewGuid() + '.mp4')
& $ff @decode -ss 5 -i $master -t 5 @encode $sample
if ($LASTEXITCODE -ne 0) { throw 'HEVC 试压失败，保留母版' }
```

确认试压结果后执行整片。已有同名文件时先核对版本，复用合格文件或另取新名。本机 FFmpeg 遇到同名文件时即便拒绝覆盖也可能返回 0，因此要先检查路径，用独立临时文件转码，通过解码和原声校验后再改名。

```powershell
if (Test-Path -LiteralPath $dst) { throw '已有同名文件，请核对或另取新名' }
$pending = Join-Path $source.DirectoryName ("pbook-" + [guid]::NewGuid() + '.mp4')
$timer = [Diagnostics.Stopwatch]::StartNew()
& $ff @decode -i $master @encode $pending
$timer.Stop()
if ($LASTEXITCODE -ne 0 -or !(Test-Path -LiteralPath $pending -PathType Leaf)) { throw '整片压缩失败' }
& $ff -nostdin -v error -xerror -i $pending -map 0:v:0 -map 0:a:0 -f null -
if ($LASTEXITCODE -ne 0) { throw '音画解码校验失败' }
$hashes = foreach ($file in $master,$pending) {
    $hash = & $ff -nostdin -v error -i $file -map 0:a:0 -c:a copy -f hash -hash sha256 -
    if ($LASTEXITCODE -ne 0 -or !$hash) { throw '无法校验原声' }
    $hash
}
if ($hashes[0] -ne $hashes[1]) { throw '音轨发生变化' }
Move-Item -LiteralPath $pending -Destination $dst -ErrorAction Stop
$timer.Elapsed
Get-Item -LiteralPath $master,$dst | Select-Object FullName,Length
```

**验收和统计。** 对照母版核对时长、尺寸、帧率、总帧数和丢帧情况。抽看开头、运动、字幕和片尾并复听原声。分别记录母版导出、二次压缩、验片时间与两份文件大小，标明缓存命中，节省比例按母版计算。有无损参考帧时可按相同帧号比较 SSIM，注明参考来源和抽样数。

本机《米米的梦幻海底冒险》横版实测为 22 分 53 秒、1080p、24 帧／秒。母版 1,942.30 MB，另用 3 分 14 秒压到 430.83 MB，节省 77.82%。这组数值仅供选参参考。

## 公共播放器复查

用 `play 书名` 和 `play 书名 --tall` 分别冷启动横竖版。播放首幕至第一次转场，留意口型、声音、字幕和有无停帧。自动清晰度从 1080p 开始，开播前短暂预取连续帧，自动降档会保留已缓冲的画面。切换字幕、跳幕后复查画面是否正确。排查卡顿时区分播放器实时渲染与分镜动作，公共播放器更新后关闭旧窗口重新打开即可，无需重做书包。

## Android TV 公共播放器

电视统一使用应用目录的 `纸上漫游-AndroidTV-2.1.2.apk`，支持 Android 8.0 以上 ARM64 或 x86_64 系统。只交付校验过的 `.pbook` 文件，按合集分文件夹放到 NAS 的 SMB 共享中。无需给每本书打包 APK。更新公共播放器用 `android-tv/build.ps1`，保留原签名。

在电视上选「连接 NAS」，填写局域网地址和共享名（如 `192.168.1.20/绘本`），用只读账号登录。账号和密码只在电视上输入。浏览到目标目录，选「将当前文件夹添加为合集」。书架会递归收录子目录，点书时只暂存该书。增删绘本后用「刷新」，「重命名」「移除合集」只影响电视书架。电视上的「添加合集文件夹」另用于本地文件夹。

电视按横屏播放。确认键暂停或继续，左右键跳 10 秒，上下键切换幕，菜单键开关字幕，返回键回书架。复查单本和连续播放时用真实书包核对封面、字幕和声音。标明测试是否连接了用户的实际 NAS。

## 绿联 UGOS Pro 公共播放器

家里的绿联 NAS 使用 Intel x86-64。NAS 端统一部署应用目录下的 `绿联NAS-Intel`，安装步骤见其中的 `安装说明.md`。普通设备可用离线 Docker 包，已取得开发版授权的设备可用 UPK，任选一种。升级只更新这一个服务。程序源码和构建说明在 `ugos`。

只交付验证过的普通 `.pbook`，不要启用仅限 Windows 的紧凑旁白。书库只读挂载到 `/books`，一个一级文件夹对应一个合集，包含其子目录中的书。新增书包后在电视、手机或电脑的浏览器访问 `http://NAS局域网IP:19871/`，点「刷新」。访问码由用户在本地设置，勿使用 NAS 密码。只在可信局域网使用。

用实际书包复查搜索、字幕、配音、选幕、连播和续读。合集改名、隐藏和进度保存在当前浏览器。区分 Linux 测试结果和设备实测，不要把测试环境验证当作已在用户 NAS 上安装。

## 单幕最小稿

```json
{"title":"小树醒了","reviewRequired":true,"scenes":[{"id":"s1","silent":true,"seconds":4,"text":"小树点点头。","actors":[{"asset":"@oak","action":"点头"}]}]}
```

Windows 2.2.0 起，单幕 `actors` 支持最多 32 项，其中骨骼角色最多 6 名。超过 6 项时，每项显式给 `x`、`height`，并用 `stack` 排好后景、人物、桌面和手持物的遮挡顺序。例如 `{"asset":"@团年梅花碗","x":0.8,"height":0.62,"stack":50,"wide":{"y":1.03},"action":"静止"}`。多层场景仍需检查关节和接触点。

按需查看 `help template`、`help actor`、`help audio`、`help rig`、`help joint`。

## 配音

- 已有录音时用单幕 `audio`，或整书 `narration` 搭配逐幕 `seconds` 和匹配的字幕 `timing`。整轨不能混用单幕音轨或静音幕。改字后复核音轨与时间。
- 编辑器用 Rust 和 ONNX Runtime 在本地合成配音，无需 Python。`device` 查看引擎、设备和模型安装状态，缺件时看 `reason`。可用 `PBOOK_TTS_MODEL` 指向含 Qwen 和 onnx-community 的模型目录。`voices list` 查音色，顶层 `voice` 选音色，逐幕 `acting` 给表演提示。`record 稿.json` 可提前录音，只需 project、title、voice 和 scenes 中的 id、text、acting。保留已有的 audio、narration 或 silent 标记，避免重复合成。相同项目、幕号、台词、音色和表演提示可复用录音。
- `status 项目` 查最近任务，`record 稿.json --wait` 等待。MCP 用 `pbook_edit` 的 `record` 传 `args.item`，用 `status` 传 `args.project`。`device` 显示设备配置，`device gpu` 只加速新录音的预测步骤，`device cpu` 恢复。听审通过后用 `proof 稿.json --mix` 听实际声音，检查字幕和嘴型。

### 分幕并行录音

Windows 2.1.5 起，由配音负责人按定稿段提交。用 `record 录音稿.json --workers 2 --device gpu` 后台开两路，马上把可独立的工作交给美术或其他组。后续用 `status 工程名 --job 任务号 --details`。需要同步等结果时才加 `--wait`。若已确认音轨完整，跳过新录音。

- 本机可先用两路 GPU 辅助预测。每路独立加载一套模型，其余阶段仍用 CPU。单次 `--device cpu|gpu` 不改全局设置。省略设备沿用现有配置。没确认 DirectML 可用时先用短句试录。机器空闲且内存充足时可试三路。本机六段短句显卡辅助单路用 82.3 秒，双路 53.3 秒，三路 44.6 秒，四路 44.2 秒。按项目实测决定。
- `--workers 0` 自动选择，8 个及以上逻辑处理器默认两路，较少时一路。1 为串行，2 至 4 为显式上限。还受未缓存幕数和可用槽位限制。默认任务共享同一应用目录的自动槽位，显式 3 或 4 可使用扩展槽位。显存、内存紧张或与用户工作争用时减并发。高并发未必更快。
- 长句优先，录完一幕就取下一幕。每幕按录音键单独缓存、互斥写入，成片按分镜数组顺序取音。看 `active` 找在录的幕，`cachedTakes` 和 `recorded` 区分复用与新录。`failed` 列出问题幕。任务中断或失败后先排除原因，再提交同一稿，保留有效录音。录完就能分段听审，最终按[剧组交接](crew.md)合片。
- 旧工程 `build 稿.json --voice-workers 2` 可控制制书时的缺音补录。已立项工程在制书前须完成录音、逐段听审和整片混音复核。若等到制书才录，整书打包就会被阻塞。视频的 `--workers` 控制绘制线程，和配音无关。MCP 的 `pbook_edit` 用 `{"action":"record","args":{"project":"工程名","workers":2,"device":"gpu"}}`，或将 project 换成 item 对象。查询用 `{"action":"status","args":{"project":"工程名","job":"任务号","details":true}}`。publish 和 pbook_batch 的录音并行参数为 voiceWorkers。

### 听审命令

只能看图、不能实听的模型走[人工审核](crew.md#人工审核)。Windows 2.1.5 起，配音文件可用后即交给[独立审核员逐段实听](crew.md#逐段配音听审)。用 `crew 稿.json` 找 `parallel.listen`，再用 `listen 稿.json s14` 取实际文件、区间和完整编号。命令仅返回听审所需资料，审核员须另用音频工具播放或收听。常规分幕直接听完整文件，整轨按返回秒数截取本幕听全。已有工程可把文件名换为工程名。无需等静态美术齐备。

实听者每次只提交一幕。用 `listen 稿.json s14 --decision reject --stamp 完整编号 --reviewer 审核员标识 --rhythm "本幕节奏和具体停连" --quality "本幕台词发音和音质问题及改法"`。决定为 `pass` 或 `reject`。两项意见须分别具体填写，各至少六个字，不能照抄模板。禁止自动填入通过结论。MCP 的 `pbook_edit` 用 `{"action":"listen","args":{"project":"工程名","scene":"s14"}}` 取音频信息，实听后再在 args 里加 `stamp`、`reviewer`、`rhythm`、`quality`、`decision`。未入库稿可传 `item`。

- 听审记录保存在工程的「配音听审」目录。编号绑定工程、幕号、台词、表演提示、文件路径、音频内容及区间。只改动作时可复用同一段已通过的配音。退回版本不得直接改判，修改后重新听审。审核员可将先前通过的版本退回。
- `proof --mix` 和 `build` 会拦截未通过听审的分幕稿，包括导入录音、整轨分幕和补录。即使只查一幕，混音仍覆盖整书。制书时才补录会停在听审环节，审核员复听通过后重新校样再制书。已发行的书包仍可播放。恢复的既有精调时间轴保留原声，不自动生成分幕听审单。
- 再次交付旧分镜时，旧录音没有听审单就标为待听。只有实际听过的审核员可补签。整片混音与压缩成品另验收，检查衔接、字幕、响度和音画同步。

## MCP

`mcp-config` 输出本机配置。通过 pbook_edit 传 action 与 args，先 projects / create / see，再用 prepare 取检查图和编号。实际看完后 accept 的 args 包含 project、stamp、note。用 proof、publish 和 pbook_play 完成。传未入库短稿时，prepare 和 accept 都用 args.item。pbook_assets 查素材，pbook_rig 查询动作或姿势，pbook_preview 抽帧。pbook_batch 只处理已核准的稿件。
