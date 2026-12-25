use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const DEFAULT_MAX_ITEMS: usize = 100;
pub const MAX_TEXT_BYTES: usize = 20 * 1024;
pub const MAX_IMAGE_BYTES: usize = 8 * 1024 * 1024;

const MAGIC_V1: &[u8; 5] = b"LBRD1";
const MAGIC_V2: &[u8; 5] = b"LBRD2";
const MAGIC_V3: &[u8; 5] = b"LBRD3";
const MAGIC_V4: &[u8; 5] = b"LBRD4";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum ImageFormat {
    DibV5 = 0,
    Dib = 1,
    Bitmap = 2,
}

impl ImageFormat {
    pub fn from_byte(b: u8) -> Self {
        match b {
            0 => Self::DibV5,
            1 => Self::Dib,
            2 => Self::Bitmap,
            _ => Self::Dib,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImageMeta {
    pub format: ImageFormat,
    pub file_id: i64,
    pub raw_size: u32,
    pub content_hash: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item {
    Text(String),
    Image(ImageMeta),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub ts_unix: i64,
    pub item: Item,
    pub sticky: bool,
}

pub fn hash_bytes(data: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in data {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    if hash == 0 {
        1
    } else {
        hash
    }
}

pub fn truncate_utf8_safe(s: &str, max_bytes: usize) -> String {
    if s.len() <= max_bytes {
        return s.to_string();
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    s[..end].to_string()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct History {
    entries: Vec<Entry>,
    max_items: usize,
}

impl History {
    pub fn new(max_items: usize) -> Self {
        Self {
            entries: Vec::new(),
            max_items,
        }
    }

    pub fn max_items(&self) -> usize {
        self.max_items
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn non_sticky_count(&self) -> usize {
        self.entries.iter().filter(|e| !e.sticky).count()
    }

    pub fn sticky_count(&self) -> usize {
        self.entries.iter().filter(|e| e.sticky).count()
    }

    pub fn push(&mut self, entry: Entry) -> (bool, Vec<ImageMeta>) {
        let mut evicted_images = Vec::new();
        if let Some(last) = self.entries.last() {
            if is_duplicate(last, &entry) {
                if let Item::Image(meta) = entry.item {
                    evicted_images.push(meta);
                }
                return (false, evicted_images);
            }
        }
        self.entries.push(entry);
        let mut non_sticky = self.non_sticky_count();
        while non_sticky > self.max_items {
            if let Some(pos) = self.entries.iter().position(|e| !e.sticky) {
                let removed = self.entries.remove(pos);
                if let Item::Image(meta) = removed.item {
                    evicted_images.push(meta);
                }
                non_sticky -= 1;
            } else {
                break;
            }
        }
        (true, evicted_images)
    }

    pub fn remove_at(&mut self, idx: usize) -> Option<Entry> {
        if idx < self.entries.len() {
            Some(self.entries.remove(idx))
        } else {
            None
        }
    }

    pub fn toggle_sticky(&mut self, idx: usize) -> Option<bool> {
        let entry = self.entries.get_mut(idx)?;
        entry.sticky = !entry.sticky;
        Some(entry.sticky)
    }

    pub fn clear_non_sticky(&mut self) -> Vec<ImageMeta> {
        let mut evicted = Vec::new();
        self.entries.retain(|e| {
            if e.sticky {
                true
            } else {
                if let Item::Image(meta) = e.item {
                    evicted.push(meta);
                }
                false
            }
        });
        evicted
    }

    pub fn encode_v4(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(MAGIC_V4);
        out.extend_from_slice(&(self.entries.len() as u32).to_le_bytes());
        for entry in &self.entries {
            out.extend_from_slice(&entry.ts_unix.to_le_bytes());
            out.push(if entry.sticky { 1 } else { 0 });
            match &entry.item {
                Item::Text(text) => {
                    out.push(1);
                    out.extend_from_slice(&(text.len() as u32).to_le_bytes());
                    out.extend_from_slice(text.as_bytes());
                }
                Item::Image(img) => {
                    out.push(2);
                    out.push(img.format as u8);
                    out.extend_from_slice(&img.file_id.to_le_bytes());
                    out.extend_from_slice(&img.raw_size.to_le_bytes());
                    out.extend_from_slice(&img.content_hash.to_le_bytes());
                }
            }
        }
        out
    }

    pub fn decode_bytes(blob: &[u8], max_items: usize) -> Result<Self, &'static str> {
        if blob.len() < 9 {
            return Err("truncated history header");
        }
        let magic = &blob[0..5];
        let version = if magic == MAGIC_V4 {
            4
        } else if magic == MAGIC_V3 {
            3
        } else if magic == MAGIC_V2 {
            2
        } else if magic == MAGIC_V1 {
            1
        } else {
            return Err("unknown history magic");
        };

        let mut reader = SliceReader { data: blob, pos: 5 };
        let count = reader.read_u32()?;
        let mut history = Self::new(max_items);

        for _ in 0..count {
            let ts_unix = reader.read_i64()?;
            let sticky = if version == 1 {
                false
            } else {
                (reader.read_u8()? & 1) != 0
            };
            let kind = reader.read_u8()?;
            match kind {
                1 => {
                    let len = reader.read_u32()? as usize;
                    let bytes = reader.read_slice(len)?;
                    let text = String::from_utf8_lossy(bytes).into_owned();
                    history.push(Entry {
                        ts_unix,
                        item: Item::Text(text),
                        sticky,
                    });
                }
                2 => {
                    let fmt = ImageFormat::from_byte(reader.read_u8()?);
                    if version >= 3 {
                        let file_id = reader.read_i64()?;
                        let raw_size = reader.read_u32()?;
                        let content_hash = if version >= 4 {
                            reader.read_u64()?
                        } else {
                            0
                        };
                        history.push(Entry {
                            ts_unix,
                            item: Item::Image(ImageMeta {
                                format: fmt,
                                file_id,
                                raw_size,
                                content_hash,
                            }),
                            sticky,
                        });
                    } else {
                        let data_len = reader.read_u32()? as usize;
                        let raw_data = reader.read_slice(data_len)?;
                        history.push(Entry {
                            ts_unix,
                            item: Item::Image(ImageMeta {
                                format: fmt,
                                file_id: ts_unix,
                                raw_size: data_len as u32,
                                content_hash: hash_bytes(raw_data),
                            }),
                            sticky,
                        });
                    }
                }
                _ => return Err("invalid entry kind"),
            }
        }
        Ok(history)
    }

    pub fn save_atomic(&self, path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        let payload = self.encode_v4();
        let tmp = temp_sibling_path(path);
        {
            let mut file = fs::File::create(&tmp)?;
            file.write_all(&payload)?;
            file.sync_all()?;
        }
        if let Err(err) = fs::rename(&tmp, path) {
            #[cfg(windows)]
            {
                if path.exists() {
                    let _ = fs::remove_file(path);
                    if fs::rename(&tmp, path).is_ok() {
                        return Ok(());
                    }
                }
            }
            let _ = fs::remove_file(&tmp);
            return Err(err);
        }
        Ok(())
    }

    pub fn load_file(path: &Path, max_items: usize) -> io::Result<Self> {
        match fs::read(path) {
            Ok(bytes) => {
                if bytes.len() < 9 {
                    return Ok(Self::new(max_items));
                }
                Self::decode_bytes(&bytes, max_items)
                    .map_err(|msg| io::Error::new(io::ErrorKind::InvalidData, msg))
            }
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(Self::new(max_items)),
            Err(err) => Err(err),
        }
    }
}

fn is_duplicate(a: &Entry, b: &Entry) -> bool {
    match (&a.item, &b.item) {
        (Item::Text(at), Item::Text(bt)) => at == bt,
        (Item::Image(ai), Item::Image(bi)) => {
            ai.raw_size == bi.raw_size
                && ai.content_hash != 0
                && ai.content_hash == bi.content_hash
        }
        _ => false,
    }
}

struct SliceReader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> SliceReader<'a> {
    fn read_slice(&mut self, len: usize) -> Result<&'a [u8], &'static str> {
        let end = self.pos.checked_add(len).ok_or("length overflow")?;
        if end > self.data.len() {
            return Err("unexpected EOF");
        }
        let out = &self.data[self.pos..end];
        self.pos = end;
        Ok(out)
    }

    fn read_u8(&mut self) -> Result<u8, &'static str> {
        Ok(self.read_slice(1)?[0])
    }

    fn read_u32(&mut self) -> Result<u32, &'static str> {
        let s = self.read_slice(4)?;
        Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }

    fn read_i64(&mut self) -> Result<i64, &'static str> {
        let s = self.read_slice(8)?;
        Ok(i64::from_le_bytes([
            s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7],
        ]))
    }

    fn read_u64(&mut self) -> Result<u64, &'static str> {
        let s = self.read_slice(8)?;
        Ok(u64::from_le_bytes([
            s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7],
        ]))
    }
}

fn temp_sibling_path(target: &Path) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let pid = std::process::id();
    let name = target
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("history.bin");
    let tmp = format!(".{name}.tmp.{pid}.{nanos}");
    match target.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.join(tmp),
        _ => PathBuf::from(tmp),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sticky_entries_do_not_consume_max_items_capacity() {
        let mut h = History::new(4);
        for i in 0..16 {
            h.push(Entry {
                ts_unix: i,
                item: Item::Text(format!("pin-{i}")),
                sticky: true,
            });
        }
        for i in 0..6 {
            h.push(Entry {
                ts_unix: 100 + i,
                item: Item::Text(format!("clip-{i}")),
                sticky: false,
            });
        }
        assert_eq!(h.len(), 20);
        assert_eq!(h.sticky_count(), 16);
        assert_eq!(h.non_sticky_count(), 4);
        let non_sticky: Vec<&str> = h
            .entries()
            .iter()
            .filter(|e| !e.sticky)
            .map(|e| match &e.item {
                Item::Text(t) => t.as_str(),
                Item::Image(_) => "",
            })
            .collect();
        assert_eq!(non_sticky, vec!["clip-2", "clip-3", "clip-4", "clip-5"]);
    }

    #[test]
    fn v4_binary_roundtrip_and_consecutive_dedupe() {
        let mut h = History::new(10);
        h.push(Entry {
            ts_unix: 1,
            item: Item::Text("hello".to_string()),
            sticky: false,
        });
        let (pushed, _) = h.push(Entry {
            ts_unix: 2,
            item: Item::Text("hello".to_string()),
            sticky: false,
        });
        assert!(!pushed);
        h.push(Entry {
            ts_unix: 3,
            item: Item::Image(ImageMeta {
                format: ImageFormat::DibV5,
                file_id: 42,
                raw_size: 1024,
                content_hash: 999,
            }),
            sticky: true,
        });
        let encoded = h.encode_v4();
        let decoded = History::decode_bytes(&encoded, 10).unwrap();
        assert_eq!(h, decoded);
    }
}
