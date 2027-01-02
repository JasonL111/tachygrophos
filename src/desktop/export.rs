#[cfg(unix)]
use std::{fs::Permissions, os::unix::fs::PermissionsExt};
// Replace the directory entry only after writing and syncing a new private file.
// An error before persist must leave the existing destination intact.
use std::{
    fs::File,
    io::{self, Write},
    path::Path,
};

pub fn save(path: &Path, text: &str) -> io::Result<()> {
    replace(path, |f| f.write_all(text.as_bytes()))
}

fn replace(path: &Path, write: impl FnOnce(&mut File) -> io::Result<()>) -> io::Result<()> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
    #[cfg(unix)]
    tmp.as_file()
        .set_permissions(Permissions::from_mode(0o600))?;
    write(tmp.as_file_mut())?;
    tmp.as_file().sync_all()?;
    tmp.persist(path).map_err(|e| e.error)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    #[test]
    fn private_on_create_and_replace_and_safe_on_error() {
        let dir = tempfile::tempdir().unwrap();
        let dst = dir.path().join("文字.txt");
        save(&dst, "first").unwrap();
        #[cfg(unix)]
        assert_eq!(
            fs::metadata(&dst).unwrap().permissions().mode() & 0o777,
            0o600
        );
        #[cfg(unix)]
        fs::set_permissions(&dst, Permissions::from_mode(0o644)).unwrap();
        assert!(
            replace(&dst, |f| {
                f.write_all(b"partial")?;
                Err(io::Error::other("simulated"))
            })
            .is_err()
        );
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
        assert!(fs::read_to_string(&dst).unwrap() == "first");
        save(&dst, "second").unwrap();
        assert!(fs::read_to_string(&dst).unwrap() == "second");
        #[cfg(unix)]
        assert_eq!(
            fs::metadata(&dst).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
}
