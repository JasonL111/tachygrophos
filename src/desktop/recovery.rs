#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
// A record is a byte prefix to keep, followed by a replacement suffix.
// A killed process may leave a partial final record. Replay only complete
// records, then compact before accepting new appends.
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Write},
    path::PathBuf,
};

pub struct Store {
    root: PathBuf,
    _lock: File,
}
fn record(keep: usize, tail: &str) -> Vec<u8> {
    let mut b = Vec::with_capacity(16 + tail.len());
    b.extend((keep as u64).to_le_bytes());
    b.extend((tail.len() as u64).to_le_bytes());
    b.extend(tail.as_bytes());
    b
}
fn replay(mut bytes: &[u8]) -> io::Result<String> {
    let mut text = String::new();
    while bytes.len() >= 16 {
        let keep = u64::from_le_bytes(bytes[..8].try_into().unwrap()) as usize;
        let n = u64::from_le_bytes(bytes[8..16].try_into().unwrap()) as usize;
        bytes = &bytes[16..];
        if n > bytes.len() {
            break;
        }
        if !text.is_char_boundary(keep) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let tail = std::str::from_utf8(&bytes[..n]).map_err(|_| io::ErrorKind::InvalidData)?;
        text.truncate(keep);
        text.push_str(tail);
        bytes = &bytes[n..];
    }
    Ok(text)
}

impl Store {
    pub fn directory() -> io::Result<PathBuf> {
        #[cfg(windows)]
        let root = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .ok_or(io::ErrorKind::NotFound)?
            .join("Tachygrophos/state");
        #[cfg(windows)]
        return Ok(root);
        #[cfg(unix)]
        let root = std::env::var_os("XDG_STATE_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))
            .ok_or(io::ErrorKind::NotFound)?;
        #[cfg(unix)]
        Ok(root.join("tachygrophos"))
    }
    pub fn open() -> io::Result<Self> {
        Self::at(Self::directory()?)
    }
    pub(super) fn at(root: PathBuf) -> io::Result<Self> {
        #[cfg(windows)]
        fs::create_dir_all(&root)?;
        #[cfg(unix)]
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&root)?;
        #[cfg(windows)]
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(root.join("session.lock"))?;
        #[cfg(unix)]
        let lock = File::open(&root)?;
        lock.try_lock()
            .map_err(|_| io::Error::other("恢复目录已被占用，请检查其他窗口"))?;
        Ok(Self { root, _lock: lock })
    }
    pub(super) fn path(&self, i: usize) -> PathBuf {
        self.root.join(["dictation.state", "file.state"][i])
    }
    pub fn read(&self, i: usize) -> io::Result<String> {
        let path = self.path(i);
        let data = match fs::read(&path) {
            Ok(v) => v,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(String::new()),
            Err(e) => return Err(e),
        };
        let text = replay(&data)?;
        self.write(i, 0, &text)?;
        Ok(text)
    }
    pub fn write(&self, i: usize, keep: usize, tail: &str) -> io::Result<()> {
        let path = self.path(i);
        if keep == 0 {
            if tail.is_empty() {
                return self.clear(i);
            }
            let tmp = path.with_extension("new");
            let mut opts = OpenOptions::new();
            #[cfg(unix)]
            opts.mode(0o600);
            let mut f = opts.write(true).create(true).truncate(true).open(&tmp)?;
            f.write_all(&record(0, tail))?;
            drop(f);
            fs::rename(tmp, path)
        } else {
            let mut f = OpenOptions::new().append(true).open(path)?;
            f.write_all(&record(keep, tail))
        }
    }
    pub fn clear(&self, i: usize) -> io::Result<()> {
        let path = self.path(i);
        let mut failures = Vec::new();
        for p in [path.with_extension("new"), path] {
            if let Err(e) = fs::remove_file(&p) {
                if e.kind() != io::ErrorKind::NotFound {
                    failures.push(format!("{} ({e})", p.display()));
                }
            }
        }
        if failures.is_empty() {
            Ok(())
        } else {
            Err(io::Error::other(failures.join("、")))
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recovery_after_interrupted_write() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("state");
        let s = Store::at(root.clone()).unwrap();
        assert!(Store::at(root.clone()).is_err());
        s.write(0, 0, "今天").unwrap();
        s.write(0, 6, "天汽").unwrap();
        s.write(0, 6, "天气").unwrap();
        s.write(1, 0, "已编辑").unwrap();
        OpenOptions::new()
            .append(true)
            .open(s.path(0))
            .unwrap()
            .write_all(&record(12, "好")[..17])
            .unwrap();
        drop(s);
        let s = Store::at(root.clone()).unwrap();
        assert_eq!(s.read(0).unwrap(), "今天天气");
        assert_eq!(s.read(1).unwrap(), "已编辑");
        s.write(0, 12, "好").unwrap();
        assert_eq!(s.read(0).unwrap(), "今天天气好");
        for i in 0..2 {
            s.clear(i).unwrap();
            assert!(s.read(i).unwrap().is_empty())
        }
        drop(s);
        #[cfg(windows)]
        fs::remove_file(root.join("session.lock")).unwrap();
        fs::remove_dir(root).unwrap()
    }
}
