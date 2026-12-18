# Barrox

在 Windows 10 / 11 x64 文件资源管理器中直接预览图片和视频缩略图。无需后台常驻，不改变默认打开方式。

**[下载 Windows x64 版](https://github.com/ChatTMD/Barrox/releases/latest)**

<img src="assets/settings.png" width="688" alt="Barrox 缩略图设置">

[视频格式](assets/settings-video.png) · [缓存设置](assets/settings-cache.png) · [应用效果](assets/settings-applied.png)

## 使用

1. 将 ZIP 完整解压到固定目录，运行 `barrox.exe`，勾选格式后点击 **应用**。
2. 在资源管理器中切换到中等或更大的图标，按 F5 刷新。旧缩略图仍未更新时，可在 **缓存** 中清除对应缓存。
3. 移动或删除程序前，点击 **取消** 恢复原有缩略图设置。

### 视频取帧

进入 **视频格式**，拖动 **取帧** 滑块，或将鼠标放在滑轨上滚动，每格调整 1%。松开滑块即保存，无需再次点击 **应用**。默认 0% 取首帧，50% 取视频中间的画面，100% 取最后可解码的一帧。

时长未知、无法定位或解码超时时，可能只能取得首帧或附近的画面。Windows 可能继续显示已缓存的缩略图，可先按 F5 刷新。仍未变化时，可在 **缓存** 中按需清除 Windows 共享缩略图缓存，这会影响其他应用的缩略图。

### 检查更新

打开设置窗口时，Barrox 会在后台检查 GitHub 最新正式版。也可以点击标题栏的 **检查更新**。发现新版后，先保存需要保留的勾选，再点击 **更新至 v…** 并确认。Barrox 会下载 Windows x64 运行包，核对大小和 SHA-256，替换程序文件并自动重启。更新需要当前目录的写入权限。

## 支持格式

- **图片（88 种）**　JPG、PNG、WebP、HEIC、HEIF、AVIF、JXL、GIF、TIFF、SVG、PSD、RAW 等。
- **视频（78 种）**　MOV、MP4、MKV、AVI、WebM、M4V、WMV、FLV、M2TS、MXF 等。

<details>
<summary>查看全部 166 个扩展名</summary>

**图片**

JPG、JPEG、PNG、WEBP、GIF、BMP、HEIC、HEIF、AVIF、JXL、TIF、TIFF、SVG、ICO、JPE、JFIF、JIF、JFI、JPS、MPO、DIB、CUR、APNG、HIF、HEICS、HEIFS、AVIFS、PSD、DDS、EXR、HDR、RGBE、DPX、JP2、J2K、J2C、JPC、JPF、JPX、JLS、QOI、TGA、PCX、PBM、PGM、PPM、PAM、PFM、PNM、XBM、XPM、RAS、SGI、RGB、RGBA、BW、SUN、PIC、WDP、HDP、JXR、INSP、RAW、DNG、CR2、CR3、CRW、NEF、NRW、ARW、SR2、SRF、RAF、ORF、RW2、RWL、PEF、X3F、SRW、IIQ、3FR、FFF、ERF、MRW、KDC、DCR、MEF、MOS

**视频**

MOV、MP4、MKV、AVI、WEBM、M4V、WMV、FLV、TS、MTS、M2TS、MXF、MPG、MPEG、M2V、M1V、VOB、VRO、MOD、TOD、M2T、M2P、MPV、MPE、MPV2、MPEGTS、QT、3GP、3G2、3GPP、3GPP2、F4V、ASF、WTV、DVR-MS、RM、RMVB、RV、OGV、OGM、DIVX、XVID、DV、DIF、GXF、NUT、NSV、Y4M、IVF、H264、264、AVC、HEVC、H265、265、H266、266、VVC、AV1、MJPEG、MJPG、MJ2、M4S、ISMV、MK3D、AMV、BIK、BK2、SMK、ROQ、YUV4MPEG、MPEG1、MPEG2、MPV1、MPEG4、LRV、INSV、360

</details>

实际显示取决于文件编码和可用解码器，部分 RAW、加密视频或损坏文件可能无法预览。
