use std::fs;
use std::io;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const KEEP: usize = 50;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    pub at: SystemTime,
    pub bytes: u64,
    pub files: u64,
}

pub fn parse(text: &str) -> Vec<Entry> {
    let mut entries: Vec<Entry> = text
        .lines()
        .filter_map(|line| {
            let mut parts = line.split_whitespace().map(str::parse::<u64>);
            let (Some(Ok(secs)), Some(Ok(bytes)), Some(Ok(files))) =
                (parts.next(), parts.next(), parts.next())
            else {
                return None;
            };
            Some(Entry {
                at: UNIX_EPOCH + Duration::from_secs(secs),
                bytes,
                files,
            })
        })
        .collect();
    entries.sort_by_key(|e| std::cmp::Reverse(e.at));
    entries.truncate(KEEP);
    entries
}

pub fn to_text(entries: &[Entry]) -> String {
    entries
        .iter()
        .take(KEEP)
        .map(|e| {
            let secs =
                e.at.duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs();
            format!("{secs} {} {}\n", e.bytes, e.files)
        })
        .collect()
}

pub fn load_from(path: &Path) -> Vec<Entry> {
    fs::read_to_string(path)
        .map(|t| parse(&t))
        .unwrap_or_default()
}

pub fn record(path: &Path, entries: &mut Vec<Entry>, entry: Entry) -> io::Result<()> {
    entries.insert(0, entry);
    entries.truncate(KEEP);
    save(path, entries)
}

pub fn take_off_latest(entries: &mut Vec<Entry>, bytes: u64, files: u64) {
    let Some(latest) = entries.first_mut() else {
        return;
    };
    latest.bytes = latest.bytes.saturating_sub(bytes);
    latest.files = latest.files.saturating_sub(files);
    if latest.bytes == 0 && latest.files == 0 {
        entries.remove(0);
    }
}

pub fn save(path: &Path, entries: &[Entry]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    fs::write(path, to_text(entries))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_newest_first_and_skips_bad_lines() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("x/history.txt");
        let mut entries = load_from(&path);
        assert!(entries.is_empty());
        let old = Entry {
            at: UNIX_EPOCH + Duration::from_secs(100),
            bytes: 5,
            files: 1,
        };
        let new = Entry {
            at: UNIX_EPOCH + Duration::from_secs(200),
            bytes: 9,
            files: 3,
        };
        record(&path, &mut entries, old).unwrap();
        record(&path, &mut entries, new).unwrap();
        fs::write(
            &path,
            format!("{}garbage line\n", fs::read_to_string(&path).unwrap()),
        )
        .unwrap();
        assert_eq!(load_from(&path), [new, old]);

        take_off_latest(&mut entries, 4, 1);
        assert_eq!((entries[0].bytes, entries[0].files), (5, 2));
        take_off_latest(&mut entries, 5, 2);
        save(&path, &entries).unwrap();
        assert_eq!(load_from(&path), [old]);
    }
}
