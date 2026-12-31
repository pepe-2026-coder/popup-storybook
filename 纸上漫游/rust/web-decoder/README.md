# 横版 WebAssembly 解码器

这个 crate 单独构建，在浏览器中按幕、按时间计算骨骼姿势、接触、纸件投影和镜头。编译时直接引用 `../src/rig.rs`、`stage.rs`，由 `build.rs` 提取原生引擎的时间插值、纸件几何、投影、翻页和排序代码。原生源码的相关函数若改名或拆分，需同步检查提取边界，再构建和测试。

## 离线重建

在本目录使用已安装 `wasm32-unknown-unknown` 目标、已有 Cargo 依赖缓存的 Rust 工具链，以及 Node.js。以下 PowerShell 命令只写入当前目录。

```powershell
cargo build --locked --offline --release --target wasm32-unknown-unknown --target-dir target
if ($LASTEXITCODE -ne 0) { throw 'WebAssembly build failed' }
Copy-Item -LiteralPath 'target\wasm32-unknown-unknown\release\decoder.wasm' -Destination 'decoder.wasm' -Force
node verify.cjs
```

更新 `decoder.wasm` 后需重新构建内嵌它的编辑器，重新导出的 HTML 才含新版解码器。

运行 `node verify.cjs <展开稿.json> --all` 可逐帧验证实际工程。省略 `--all` 时每幕抽五帧。输入若为仅含已定时台词、尚无 ratios 的 timeline.json，脚本会在内存中还原时间信息，并以方形占位宽高比测试动作。核对真实构图应传入导出的含 ratios 分镜。验证不改写输入文件。

## 调用约定

`decoder.wasm` 无外部导入。每个实例持有一本书和一份临时输出。调用 `alloc(n)` 获取输入指针，复制 n 字节 UTF-8 JSON 后调用 `init(ptr,n)`。输入上限为 64 MiB，分配失败返回 0。JSON 包含 `shots`、`fps`、`ratios`。分镜须已展开场景、骨骼和 `_seconds`、`_anchors` 等时间字段。ratios 以素材 ID 为键，值为可见部分宽除以高。

`init` 和 `scene(i,t)` 返回 JSON 指针，用 `len()` 取得字节数。每次调用后从最新的 `memory.buffer` 读取，下一次调用前消费完结果。初始化成功返回 `{"ok":true}`，输入和解码错误返回 `{"error":"…"}`。i 从 0 开始，t 以幕内秒数计。叠化由播放器分别解码两幕后合成。

结果中 `cam` 的角度按度，`turn` 是原始翻页进度或 null。纸件按绘制顺序排列，包含单独的口袋前片。`q`、`sq`、`front` 使用 1920×1080 屏幕坐标，前两者沿原图左上、右上、右下、左下排列。连续且同名的非空 `weld` 表示同一角色的融合组。`shadow` 为原始阴影系数，投影不透明度为 `shadow * a * 0.24`。`floor` 依次为接触阴影中心 x、y、半径和每层椭圆不透明度，关节的接触阴影强度为零。
