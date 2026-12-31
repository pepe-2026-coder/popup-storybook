---
name: popup-storybook
description: 用绘本小导演制作、修订或批量生成立体绘本 PBook 和矢量动画。适用于导演确认需求、制片看板与断点续作、剧组并行制作、素材检索、骨骼动作、分幕配音与听审、人工审核看板、横竖屏校样、导出离线 HTML、MP4 和压缩高清母版。
---

# 绘本小导演

**开工先沟通。** 新作或重大改版由导演先读[剧组分工与交接](references/crew.md)，复述已知需求，集中确认未定的横版／竖版／双版、受众、时长、故事角色、视听风格和交付规格。用 [studio](references/studio.md) 登记提案交用户确认，未确认前不派工、不录音、不制作。已明确的选项不重复问。局部修改沿用已确认的要求。

**导演负责分工与合稿。** 可独立的段落和工种交给多个 Agent 并行推进，按实际能力指定独立审核员 Agent 或[人工审核员](references/crew.md#人工审核)。模型只能看图或不能听音频时，用制片看板交人实听和看片。台词定稿即后台录音，与美术同步。每段录完即交审核员[逐段完整实听](references/crew.md#逐段配音听审)，通过后才可交给对位和剪辑。禁止自审、抽听代替逐段审核或自动通过。按[制片计划](references/studio.md)领取任务、登记完整分镜、交接和统计消耗。用 `studio show 工程名` 续作，`crew 稿.json` 核对阻塞，`board 工程名 --no-open` 提供实时看板。

Windows 调用本技能 `scripts/pbook.ps1`，下文省略路径。先用 `projects 关键词`、`find 关键词 --view ids --limit 5` 和 `help 主题`，只取需要的局部数据。制书只用 Rust 编辑器的短 JSON 或 MCP。禁止查看、恢复或执行旧 Python 引擎、旧压缩包及历史制书脚本。常规制作不读源码、不另写生成脚本。

1. 先定故事与逐幕动作，复用已有角色和风格。可导入外部图片或用内置矢量画室绘制。查 [SQLite 检索、矢量和独立动作](references/vector.md) 了解 `vector`、`motion`、关节映射和可选的轮廓融合。用 `example`、`rig example` 或 `series` 起稿，新稿加 `reviewRequired:true`。按需查[短分镜](references/pbook.md)或[骨骼](references/rig.md)。
2. **动画前逐集完成[准备检查](references/preflight.md)**。先完成纸偶、道具与握点，给新纸偶逐关节设限位。用[骨骼审查页](references/rig.md#骨骼审查页)试摆，确认遮挡、接触与松手，再记录演出。执行 `prepare 稿.json`，逐张查看 assets 和双版 poses，异常先修后复检。仅由实际看过的 Agent 执行 `accept 稿.json 检查编号 --note 具体复核结果`。禁止自动签收。检查未过禁止做动画、出书或导视频。
3. [配音](references/pbook.md#配音)用 `record` 或导入录音。`status` 查录音任务，`listen` 逐幕记录听审，退回须修正后复听。语音组件只做配音，原创配乐与拟音用 Sound。准备检查和配音听审都通过后，`proof 稿.json --mix` 复核整片实际声音、字幕、画面与动作。改稿用 `see`、`tune`，修改后重做相关检查。旧书用 `restore` 保留原声和精调镜头。
4. `build 稿.json` 制书。核对[首帧裁切](references/cover.md)，保留旧版本。所有项目共用应用的「书架」和「绘本播放器.cmd」，交付书包与公共播放器入口，不给每个项目复制播放器或依赖。
5. 按要求可另交[离线网页](references/pbook.md#离线网页)，单文件含动画、声音和解码器。仅在用户要求视频时，按指定画幅[先生成后压缩](references/pbook.md#先生成后压缩)。默认保留 H.264 高清母版，另存 HEVC 小体积版，验收音画并记录体积和耗时。用户指定的格式与兼容性要求优先。
