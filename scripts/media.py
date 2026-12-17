"""Build the Windows decoder bridge from pinned FFmpeg and dav1d inputs."""
from pathlib import Path
import hashlib
import subprocess
import sys
import tarfile
import zipfile

root = Path(__file__).resolve().parents[1]
cache = root / "target"
out = Path(sys.argv[2]) if len(sys.argv) > 2 else cache / "compact/release"
sdk = cache / "decoder-sdk"
out.mkdir(parents=True, exist_ok=True)
sdk.mkdir(exist_ok=True)
zig = sys.argv[1]


def fetch(name, url, sha256):
    path = cache / name
    if not path.exists():
        print("Downloading", name, flush=True)
        temp = path.with_suffix(".part")
        subprocess.run(["curl.exe", "-fsSL", "--retry", "3", url, "-o", temp], check=True)
        if hashlib.sha256(temp.read_bytes()).hexdigest() != sha256:
            raise ValueError("Checksum failed: " + name)
        temp.replace(path)
    if hashlib.sha256(path.read_bytes()).hexdigest() != sha256:
        raise ValueError("Checksum failed: " + name)
    return path


def put(path, data):
    if path.exists() and path.read_bytes() == data:
        return
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(data)


qt = fetch("PySide6_Addons.zip",
    "https://files.pythonhosted.org/packages/0a/26/fcf4afdbba5c9594b3dab24891363561ef1aafbcbd966914ab834923315e/pyside6_addons-6.12.1-cp310-abi3-win_amd64.whl",
    "14c5264550e47d0a0647cee989bb1568021c37c8cec976c39a492a14e9ca2bb7")
av = fetch("av.zip",
    "https://files.pythonhosted.org/packages/6b/d0/e684dc38aa450adc3734d3fd757d331728a90cb3e14812199ab874b7ed5d/av-19.1.0-cp312-abi3-win_amd64.whl",
    "08f65c244f6101d295d0562d7fccec842322c6835559054408d5a07a47b85bd7")
ff = fetch("av9.tar.xz", "https://ffmpeg.org/releases/ffmpeg-9.0.2.tar.xz",
    "8c3850283eb25fa026482078a04051e0be17347b09ef81a0849bec15a96e002e")
dav = fetch("dav.zip", "https://codeload.github.com/videolan/dav1d/zip/refs/tags/1.5.5",
    "6e891c7912e81f948dde158fdc5238c9bec11b2b7b45769f8a2ea24d59a2508a")

# Extract only the standalone codec libraries. No Qt or Python runtime is shipped.
with zipfile.ZipFile(qt) as z:
    for dll in ["avcodec-63", "avformat-63", "avutil-61", "swresample-7", "swscale-10"]:
        put(out / (dll + ".dll"), z.read("PySide6/" + dll + ".dll"))
with zipfile.ZipFile(av) as z:
    put(out / "dav1d.dll", z.read("av.libs/libdav1d-24f1241a0ee54d2000b3110fbbd7f0fa.dll"))
with zipfile.ZipFile(dav) as z:
    put(out / "dav1d-LICENSE.txt", z.read("dav1d-1.5.5/COPYING"))
    for path in z.namelist():
        if path.startswith("dav1d-1.5.5/include/dav1d/") and path.endswith(".h"):
            put(sdk / "dav1d" / Path(path).name, z.read(path))
with tarfile.open(ff, "r|xz") as tar:
    for member in tar:
        parts = member.name.split("/")
        if not member.isfile():
            continue
        if parts[-1] == "COPYING.LGPLv2.1":
            put(out / "FFmpeg-LICENSE.txt", tar.extractfile(member).read())
        if len(parts) == 3 and parts[1] in ("libavcodec", "libavformat", "libavutil", "libswscale") and parts[2].endswith(".h"):
            put(sdk / parts[1] / parts[2], tar.extractfile(member).read())
put(sdk / "libavutil/avconfig.h", b"#pragma once\n#define AV_HAVE_BIGENDIAN 0\n#define AV_HAVE_FAST_UNALIGNED 1\n")

# Generate small import libraries for only the functions used in media.c.
imports = {
    "avutil-61": "av_malloc av_free av_freep av_gettime_relative av_match_name av_display_rotation_get av_rescale av_frame_alloc av_frame_free av_frame_unref av_frame_get_buffer av_image_copy",
    "avcodec-63": "av_packet_side_data_get av_packet_alloc av_packet_free av_packet_unref avcodec_find_decoder avcodec_alloc_context3 avcodec_parameters_to_context avcodec_open2 avcodec_send_packet avcodec_receive_frame avcodec_free_context",
    "avformat-63": "avformat_alloc_context avformat_close_input avformat_open_input avformat_find_stream_info av_find_best_stream av_read_frame av_get_packet av_probe_input_buffer2 avio_alloc_context avio_context_free avio_read avio_size avio_seek",
    "swscale-10": "sws_getContext sws_scale sws_freeContext sws_setColorspaceDetails sws_getCoefficients",
    "dav1d": "dav1d_default_settings dav1d_open dav1d_send_data dav1d_get_picture dav1d_close dav1d_data_create dav1d_data_unref dav1d_picture_unref",
}
libs = []
for dll, names in imports.items():
    definition = sdk / (dll + ".def")
    lib = sdk / (dll + ".lib")
    put(definition, ("LIBRARY " + dll + ".dll\nEXPORTS\n" + "\n".join(names.split()) + "\n").encode())
    if not lib.exists() or lib.stat().st_mtime < definition.stat().st_mtime:
        subprocess.run([zig, "dlltool", "-m", "i386:x86-64", "-d", definition, "-l", lib], check=True)
    libs.append(lib)
subprocess.run([zig, "cc", "-target", "x86_64-windows-gnu", "-O2", "-shared", "-I", sdk,
                root / "src/media.c", *libs, "-o", sdk / "barrox_media.dll"], check=True)
put(out / "barrox_media.dll", (sdk / "barrox_media.dll").read_bytes())
