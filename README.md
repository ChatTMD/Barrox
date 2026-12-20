# Barrox

在 Windows 10 / 11 x64 文件资源管理器中直接预览图片和视频缩略图。无需后台常驻，不改变默认打开方式。

**[下载 Windows x64 版](https://github.com/ChatTMD/Barrox/releases/latest)**

<img src="assets/settings.png" width="688" alt="Barrox 缩略图设置">

[视频格式](assets/settings-video.png) · [共享缓存](assets/settings-cache.png) · [应用效果](assets/settings-applied.png)

## 使用

1. 将 ZIP 完整解压到固定目录，运行 `barrox.exe`，勾选格式后点击 **应用**。
2. 在资源管理器中切换到中等或更大的图标，按 F5 刷新。旧缩略图仍未更新时，可在 **缓存** 中按需清除 Windows 共享缓存。
3. 移动或删除程序前，点击 **取消** 恢复原有缩略图设置。

顶部 **图片**、**视频**、**缓存** 页签切换时会保留勾选和页码。图片和视频各有一个 **全选**，一次勾选或清空该分类所有分页的格式。修改格式后点击 **应用** 保存。

### 视频缩略图

**胶片边框** 默认开启，由 Windows 资源管理器绘制。开关会立即保存，只作用于 Barrox 接管的视频格式。实际显示取决于系统和文件关联。取消接管后恢复原有的边框设置。

进入 **视频**，拖动 **取帧** 滑块，或将鼠标放在滑轨上滚动，每格调整 1%。松开滑块即保存，无需再次点击 **应用**。默认 0% 取首帧，50% 取视频中间的画面，100% 取最后可解码的一帧。

时长未知、无法定位或解码超时时，可能只能取得首帧或附近的画面。调整取帧位置后，Windows 可能继续显示已缓存的缩略图。

### Windows 共享缓存

Barrox 生成缩略图后由 Windows 统一缓存。**缓存** 页签显示当前用户的共享缩略图缓存大小，切换到该页可打开系统缓存目录或清除缓存。清除后，资源管理器和其他应用会在下次浏览时重新生成缩略图，原始文件不受影响。

旧版 Barrox 的独立缓存不再使用，升级时会保留已有文件。

### 检查更新

打开设置窗口时，Barrox 会在后台检查 GitHub 最新正式版。也可以点击标题栏的 **检查更新**。发现新版后，先保存需要保留的勾选，再点击 **更新至 v…** 并确认。Barrox 会下载 Windows x64 运行包，核对大小和 SHA-256，替换程序文件并自动重启。更新需要当前目录的写入权限。

## 支持格式

- **图片（95 种）**　JPG、PNG、WebP、HEIC、HEIF、AVIF、JXL、GIF、TIFF、SVG、PSD、PSB、AI、PDF、EPS、RAW 等。
- **视频（78 种）**　MOV、MP4、MKV、AVI、WebM、M4V、WMV、FLV、M2TS、MXF 等。

<details>
<summary>查看全部 173 个扩展名</summary>

**图片**

JPG、JPEG、PNG、WEBP、GIF、BMP、HEIC、HEIF、AVIF、JXL、TIF、TIFF、SVG、ICO、JPE、JFIF、JIF、JFI、JPS、MPO、DIB、CUR、APNG、HIF、HEICS、HEIFS、AVIFS、PSD、PSB、PSDT、AI、AIT、PDF、EPS、EPSF、DDS、EXR、HDR、RGBE、DPX、JP2、J2K、J2C、JPC、JPF、JPX、JLS、QOI、TGA、PCX、PBM、PGM、PPM、PAM、PFM、PNM、XBM、XPM、RAS、SGI、RGB、RGBA、BW、SUN、PIC、WDP、HDP、JXR、INSP、RAW、DNG、CR2、CR3、CRW、NEF、NRW、ARW、SR2、SRF、RAF、ORF、RW2、RWL、PEF、X3F、SRW、IIQ、3FR、FFF、ERF、MRW、KDC、DCR、MEF、MOS

**视频**

MOV、MP4、MKV、AVI、WEBM、M4V、WMV、FLV、TS、MTS、M2TS、MXF、MPG、MPEG、M2V、M1V、VOB、VRO、MOD、TOD、M2T、M2P、MPV、MPE、MPV2、MPEGTS、QT、3GP、3G2、3GPP、3GPP2、F4V、ASF、WTV、DVR-MS、RM、RMVB、RV、OGV、OGM、DIVX、XVID、DV、DIF、GXF、NUT、NSV、Y4M、IVF、H264、264、AVC、HEVC、H265、265、H266、266、VVC、AV1、MJPEG、MJPG、MJ2、M4S、ISMV、MK3D、AMV、BIK、BK2、SMK、ROQ、YUV4MPEG、MPEG1、MPEG2、MPV1、MPEG4、LRV、INSV、360

</details>

### Adobe 文件预览

- **PSD、PSB、PSDT**　优先读取内嵌预览。预览缺失或尺寸过小时，尝试读取合成图，支持未压缩、RLE、ZIP 和 ZIP 预测压缩。不会逐层重绘。没有可用预览和合成图时，可在 Photoshop 保存时启用最大兼容性。
- **AI、AIT、PDF**　可读取内嵌的 XMP 缩略图，或通过 Windows 渲染 PDF 的第一页。建议在 Illustrator 保存时勾选「创建 PDF 兼容文件」。
- **EPS、EPSF 及旧式 AI**　需要内嵌 TIFF 或 XMP JPEG 预览，Barrox 不执行 PostScript。

超大文档可能只能显示内嵌预览。预览清晰度受文件中保存的缩略图尺寸影响，CMYK 和高位深图像的颜色可能与编辑器有差异。

实际显示取决于文件编码和可用解码器，部分 RAW、加密视频或损坏文件可能无法预览。
