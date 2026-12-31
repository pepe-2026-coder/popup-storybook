# 纸上漫游 · UGOS Pro

面向 x86-64 的只读局域网播放器。复用 `../rust/src/lib.rs`，NAS 直接读书包、渲染画面、混合音轨。浏览器按音轨时钟预取画面。无需预转码。安装和访问方式见[安装说明](安装说明.md)。

## 构建和复查

1. 在 Windows 上准备 PowerShell 7.4 或更新版、Rust MSVC、Node.js 和 npm、系统 `tar.exe`。首次运行 `rustup target add x86_64-unknown-linux-gnu`。在此目录运行 `pwsh -NoProfile -File ./build.ps1`。脚本下载后校验锁定的 Debian 依赖和 Skia，用 rust-lld 交叉编译。镜像包含中文字体和依赖许可，书库另行挂载。
2. 将生成的 `../rust/target/ugos/cn.paperwalk.docker.reader` 整个目录复制到 x86-64 Linux。按照[绿联 Docker 应用开发文档](https://developer.ugnas.com/us/doc/backend/quick-start/develop-docker-app)准备 ugcli。在该目录执行以下命令。再次发布同一版本时递增构建号。

```sh
ugcli check
ugcli pack --build 1 --arch amd64 --product-series nasync
```

3. 将完整的 `build_dir` 带回 Windows，运行 `pwsh -NoProfile -File ./release.ps1 -BuildDir <build_dir路径>`。脚本核对官方产物元数据、镜像和压缩包，将结果写到公共目录 `../绿联NAS-Intel`。仅在该目录交付一次。修改版本时同时更新 Cargo 清单、锁文件、镜像标签、项目清单、Compose 和安装说明。
4. 在可信局域网用实际绘本复查登录前的书库拦截、中文合集搜索、字幕、跳幕、连续播放、断点续读和退出。测试容器需保持只读根目录和独立的可写 /tmp。上线前在目标 NAS 确认固件授权、书库权限、电视浏览器兼容性。
