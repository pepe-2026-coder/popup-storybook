# 查素材、画矢量和复用骨骼动作

通过技能的 `scripts/pbook.ps1` 调用。PowerShell 里给 `@编号` 加引号。下面的豆豆示例依赖本地素材，换库时用实际搜索结果。

## 先查编号，再读一层或一个关节

```powershell
find 微笑 --type vector --view ids --limit 3
vector source "@豆豆笑脸" --layer 微笑
find 末端 --type motion --limit 3
motion read "@左右弯腰" --joint 末端
```

SQLite 索引可按编号、名称、类别、风格、标签、图层或关节名查连续子串。`--type` 支持 `image`、`vector`、`motion`、`audio`。指定类型默认最多 6 条摘要。用 `--view brief` 看摘要，确需完整目录字段再用 `--view full`。排查漏项用 `index status` 和 `find 微笑 --plan`，需要重建索引时用 `index rebuild`。

MCP 用 `pbook_assets` 传 `{"action":"search","query":"微笑","type":"vector","view":"ids","limit":3}`，再用 `pbook_vector` 的 `source` 传 `id,layer`，或 `pbook_motion` 的 `read` 传 `id,joint`。

## 原生矢量素材

画稿顶层 `"paper":true` 或画室「纸纤维质感」开关让播放器在本地坐标生成纸纹，默认关闭。画室预览近似效果，以 `vector render` 或双版校样为准。轮廓融合组沿用底层部件的设置。做剪纸角色时用分层路径表现暗边、折痕和高光。

- 外部图片按 `help asset` 登记。手绘、钢笔、节点编辑和布尔操作用 `vector open` 打开内置画室。需要直接写画稿时，用 `vector example --out 新稿.json` 和 `help vector`。画板左上为原点，图层从后往前排列，路径支持绝对坐标 M、L、Q、C、Z。
- `vector boolean 参数.json` 对 2 至 32 条闭合路径做静态运算。传 `{"op":"difference","paths":["M0 0L40 0L40 40L0 40Z","M10 10L30 10L30 30L10 30Z"]}` 从底层减去上层，返回的 `d` 放回画稿。另支持 `union`、`intersect`、`xor`。
- `vector save 新稿.json` 保存可编辑草稿，`vector list` 和 `vector read 稿名` 查草稿。用 `vector register 新稿.json --id 小树 --kind 道具` 登记原生 `.pvec`，引用返回的实际编号。图层查询用于局部检查，修改后要提交完整画稿。需要位图预览时才用 `vector render 新稿.json --out 预览.png`。

## 动作与外观分别复用

1. `motion example` 查看结构。用 `motion register 动作.json` 登记独立的 `.pmotion`，例如 `{"version":1,"id":"弯腰","tracks":{"根部":[[0,0],[0.5,22],[1,0]]}}`。点对是幕内进度和角度。画室负责造型，绑定与关键帧在分镜或 MCP 中设置。
2. 在角色上写 `{"rig":"杏豆","motion":"@左右弯腰","jointMap":{"根部":"腰","末端":"头"}}`。从动作关节映射到角色关节，同名可省略，显式 `null` 忽略该轨。可用角色的 `tracks` 局部覆盖。换角色要按[骨骼速查](rig.md)复核骨长、方向和接触点。
3. 剪纸风保留分件线。需要连续外轮廓时，在同一角色需要融合的部件上写相同的 `"weld":"豆身"`，让组内 `order` 相邻。每件只留一个可见、闭合、有填充且在画板内的矢量层，填色和描边颜色组内一致。轴心处要有重叠，眼睛、花纹、道具单独放在组外。骨骼 `pivot` 以可见部件外接框左下角为原点。
4. 按[准备检查](preflight.md)逐集检查。融合部件在弯曲极限和经过中立姿势时都要查前后帧，留意透明缺口、断开和描边。书包保留矢量原件与动作数据，在公共播放器的书架中验收。
