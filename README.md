<p align="center">
  <img src="assets/barrox.svg" width="72" alt="Barrox 图标">
</p>

<h1 align="center">Barrox</h1>

<p align="center">
  <a href="https://github.com/ChatTMD/Barrox/releases/download/v0.12/Barrox-v0.12-win-x64.zip"><img src="https://img.shields.io/badge/%E4%B8%8B%E8%BD%BD%E6%AD%A3%E5%BC%8F%E7%89%88%E6%9C%AC-v0.12-c45113" alt="下载正式版本 v0.12（Windows x64 ZIP）" width="128" height="20"></a>
</p>

<p align="center">Barrox 是一款 Windows 缩略图工具，可以在文件资源管理器中预览图片和视频。</p>

<p align="center">
  <a href="assets/settings.png"><img src="assets/settings.png" width="48%" align="middle" alt="选择需要生成缩略图的图片格式"></a>
  <a href="assets/settings-video.png"><img src="assets/settings-video.png" width="48%" align="middle" alt="选择视频格式，调整取帧位置和胶片边框"></a>
</p>

<p align="center">
  <a href="assets/settings-cache.png"><img src="assets/settings-cache.png" width="48%" align="middle" alt="查看 Windows 共享缩略图缓存"></a>
  <a href="assets/settings-applied.png"><img src="assets/settings-applied.png" width="48%" align="middle" alt="应用缩略图设置后的界面"></a>
</p>

- **图片预览**　支持 JPG、WebP、HEIC、AVIF、PSD、AI、PDF、RAW 等 95 种图片和文档扩展名。
- **视频预览**　支持 MP4、MOV、MKV、AVI、WebM 等 78 种视频扩展名。拖动「取帧」滑块选择画面，也可关闭胶片边框。
- **格式选择**　「图片」和「视频」可以分别全选。切换页签会保留勾选和页码，点击「应用」保存。
- **共享缓存**　在「缓存」中查看占用、打开目录或清除 Windows 共享缩略图缓存。清除后，系统会在下次浏览时重新生成缩略图。
- **软件更新**　打开设置窗口时自动检查更新，也可以点击标题栏的「检查更新」。保存勾选后，点击「更新至…」并确认即可更新并重启。

**使用方法**　将 ZIP 完整解压到固定目录，运行 `barrox.exe`。勾选格式并点击「应用」，在资源管理器中选择中等或更大的图标，按 F5 刷新。

[查看发行版](https://github.com/ChatTMD/Barrox/releases) · Windows 10 / 11 x64 · Rust

Barrox 无需后台常驻，也不会更改默认打开方式。移动或删除程序前，请先点击「取消」恢复原有缩略图设置。

<details>
<summary>取帧、缓存和更新说明</summary>

- **取帧位置**　拖动滑块或在滑轨上滚动鼠标滚轮，每格调整 1%。默认 0% 取首帧，50% 取中间画面，100% 取最后可解码的一帧。松开滑块即保存。时长未知、无法定位或解码超时时，可能只能取得首帧或附近的画面。
- **胶片边框**　默认开启，由资源管理器绘制，只影响 Barrox 接管的视频格式。开关会立即保存，取消接管后恢复原设置。实际显示取决于系统和文件关联。
- **共享缓存**　调整取帧位置后，Windows 可能继续显示旧缩略图。清除共享缓存会影响当前用户的资源管理器和其他应用，原始文件不受影响。升级时会保留旧版的独立缓存文件。
- **更新校验**　更新时会核对运行包大小和 SHA-256。请确保当前目录可写。

</details>

<details>
<summary>查看全部 173 个扩展名</summary>

**图片**

JPG、JPEG、PNG、WEBP、GIF、BMP、HEIC、HEIF、AVIF、JXL、TIF、TIFF、SVG、ICO、JPE、JFIF、JIF、JFI、JPS、MPO、DIB、CUR、APNG、HIF、HEICS、HEIFS、AVIFS、PSD、PSB、PSDT、AI、AIT、PDF、EPS、EPSF、DDS、EXR、HDR、RGBE、DPX、JP2、J2K、J2C、JPC、JPF、JPX、JLS、QOI、TGA、PCX、PBM、PGM、PPM、PAM、PFM、PNM、XBM、XPM、RAS、SGI、RGB、RGBA、BW、SUN、PIC、WDP、HDP、JXR、INSP、RAW、DNG、CR2、CR3、CRW、NEF、NRW、ARW、SR2、SRF、RAF、ORF、RW2、RWL、PEF、X3F、SRW、IIQ、3FR、FFF、ERF、MRW、KDC、DCR、MEF、MOS

**视频**

MOV、MP4、MKV、AVI、WEBM、M4V、WMV、FLV、TS、MTS、M2TS、MXF、MPG、MPEG、M2V、M1V、VOB、VRO、MOD、TOD、M2T、M2P、MPV、MPE、MPV2、MPEGTS、QT、3GP、3G2、3GPP、3GPP2、F4V、ASF、WTV、DVR-MS、RM、RMVB、RV、OGV、OGM、DIVX、XVID、DV、DIF、GXF、NUT、NSV、Y4M、IVF、H264、264、AVC、HEVC、H265、265、H266、266、VVC、AV1、MJPEG、MJPG、MJ2、M4S、ISMV、MK3D、AMV、BIK、BK2、SMK、ROQ、YUV4MPEG、MPEG1、MPEG2、MPV1、MPEG4、LRV、INSV、360

</details>

<details>
<summary>Adobe 文件预览和格式限制</summary>

- **PSD、PSB、PSDT**　优先读取内嵌预览。预览缺失或尺寸过小时，尝试读取合成图，支持未压缩、RLE、ZIP 和 ZIP 预测压缩。不会逐层重绘。没有可用预览和合成图时，可在 Photoshop 保存时启用最大兼容性。
- **AI、AIT、PDF**　可读取内嵌的 XMP 缩略图，或通过 Windows 渲染 PDF 的第一页。建议在 Illustrator 保存时勾选「创建 PDF 兼容文件」。
- **EPS、EPSF 及旧式 AI**　需要内嵌 TIFF 或 XMP JPEG 预览，Barrox 不执行 PostScript。

超大文档可能只能显示内嵌预览。预览清晰度受文件中保存的缩略图尺寸影响，CMYK 和高位深图像的颜色可能与编辑器有差异。

实际显示取决于文件编码和可用解码器，部分 RAW、加密视频或损坏文件可能无法预览。

</details>
