//! Directories root writes into: refuse anything another user could have planted or can change.

use std::os::unix::fs::MetadataExt;
use std::path::Path;

/// `dir` is a real directory (a symlink is not followed) owned by `uid` that neither group nor
/// others can write.
pub fn trusted_dir(dir: &Path, uid: u32) -> Result<(), String> {
    let m = std::fs::symlink_metadata(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    if !m.file_type().is_dir() {
        return Err(format!(
            "{} 不是目录（可能是符号链接），不用它",
            dir.display()
        ));
    }
    if m.uid() != uid {
        return Err(format!(
            "{} 的属主是 uid {}，不用它",
            dir.display(),
            m.uid()
        ));
    }
    if m.mode() & 0o022 != 0 {
        return Err(format!("{} 别人能写，不用它", dir.display()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn me() -> u32 {
        // SAFETY: getuid has no preconditions.
        unsafe { libc::getuid() }
    }

    #[test]
    fn trusted_dir_rules() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("s");
        std::fs::create_dir(&p).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(trusted_dir(&p, me()).is_ok());
        assert!(trusted_dir(&p, me() + 1).unwrap_err().contains("属主"));
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o775)).unwrap();
        assert!(trusted_dir(&p, me()).unwrap_err().contains("别人能写"));
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o757)).unwrap();
        assert!(trusted_dir(&p, me()).unwrap_err().contains("别人能写"));
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o700)).unwrap();
        let link = d.path().join("l");
        std::os::unix::fs::symlink(&p, &link).unwrap();
        assert!(trusted_dir(&link, me()).unwrap_err().contains("不是目录"));
        assert!(trusted_dir(&d.path().join("none"), me()).is_err());
    }
}
