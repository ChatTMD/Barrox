use crate::id::CLASS;
use std::{
    collections::BTreeSet,
    io::{self, ErrorKind},
    path::PathBuf,
};
use windows::Win32::UI::Shell::{
    SHChangeNotify, SHGetSetSettings, SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHELLSTATEA,
    SSF_SHOWTYPEOVERLAY,
};
use winreg::{enums::*, transaction::Transaction, RegKey};

pub const GROUPS:[&str;2]=[
    "jpg jpeg png webp gif bmp heic heif avif jxl tif tiff svg ico jpe jfif jif jfi jps mpo dib cur apng hif heics heifs avifs psd dds exr hdr rgbe dpx jp2 j2k j2c jpc jpf jpx jls qoi tga pcx pbm pgm ppm pam pfm pnm xbm xpm ras sgi rgb rgba bw sun pic wdp hdp jxr insp raw dng cr2 cr3 crw nef nrw arw sr2 srf raf orf rw2 rwl pef x3f srw iiq 3fr fff erf mrw kdc dcr mef mos",
    "mov mp4 mkv avi webm m4v wmv flv ts mts m2ts mxf mpg mpeg m2v m1v vob vro mod tod m2t m2p mpv mpe mpv2 mpegts qt 3gp 3g2 3gpp 3gpp2 f4v asf wtv dvr-ms rm rmvb rv ogv ogm divx xvid dv dif gxf nut nsv y4m ivf h264 264 avc hevc h265 265 h266 266 vvc av1 mjpeg mjpg mj2 m4s ismv mk3d amv bik bk2 smk roq yuv4mpeg mpeg1 mpeg2 mpv1 mpeg4 lrv insv 360"
];
pub type Selection = BTreeSet<&'static str>;
pub fn formats() -> impl Iterator<Item = &'static str> {
    GROUPS.iter().flat_map(|s| s.split_whitespace())
}
// SHELLSTATE.fShowTypeOverlay is bit 5 of the second bitfield. The
// SSF mask selects this one Explorer option, independent of format handlers.
const TYPE_OVERLAY: i32 = 1 << 5;

pub fn app_icons_visible() -> bool {
    let mut state = SHELLSTATEA::default();
    unsafe { SHGetSetSettings(Some(&mut state), SSF_SHOWTYPEOVERLAY, false) };
    state._bitfield2 & TYPE_OVERLAY != 0
}

pub fn set_app_icons(visible: bool) -> bool {
    let mut state = SHELLSTATEA {
        _bitfield2: if visible { TYPE_OVERLAY } else { 0 },
        ..Default::default()
    };
    unsafe { SHGetSetSettings(Some(&mut state), SSF_SHOWTYPEOVERLAY, true) };
    // The setter has no return value. Read back before updating the checkbox.
    let actual = app_icons_visible();
    if actual == visible {
        unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) }
    }
    actual
}

const BACKUP: &str = r"Software\barrox\Previous";
fn cls() -> String {
    format!("{{{:?}}}", CLASS)
}
fn server() -> String {
    format!(r"Software\Classes\CLSID\{}\InprocServer32", cls())
}
fn slot(ext: &str) -> String {
    format!(r"Software\Classes\.{ext}\ShellEx\{{E357FCCD-A995-4576-B01F-234630154E96}}")
}
fn optional<T>(r: io::Result<T>) -> io::Result<Option<T>> {
    match r {
        Ok(v) => Ok(Some(v)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}
pub fn current() -> Selection {
    let root = RegKey::predef(HKEY_CURRENT_USER);
    let id = cls();
    formats()
        .filter(|e| {
            root.open_subkey(slot(e))
                .and_then(|k| k.get_value::<String, _>(""))
                .is_ok_and(|v| v.eq_ignore_ascii_case(&id))
        })
        .collect()
}
pub fn directory() -> io::Result<PathBuf> {
    let base = std::env::current_exe()?.parent().unwrap().to_owned();
    // F5 supplies a content ID, never a path. Keep the registered copy out
    // of Cargo's output directory even when Explorer holds it open.
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() == Some(std::ffi::OsStr::new("--preview")) {
        if let Some(id) = args.next() {
            let id = id.to_string_lossy();
            if id.len() != 32 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(io::Error::new(ErrorKind::InvalidInput, "预览组件标识无效"));
            }
            return Ok(base.join(format!("shell-{id}")));
        }
    }
    Ok(base)
}
pub const COMPONENTS: [&str; 8] = [
    "barrox_shell.dll",
    "barrox_media.dll",
    "dav1d.dll",
    "avcodec-63.dll",
    "avformat-63.dll",
    "avutil-61.dll",
    "swscale-10.dll",
    "swresample-7.dll",
];
pub fn ready() -> bool {
    directory().is_ok_and(|dir| COMPONENTS.iter().all(|s| dir.join(s).is_file()))
}
fn remove_empty(root: &RegKey, path: &str, tx: &Transaction) -> io::Result<()> {
    if let Some(k) = optional(root.open_subkey_transacted(path, tx))? {
        let meta = k.query_info()?;
        if meta.values == 0 && meta.sub_keys == 0 {
            drop(k);
            root.delete_subkey_transacted(path, tx)?;
        }
    }
    Ok(())
}

fn update_slot(
    root: &RegKey,
    backup: &RegKey,
    ext: &str,
    wanted: bool,
    tx: &Transaction,
) -> io::Result<()> {
    let path = slot(ext);
    let id = cls();
    let existing = optional(root.open_subkey_transacted(&path, tx))?;
    let ours = existing
        .as_ref()
        .and_then(|k| k.get_value::<String, _>("").ok())
        .is_some_and(|s| s.eq_ignore_ascii_case(&id));
    let shell = path.rsplit_once('\\').unwrap().0;
    let base = shell.rsplit_once('\\').unwrap().0;
    let parents = [base, shell, &path];
    let marker = format!("created.{ext}");
    if wanted && !ours {
        // Track exactly which empty keys may be removed on uninstall.
        let mut created = 0u32;
        for (i, parent) in parents.iter().enumerate() {
            if optional(root.open_subkey_transacted(parent, tx))?.is_none() {
                created |= 1 << i;
            }
        }
        backup.set_value(&marker, &created)?;
        let (k, _) = root.create_subkey_transacted(&path, tx)?;
        if let Some(value) = optional(k.get_raw_value(""))? {
            backup.set_raw_value(ext, &value)?
        } else {
            optional(backup.delete_value(ext))?;
        }
        k.set_value("", &id)?;
    } else if !wanted {
        if ours {
            let k = root.open_subkey_transacted_with_flags(&path, tx, KEY_SET_VALUE)?;
            if let Some(value) = optional(backup.get_raw_value(ext))? {
                k.set_raw_value("", &value)?
            } else {
                k.delete_value("")?;
            }
            drop(k);
            drop(existing);
            let created = optional(backup.get_value::<u32, _>(&marker))?.unwrap_or(0);
            for (i, parent) in parents.iter().enumerate().rev() {
                if created & (1 << i) != 0 {
                    remove_empty(root, parent, tx)?;
                }
            }
        }
        optional(backup.delete_value(&marker))?;
        // Another program may have claimed the slot. Never overwrite it on removal.
        optional(backup.delete_value(ext))?;
    }
    Ok(())
}
pub fn save_frame_percent(percent: u8) -> io::Result<()> {
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(crate::cache::VIDEO_KEY)?;
    key.set_value(crate::cache::FRAME_PERCENT, &u32::from(percent.min(100)))?;
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) }
    Ok(())
}
pub fn apply(selected: &Selection) -> io::Result<()> {
    if !selected.is_empty() && !ready() {
        return Err(io::Error::new(ErrorKind::NotFound, "解码组件不完整"));
    }
    let root = RegKey::predef(HKEY_CURRENT_USER);
    let tx = Transaction::new()?;
    stage(&root, selected, &tx)?;
    tx.commit()?;
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) }
    Ok(())
}
fn stage(root: &RegKey, selected: &Selection, tx: &Transaction) -> io::Result<()> {
    let (backup, _) = root.create_subkey_transacted(BACKUP, tx)?;
    let dll = directory()?.join("barrox_shell.dll");
    if !selected.is_empty() {
        let (k, _) = root.create_subkey_transacted(server(), tx)?;
        k.set_value("", &dll.as_os_str())?;
        k.set_value("ThreadingModel", &"Apartment")?;
    }
    for ext in formats() {
        update_slot(root, &backup, ext, selected.contains(ext), tx)?;
    }
    drop(backup);
    remove_empty(root, BACKUP, tx)?;
    if selected.is_empty() {
        if let Some(k) = optional(root.open_subkey_transacted_with_flags(
            server(),
            tx,
            KEY_READ | KEY_SET_VALUE,
        ))? {
            if k.get_value::<String, _>("")
                .is_ok_and(|v| v.to_lowercase().ends_with(r"\barrox_shell.dll"))
            {
                k.delete_value("")?;
                optional(k.delete_value("ThreadingModel"))?;
            }
        }
        remove_empty(root, &server(), tx)?;
        remove_empty(root, server().rsplit_once('\\').unwrap().0, tx)?;
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn catalogue() {
        assert_eq!(formats().count(), formats().collect::<Selection>().len());
        assert!(formats().all(|s| s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')));
        assert_eq!(
            cls().to_uppercase(),
            "{19F67947-3B8A-472C-915E-C3634118BC79}"
        );
    }
    #[test]
    fn reversible() -> io::Result<()> {
        let tx = Transaction::new()?;
        let (root, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey_transacted(
            format!(r"Software\barrox-test-{}", std::process::id()),
            &tx,
        )?;
        let _existing = root.create_subkey_transacted(r"Software\Classes\.jpg", &tx)?;
        stage(&root, &formats().collect(), &tx)?;
        assert_eq!(
            root.open_subkey_transacted(server(), &tx)?
                .get_value::<String, _>("ThreadingModel")?,
            "Apartment"
        );
        stage(&root, &Selection::new(), &tx)?;
        assert!(optional(root.open_subkey_transacted(server(), &tx))?.is_none());
        assert!(optional(root.open_subkey_transacted(r"Software\Classes\.heic", &tx))?.is_none());
        assert!(optional(root.open_subkey_transacted(r"Software\Classes\.jpg", &tx))?.is_some());
        let (backup, _) = root.create_subkey_transacted(BACKUP, &tx)?;
        let (k, _) = root.create_subkey_transacted(slot("mov"), &tx)?;
        k.set_value("", &"previous")?;
        for enable in [true, true, false] {
            update_slot(&root, &backup, "mov", enable, &tx)?;
        }
        assert_eq!(k.get_value::<String, _>("")?, "previous");
        update_slot(&root, &backup, "mov", true, &tx)?;
        k.set_value("", &"newer")?;
        update_slot(&root, &backup, "mov", false, &tx)?;
        assert_eq!(k.get_value::<String, _>("")?, "newer");
        tx.rollback()
    }
}
