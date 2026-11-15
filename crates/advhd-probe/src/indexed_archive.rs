//! Validated index with original entry order and on-demand raw payload reads.
use std::{
    fs::File,
    io::{self, Read, Seek, SeekFrom},
    path::Path,
};

pub(crate) struct Entry {
    pub name: String,
    offset: u64,
    size: usize,
}

pub(crate) struct IndexedArchive {
    file: File,
    pub entries: Vec<Entry>,
}
impl IndexedArchive {
    pub fn open(path: &Path) -> io::Result<Self> {
        let mut file = File::open(path)?;
        let length = file.metadata()?.len();
        if length > crate::MAX_ARCHIVE_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("archive exceeds {} bytes", crate::MAX_ARCHIVE_BYTES),
            ));
        }
        let mut header = [0; 8];
        file.read_exact(&mut header)?;
        let index_size = u32::from_le_bytes(header[4..8].try_into().unwrap()) as usize;
        if index_size as u64 + 8 > length {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "archive index extends beyond input",
            ));
        }
        let mut prefix = vec![0; 8 + index_size];
        prefix[..8].copy_from_slice(&header);
        file.read_exact(&mut prefix[8..])?;
        let index = advhd_archive::WillV2Index::parse(&prefix, length)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        let entries = index
            .entries()
            .iter()
            .map(|entry| Entry {
                name: entry.name().to_owned(),
                offset: entry.payload_offset() as u64,
                size: entry.payload_size(),
            })
            .collect();
        Ok(Self { file, entries })
    }
    pub fn matching_count(&self, name: &str) -> usize {
        self.entries
            .iter()
            .filter(|entry| entry.name.eq_ignore_ascii_case(name))
            .count()
    }
    pub fn payload_at(&mut self, index: usize) -> io::Result<Vec<u8>> {
        let entry = &self.entries[index];
        self.file.seek(SeekFrom::Start(entry.offset))?;
        let mut payload = vec![0; entry.size];
        self.file.read_exact(&mut payload)?;
        Ok(payload)
    }
    pub fn unique_payload(&mut self, name: &str) -> io::Result<Vec<u8>> {
        let mut matches = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| entry.name.eq_ignore_ascii_case(name));
        let first = matches.next().map(|(index, _)| index);
        if first.is_none() || matches.next().is_some() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "expected one resource entry",
            ));
        }
        self.payload_at(first.unwrap())
    }
    pub fn script_payloads(&mut self) -> io::Result<Vec<(String, Vec<u8>)>> {
        let indices: Vec<_> = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| {
                Path::new(&entry.name)
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("ws2"))
            })
            .map(|(index, _)| index)
            .collect();
        indices
            .into_iter()
            .map(|index| Ok((self.entries[index].name.clone(), self.payload_at(index)?)))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    fn fixture(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut index = Vec::new();
        let mut payloads = Vec::new();
        for (name, payload) in entries {
            index.extend_from_slice(&(payload.len() as u32).to_le_bytes());
            index.extend_from_slice(&(payloads.len() as u32).to_le_bytes());
            for unit in name.encode_utf16().chain([0]) {
                index.extend_from_slice(&unit.to_le_bytes());
            }
            payloads.extend_from_slice(payload);
        }
        let mut bytes = (entries.len() as u32).to_le_bytes().to_vec();
        bytes.extend_from_slice(&(index.len() as u32).to_le_bytes());
        bytes.extend(index);
        bytes.extend(payloads);
        bytes
    }
    fn path() -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "advhd-indexed-{}-{}.arc",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ))
    }
    #[test]
    fn raw_payloads_order_case_duplicates_and_script_filter_match_full_archive() {
        let bytes = fixture(&[
            ("z.WS2", b"first"),
            ("image.png", b"png"),
            ("Z.ws2", b"second"),
            ("a.ws2", b"last"),
        ]);
        let path = path();
        std::fs::write(&path, &bytes).unwrap();
        let mut indexed = IndexedArchive::open(&path).unwrap();
        let full = advhd_archive::WillV2Archive::parse(&bytes).unwrap();
        assert_eq!(indexed.matching_count("Z.Ws2"), 2);
        assert!(indexed.unique_payload("z.ws2").is_err());
        assert!(indexed.unique_payload("missing").is_err());
        assert_eq!(indexed.unique_payload("IMAGE.PNG").unwrap(), b"png");
        for (i, entry) in full.entries().iter().enumerate() {
            assert_eq!(indexed.entries[i].name, entry.name());
            assert_eq!(indexed.payload_at(i).unwrap(), entry.raw_payload());
        }
        assert_eq!(
            indexed.script_payloads().unwrap(),
            vec![
                ("z.WS2".into(), b"first".to_vec()),
                ("Z.ws2".into(), b"second".to_vec()),
                ("a.ws2".into(), b"last".to_vec())
            ]
        );
        drop(indexed);
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn invalid_index_and_unselected_payload_ranges_are_not_skipped() {
        let valid = fixture(&[("a.ws2", b"body"), ("image.png", b"unselected")]);
        let path = path();
        for length in 0..valid.len() {
            std::fs::write(&path, &valid[..length]).unwrap();
            assert!(IndexedArchive::open(&path).is_err(), "truncation {length}");
        }
        for (offset, value) in [(0, 0u32), (4, u32::MAX), (8, u32::MAX), (12, u32::MAX)] {
            let mut bad = valid.clone();
            bad[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
            std::fs::write(&path, bad).unwrap();
            assert!(IndexedArchive::open(&path).is_err());
        }
        let mut bad = valid.clone();
        bad[16..18].copy_from_slice(&0xD800u16.to_le_bytes());
        std::fs::write(&path, bad).unwrap();
        assert!(IndexedArchive::open(&path).is_err());
        std::fs::write(&path, &valid).unwrap();
        let mut indexed = IndexedArchive::open(&path).unwrap();
        File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_len(0)
            .unwrap();
        assert!(indexed.payload_at(0).is_err());
        drop(indexed);
        std::fs::remove_file(path).unwrap();
    }
}
