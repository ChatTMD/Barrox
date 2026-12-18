//! Stage on the same volume. Renaming the running image works on Windows even
//! when it cannot be deleted. Switch the executable last and keep rollback files
//! until CreateProcess succeeds.
use crate::registry::COMPONENTS;
use std::{
    env, fs,
    io::{self, Cursor, Read},
    os::windows::{ffi::OsStrExt, fs::MetadataExt},
    path::Path,
    process::Command,
};
use tempfile::TempDir;
use windows_sys::Win32::Storage::FileSystem::{MoveFileW, FILE_ATTRIBUTE_REPARSE_POINT};

const EXE: &str = "barrox.exe";
const PREFIX: &str = ".barrox-update-";
const DONE: &str = "installed";
const MAX_EXPANDED: u64 = 256 << 20;

fn runtime() -> impl DoubleEndedIterator<Item = &'static str> {
    COMPONENTS.into_iter().chain([EXE])
}

fn regular(path: &Path) -> bool {
    path.symlink_metadata()
        .is_ok_and(|m| m.is_file() && m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0)
}

pub(super) fn stage(dir: &Path, bytes: &[u8]) -> io::Result<TempDir> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes))?;
    if zip.len() != runtime().count() {
        return Err(io::Error::other("更新包的文件清单不匹配"));
    }
    let stage = tempfile::Builder::new()
        .prefix(PREFIX)
        .rand_bytes(16)
        .tempdir_in(dir)?;
    let mut remaining = MAX_EXPANDED;
    for name in runtime() {
        let mut entry = zip.by_name(name)?;
        if entry.name_raw() != name.as_bytes()
            || !entry.is_file()
            || entry.size() == 0
            || entry.size() > remaining
        {
            return Err(io::Error::other(format!("更新包中的 {name} 无效")));
        }
        let mut file = fs::File::create_new(stage.path().join(name))?;
        let size = entry.size();
        if io::copy(&mut entry.by_ref().take(size + 1), &mut file)? != size {
            return Err(io::Error::other("更新包解压不完整"));
        }
        file.sync_all()?;
        remaining -= size;
    }
    Ok(stage)
}

// std::fs::rename on Windows can overwrite an unexpected destination.
fn move_new(from: &Path, to: &Path) -> io::Result<()> {
    let wide = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
    if unsafe { MoveFileW(wide(from).as_ptr(), wide(to).as_ptr()) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

pub(super) fn restart(stage: TempDir) -> io::Result<()> {
    let exe = env::current_exe()?;
    let dir = exe.parent().unwrap();
    if !exe.file_name().unwrap().eq_ignore_ascii_case(EXE) || stage.path().parent() != Some(dir) {
        return Err(io::Error::other(
            "请从完整解压的 Barrox 目录运行 barrox.exe",
        ));
    }
    replace(dir, stage, || {
        Command::new(&exe)
            .arg("--updated")
            .current_dir(dir)
            .spawn()?;
        Ok(())
    })
}

fn replace(dir: &Path, stage: TempDir, launch: impl FnOnce() -> io::Result<()>) -> io::Result<()> {
    for name in runtime() {
        if !regular(&dir.join(name)) || !regular(&stage.path().join(name)) {
            return Err(io::Error::other(format!(
                "组件 {name} 缺失或类型异常，已停止更新"
            )));
        }
    }
    let mut moves = Vec::new();
    let result = (|| {
        for name in runtime() {
            let live = dir.join(name);
            let backup = stage.path().join(format!("{name}.old"));
            let new = stage.path().join(name);
            move_new(&live, &backup)?;
            moves.push((live.clone(), backup));
            move_new(&new, &live)?;
            moves.push((new, live));
        }
        launch()
    })();
    if let Err(error) = result {
        let mut restored = true;
        for (before, after) in moves.into_iter().rev() {
            restored &= move_new(&after, &before).is_ok();
        }
        if !restored {
            let backup = stage.keep();
            return Err(io::Error::other(format!(
                "部分文件未能恢复，请勿删除备份，重新解压完整运行包。\n{}",
                backup.display()
            )));
        }
        return Err(io::Error::other(format!(
            "已恢复原版本。请关闭占用文件的程序，检查目录权限后重试。\n{error}"
        )));
    }
    // The old EXE and shell extension may still be mapped until their hosts exit.
    let backup = stage.keep();
    let _ = fs::File::create_new(backup.join(DONE));
    Ok(())
}

// Never sweep the installation directory or delete an incomplete rollback.
pub fn cleanup(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for item in entries.flatten() {
        let name = item.file_name();
        if !name
            .to_string_lossy()
            .strip_prefix(PREFIX)
            .is_some_and(|id| id.len() == 16 && id.bytes().all(|b| b.is_ascii_alphanumeric()))
        {
            continue;
        }
        let path = item.path();
        if !path
            .symlink_metadata()
            .is_ok_and(|m| m.is_dir() && m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0)
            || !regular(&path.join(DONE))
        {
            continue;
        }
        let mut complete = true;
        for name in runtime() {
            let old = path.join(format!("{name}.old"));
            if let Err(e) = fs::remove_file(old) {
                complete &= e.kind() == io::ErrorKind::NotFound;
            }
        }
        if complete {
            let _ = fs::remove_file(path.join(DONE));
            let _ = fs::remove_dir(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::fs::OpenOptionsExt;

    fn fixture() -> (TempDir, TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let stage = tempfile::Builder::new()
            .prefix(PREFIX)
            .rand_bytes(16)
            .tempdir_in(dir.path())
            .unwrap();
        for name in runtime() {
            fs::write(dir.path().join(name), b"old").unwrap();
            fs::write(stage.path().join(name), b"new").unwrap();
        }
        fs::write(dir.path().join("user.txt"), b"mine").unwrap();
        (dir, stage)
    }
    fn verify(dir: &Path, data: &[u8]) {
        for name in runtime() {
            assert_eq!(fs::read(dir.join(name)).unwrap(), data);
        }
        assert_eq!(fs::read(dir.join("user.txt")).unwrap(), b"mine");
        assert_eq!(fs::read_dir(dir).unwrap().count(), runtime().count() + 1);
    }
    #[test]
    fn success_and_cleanup() {
        let (dir, stage) = fixture();
        replace(dir.path(), stage, || Ok(())).unwrap();
        cleanup(dir.path());
        verify(dir.path(), b"new");
    }
    #[test]
    fn launch_failure_restores_every_component() {
        let (dir, stage) = fixture();
        assert!(replace(dir.path(), stage, || Err(io::Error::other("launch failed"))).is_err());
        verify(dir.path(), b"old");
    }
    #[test]
    fn locked_component_rolls_back_previous_moves() {
        let (dir, stage) = fixture();
        let lock = fs::File::options()
            .read(true)
            .share_mode(0)
            .open(dir.path().join(COMPONENTS[4]))
            .unwrap();
        assert!(replace(dir.path(), stage, || panic!("launched while locked")).is_err());
        drop(lock);
        verify(dir.path(), b"old");
    }
    #[test]
    fn replace_running_image() {
        let (dir, stage) = fixture();
        let live = dir.path().join(EXE);
        // A copy of the test runner holds the same Windows executable mapping as Barrox.
        fs::copy(env::current_exe().unwrap(), &live).unwrap();
        fs::copy(&live, stage.path().join(EXE)).unwrap();
        let mut old = Command::new(&live)
            .args(["--exact", "update::install::tests::hold_image", "--ignored"])
            .env("BARROX_TEST_HOLD_IMAGE", "1")
            .stdin(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let result = replace(dir.path(), stage, || {
            assert!(Command::new(&live).arg("--list").output()?.status.success());
            Ok(())
        });
        assert!(old.wait().unwrap().success());
        result.unwrap();
        cleanup(dir.path());
        assert_eq!(
            fs::read_dir(dir.path()).unwrap().count(),
            runtime().count() + 1
        );
    }
    #[test]
    #[ignore = "subprocess for replace_running_image"]
    fn hold_image() {
        if env::var_os("BARROX_TEST_HOLD_IMAGE").is_some() {
            std::io::stdin().read_to_end(&mut Vec::new()).unwrap();
        }
    }
}
