# Barrox

在 Windows 10 / 11 x64 的文件资源管理器里直接查看照片和视频缩略图。设置窗口、Shell 扩展、流读取和图像处理主体使用 Rust 编写，另有一层 C 代码对接 FFmpeg。无需后台常驻，也不改变双击文件时的默认应用。

<img src="assets/settings.png" width="688" alt="Barrox 深色主题下的图片格式选择">

<details>
<summary>查看浅色主题、应用后的界面和缓存设置</summary>

<img src="assets/settings-video.png" width="688" alt="浅色主题下的视频格式选择">
<img src="assets/settings-applied.png" width="688" alt="已应用全部格式，勾选了显示打开应用图标">
<img src="assets/settings-cache.png" width="688" alt="Barrox 缓存与 Windows 共享缓存的示例路径和大小">

</details>

## 开始使用

从 GitHub 下载的源码需要先[构建](#从源码构建)，完成后再按以下步骤启用缩略图。

1. 打开成品目录 `dist\barrox`，将整个文件夹放到准备长期使用的位置。保留 EXE 和同目录下的所有 DLL。
2. 双击 `barrox.exe`。首次打开时预选全部格式。点击图片或视频卡片可切换整组格式。卡片右侧显示 **启用** 或 **关闭**，有任一格式勾选即显示 **启用**。也可以在下方逐个点选。点击页码胶囊的左半边或右半边可向前或向后翻页，也可使用滚轮或左右方向键。
3. 点击右下角的 **应用**。按钮左侧显示当前勾选数和格式总数，例如 **12/166 项**。成功后右侧由 **应用** 变为 **取消**。点击按钮内的文字或数量都可执行同一操作。更改勾选后，点击 **应用** 更新生效的格式。只想处理 iPhone 照片和视频时，可以先点击显示「启用」的图片和视频卡片清空勾选，再选图片下的 HEIC、HEIF 和视频下的 MOV、MP4，最后应用。
4. 在资源管理器中选择中等、大或超大图标，按 F5 刷新。设置窗口可以关闭。默认使用 Windows 共享缩略图缓存。

**显示打开应用图标**　勾选主窗口底部的此项，可在资源管理器缩略图右下角显示关联应用的小图标，取消勾选即可隐藏。这个选项直接更改当前用户的 Windows 文件夹选项，对所有支持此图标的文件类型生效，无需再点「应用」。它不会改变默认打开方式。取消 Barrox 缩略图或关闭程序后，Windows 仍保留此设置。

**切换主题**　在主窗口左下角点击 **浅色** 或 **深色**，主窗口、缓存页和 Barrox 弹窗会一起换色。首次启动默认使用深色。主题偏好自动保存在当前用户的 `HKCU\Software\barrox\Appearance`，无需点击「应用」，也不会改变已选格式。

**停用或卸载**　点击右下角的 **取消** 即可恢复原来的缩略图处理器，窗口内保留当前勾选，方便再次应用。若有未提交的格式更改，可先点击仍显示「启用」的卡片清空勾选，再点右下角的 **取消**。确认按钮变回 **应用** 后即可关闭窗口，再移走或删除程序目录。若 DLL 仍被 Windows 使用，请稍后重试，必要时注销再登录。升级或移动程序前也建议先停用。

格式关联写入当前用户的 `HKCU\Software\Classes`。Barrox 在 `HKCU\Software\barrox\Previous` 保存原有缩略图处理器的值，批量修改使用注册表事务。停用时只还原仍指向 Barrox 的项目，保留其他软件后来做的更改。无需以管理员身份运行。

## 缩略图缓存

主窗口的 **缓存** 卡片显示 Barrox 与 Windows 共享缩略图缓存的合计占用。点击卡片可查看各自的路径，缓存大小显示在对应的 **清除** 按钮左侧。窗口打开时每 3 秒在后台更新一次，最小化时暂停。切换目录或清理缓存后立即重新统计。若其中一项不可用，卡片显示已知的最低占用。点击右上角的 **返回** 或按 **Esc** 回到格式页。清理确认框默认聚焦 **取消**，可用 Tab 或左右键切换，回车执行。按 Esc 或点击弹窗外部可取消，点击主窗口不会触发底下的按钮。缓存设置立即保存，不影响尚未应用的格式选择。

- **Windows 共享缓存**　资源管理器通常先查询[系统缩略图缓存](https://learn.microsoft.com/zh-cn/windows/win32/api/thumbcache/nn-thumbcache-ithumbnailcache)。路径由 Windows 管理，通常是 `%LOCALAPPDATA%\Microsoft\Windows\Explorer`。占用统计只计入 `thumbcache*.db`。点击该行的 **清除** 并确认后，Barrox 调用 Windows 的缩略图清理组件，会影响当前用户的其他文件夹和应用。再次浏览时 Windows 会按需重建，数据库可能很快重新出现。
- **Barrox 缓存**　默认关闭。点击「Barrox 缓存」标题右侧的开关或状态文字即可切换。开启后默认使用 `%USERPROFILE%\AppData\LocalLow\barrox-thumbnails-v1`。点击路径栏右侧的 **更改** 可选择其他本地位置，程序会创建专用子目录并开启缓存。**恢复默认** 切回默认目录并开启缓存。尽量选择仅自己可访问的位置，缩略图可能包含私人内容。
- **清除缓存**　确认后仅删除当前目录中带 Barrox 标记的缩略图文件。关闭开关、停用格式或更换路径都会保留旧缓存，想释放空间可以先清理再切换。清理两种缓存都不会删除原图或视频。若要彻底重新解码，请先清除 Barrox 缓存，再清除系统缓存。
- **生成与复用**　Windows 命中已有缩略图时不会调用扩展。Barrox 收到不超过 512 像素的请求后，按请求尺寸、文件大小、流提供的修改时间及首中尾采样生成 SHA-256 键。最多保留 512 个压缩缩略图，槽位冲突时替换旧项。若文件大小和时间都未变，且只改动了未采样区域，可能需要手动清理。目录不可写时仍可直接解码。路径与开关保存在 `HKCU\Software\barrox\ThumbnailCache`。

## 格式与限制

当前可勾选 **88 个图片扩展名、78 个视频扩展名**。完整列表见设置窗口和源码 `src/registry.rs` 的 `GROUPS`。扩展名决定 Windows 是否可以调用 Barrox，实际能否出图还取决于文件内部编码和可用解码器。

| 类别 | 代表格式 | 处理方式 |
| --- | --- | --- |
| 照片、动画和图标 | JPEG、PNG、WebP、GIF、TIFF、BMP、ICO、APNG | Windows Imaging Component（WIC）优先，适用时复用内嵌预览。动画和多页文件仅取静态帧 |
| 手机照片和新格式 | HEIC、HEIF、AVIF、JXL、JP2 | 常见 HEIF / AVIF 容器优先走 FFmpeg，部分分块图片按网格合成 |
| 设计与摄影 | PSD、EXR、DDS、TGA、HDR、SVG、DNG、CR2、CR3、NEF、ARW、RAF | 依赖合成图层、系统 RAW 解码器或内嵌 JPEG。SVG 仅绘制基本矢量图形，不加载外部资源，文字与嵌入图片可能缺失 |
| 视频 | MOV、MP4、MKV、WebM、AVI、FLV、M2TS、WMV、MXF、OGV | 从流读取首个可解码画面，支持常见的 H.264、HEVC、AV1、VP9 等编码。开头全黑的视频可能显示黑帧 |

没有覆盖所有已知格式的保证。加密视频、缺少初始化数据的片段、特殊相机 RAW、损坏文件、超大图像和部分 HDR、透明或多图层内容可能无法显示或存在色差。系统已有的第三方处理器和组织策略也可能影响显示。对某一格式效果不理想时，可单独取消该项并应用。

## 速度和原理

- `barrox_shell.dll` 实现 [Windows 缩略图处理器](https://learn.microsoft.com/en-us/windows/win32/shell/thumbnail-providers) 的 `IInitializeWithStream` 和 `IThumbnailProvider`，保留系统默认进程隔离。按请求尺寸等比缩放，返回 32 位预乘透明度位图，长边最多 2048 像素。
- `barrox_media.dll` 使用 FFmpeg 的自定义 I/O，从 Shell 提供的流按需读数据。视频无需逐文件启动 ffmpeg.exe，也不生成旁路文件。限制单次读取总量和探测时长，避免长时间扫描。超时为协作式限制，无法强行打断阻塞中的驱动或解码器。
- 本机合成样本测试请求 256 像素缩略图，连续调用时，3024×4032 的 HEIC 约 23 ms，3840×2160 的 HEVC MOV 约 50 ms。此处测量的是直接调用 COM 接口的单文件耗时，不含资源管理器调度和目录遍历。首次加载、复杂画面、磁盘、网盘及缓存状态都会影响实际速度。

## 故障排查

- **只见文件图标**　检查资源管理器的文件夹选项，在“查看”里取消“始终显示图标，从不显示缩略图”。确认对应格式已勾选，且右下角显示 **取消**。
- **图片仍是旧的**　先用新文件验证，再尝试重新打开文件夹。必要时在 **缓存** 中清除缓存。若系统组件不可用，可用 Windows 磁盘清理工具仅勾选“缩略图”。Barrox 不会自动清空系统缓存或重启资源管理器。
- **缺少解码组件**　请恢复整个成品目录。若移动过目录，请在新位置重新应用设置。不要将不明来源的 DLL 放入程序目录。

## VS Code 快速预览

以下快捷键适用于保留了本地 `.vscode` 预览配置的开发工作区。GitHub 源码包不含编辑器配置，请使用下方的 PowerShell 命令构建。

用 VS Code 打开 Barrox 项目，在本项目的源文件里按 **F5**。多项目工作区首次运行时，选择 **Barrox · 编译并启动开发预览**。按 **Shift + F5** 关闭本次预览。预览使用 VS Code 内置的 JavaScript Debug Terminal 调用 PowerShell，支持编译、启动和停止，不提供 Rust 断点调试。

预览和成品窗口的标题都是 Barrox，使用独立的窗口类。F5 复用 `target\package` 下的编译缓存，从 `target\preview\barrox.exe` 启动，不更新发布包。预览启动不修改注册表。点击应用时注册的是预览目录下按内容分开的扩展副本，避免 Windows 正在使用的 DLL 阻止下次编译。长期使用建议先在预览窗口点击右下角的 **取消**，再从成品目录应用。若只想看界面，直接关闭即可。

## 从源码构建

使用 Windows x64、PowerShell 7、Rust stable MSVC 工具链、Visual Studio C++ Build Tools 和 Windows SDK。媒体桥接需要 Zig 0.14.1 的 C 编译器和 Python 3.10+。在 x64 开发者 PowerShell 中运行以下命令，替换 Zig 路径。

```powershell
$env:RUSTFLAGS = '-Ctarget-feature=+crt-static -Clink-arg=/IGNORE:4099'
.\package.ps1 -Zig 'C:\Tools\zig\zig.exe'
```

脚本按 Cargo.lock 构建 Rust 代码，下载并校验固定 SHA-256 的媒体组件和头文件，编译媒体桥接，运行测试，只将程序和 8 个运行所需的 DLL 放入 `dist\barrox`。说明文档、截图和许可文本保留在项目目录。构建过程不会启用缩略图。也可以指定 `-MsvcRoot` 指向包含 `VC\Tools\MSVC` 和 `Windows Kits\10\Lib` 的工具目录。

```powershell
.\build.ps1                 # 仅编译 Rust 部分和探针
.\build.ps1 test            # 比例、方向、分页选择、注册表事务回滚、窗口绘制
.\build.ps1 clippy
.\target\package\release\examples\probe.exe 'D:\Samples\photo.heic' 'D:\Samples\clip.mov'
.\target\package\release\examples\probe.exe --shell 'D:\Samples\clip.mov'
```

默认探针直接加载 `target\package\release\barrox_shell.dll`，输出尺寸、角点颜色、耗时，并检查媒体库释放，不需要注册。请先运行完整构建以准备媒体组件。`--shell` 调用 Windows 当前的缩略图服务，可能命中系统缓存或其他已注册的处理器。

本机用 40 个合成样本检验了 35 种扩展名的位图返回，包括带 EXIF 方向的 JPEG 和带旋转矩阵的 MOV。另用临时专用扩展名验证了 Windows Shell 能调用 Barrox。尚未逐一验证所有相机、容器、编码和系统环境。

## 媒体组件

图形界面使用 Win32 和 GDI+，SVG 使用 resvg，JPEG XL 使用 jxl-oxide。精简版保留原有扩展名选项，使用独立的 dav1d 软件解码器处理 AV1 和 AVIF。与旧版完整 FFmpeg 相比，少数外部解码器及特殊编码可能不可用。运行时无需 Python、Qt 或外部 FFmpeg 程序。

- FFmpeg 9.0.2 的五个共享库取自 [PySide6 Addons 6.12.1](https://pypi.org/project/PySide6-Addons/6.12.1/) 的 Windows x64 包，使用[对应源码](https://ffmpeg.org/releases/ffmpeg-9.0.2.tar.xz)中的头文件。许可证见 `target/package/release/FFmpeg-LICENSE.txt`。
- dav1d 1.5.5 来自 [PyAV 19.1.0](https://pypi.org/project/av/19.1.0/) 的 Windows x64 包。[上游源码及许可](https://github.com/videolan/dav1d/tree/1.5.5)对应构建后生成的 `target/package/release/dav1d-LICENSE.txt`。
- `scripts/media.py` 包含下载地址、校验值和桥接编译步骤。对外分发前请核对各依赖的许可与对应源码要求。
