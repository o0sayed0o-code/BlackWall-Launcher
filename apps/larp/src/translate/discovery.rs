//! Locate possible shader containers before reading their bodies. An archive can
//! carry its SGD5 signature after the records, and packed shaders precede raw
//! ones in the preparation order regardless of their offsets.

use std::borrow::Cow;
use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::ops::Range;
use std::path::Path;
use std::time::UNIX_EPOCH;

use larp_game::sgd5;
use larp_shader::Container;
use memchr::memmem;

use super::MAX_FILE;

const INDEX_FILE: &str = "scan-index-v1.bin";
const INDEX_MAGIC: &[u8; 8] = b"BWIDX1\0\0";
const MAX_INDEX_BYTES: usize = 32 << 20;
const MAX_INDEX_ENTRIES: usize = 200_000;
const MAX_SPANS_PER_FILE: usize = 500_000;

/// Cached container byte ranges for a scanned archive file (> 1 MiB).
/// Keyed by `(len, mtime_secs, mtime_nanos)` so any modified archive is
/// automatically rescanned while unchanged archives skip sequential scanning.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct IndexedFile {
    pub(super) len: u64,
    pub(super) mtime_secs: i64,
    pub(super) mtime_nanos: u32,
    pub(super) archive: bool,
    pub(super) packed: Vec<Range<usize>>,
    pub(super) raw: Vec<Range<usize>>,
}

impl IndexedFile {
    pub(super) fn matches(&self, len: u64, mtime_secs: i64, mtime_nanos: u32) -> bool {
        self.len == len && self.mtime_secs == mtime_secs && self.mtime_nanos == mtime_nanos
    }

    pub(super) fn is_empty_of_shaders(&self) -> bool {
        (!self.archive || self.packed.is_empty()) && self.raw.is_empty()
    }
}

/// Persistent, BLAKE3-verified local file-scan index stored inside `cache_dir`.
/// Speeds up repeat `prepare-shaders` runs from tens of seconds of sequential
/// multi-GB archive scanning down to < 2 seconds without touching shaders or
/// cache keys.
#[derive(Default)]
pub(super) struct ScanIndex {
    entries: HashMap<String, IndexedFile>,
    dirty: bool,
}

impl ScanIndex {
    pub(super) fn load(cache_dir: &Path) -> Self {
        let path = cache_dir.join(INDEX_FILE);
        let Ok(bytes) = std::fs::read(&path) else {
            return Self::default();
        };
        Self::decode(&bytes).unwrap_or_default()
    }

    pub(super) fn get(&self, path: &Path) -> Option<&IndexedFile> {
        self.entries.get(&index_key(path))
    }

    pub(super) fn insert(&mut self, path: &Path, entry: IndexedFile) {
        let key = index_key(path);
        if self.entries.get(&key) != Some(&entry) {
            self.entries.insert(key, entry);
            self.dirty = true;
        }
    }

    pub(super) fn save(&self, cache_dir: &Path) {
        if !self.dirty {
            return;
        }
        let encoded = self.encode();
        if encoded.len() > MAX_INDEX_BYTES {
            return;
        }
        let _ = std::fs::create_dir_all(cache_dir);
        let dest = cache_dir.join(INDEX_FILE);
        let tmp = cache_dir.join(format!("{INDEX_FILE}.{}.tmp", std::process::id()));
        let write_ok = (|| -> io::Result<()> {
            let mut f = File::create(&tmp)?;
            f.write_all(&encoded)?;
            f.flush()?;
            Ok(())
        })();
        if write_ok.is_ok() {
            if std::fs::rename(&tmp, &dest).is_err() {
                let _ = std::fs::remove_file(&dest);
                let _ = std::fs::rename(&tmp, &dest);
            }
        } else {
            let _ = std::fs::remove_file(&tmp);
        }
    }

    fn encode(&self) -> Vec<u8> {
        let mut buf = Vec::with_capacity(4096);
        buf.extend_from_slice(INDEX_MAGIC);
        let mut keys: Vec<&String> = self.entries.keys().collect();
        keys.sort_unstable();
        buf.extend_from_slice(&(keys.len() as u32).to_le_bytes());
        for key in keys {
            let entry = &self.entries[key];
            let kb = key.as_bytes();
            buf.extend_from_slice(&(kb.len() as u32).to_le_bytes());
            buf.extend_from_slice(kb);
            buf.extend_from_slice(&entry.len.to_le_bytes());
            buf.extend_from_slice(&entry.mtime_secs.to_le_bytes());
            buf.extend_from_slice(&entry.mtime_nanos.to_le_bytes());
            buf.push(u8::from(entry.archive));
            write_ranges(&mut buf, &entry.packed);
            write_ranges(&mut buf, &entry.raw);
        }
        let digest = blake3::hash(&buf);
        buf.extend_from_slice(digest.as_bytes());
        buf
    }

    fn decode(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < INDEX_MAGIC.len() + 4 + 32 || bytes.len() > MAX_INDEX_BYTES {
            return None;
        }
        let (body, trailer) = bytes.split_at(bytes.len() - 32);
        if &body[..INDEX_MAGIC.len()] != INDEX_MAGIC {
            return None;
        }
        if blake3::hash(body).as_bytes() != trailer {
            return None;
        }
        let mut cur = &body[INDEX_MAGIC.len()..];
        let count = read_u32(&mut cur)? as usize;
        if count > MAX_INDEX_ENTRIES {
            return None;
        }
        let mut entries = HashMap::with_capacity(count.min(4096));
        for _ in 0..count {
            let klen = read_u32(&mut cur)? as usize;
            if klen > cur.len() || klen > 32_768 {
                return None;
            }
            let (kb, rest) = cur.split_at(klen);
            cur = rest;
            let key = std::str::from_utf8(kb).ok()?.to_owned();
            let len = read_u64(&mut cur)?;
            let mtime_secs = read_i64(&mut cur)?;
            let mtime_nanos = read_u32(&mut cur)?;
            if cur.is_empty() {
                return None;
            }
            let archive = cur[0] != 0;
            cur = &cur[1..];
            let packed = read_ranges(&mut cur)?;
            let raw = read_ranges(&mut cur)?;
            entries.insert(
                key,
                IndexedFile {
                    len,
                    mtime_secs,
                    mtime_nanos,
                    archive,
                    packed,
                    raw,
                },
            );
        }
        if !cur.is_empty() {
            return None;
        }
        Some(Self { entries, dirty: false })
    }
}

fn index_key(path: &Path) -> String {
    let raw = path.to_string_lossy();
    #[cfg(windows)]
    {
        raw.to_ascii_lowercase()
    }
    #[cfg(not(windows))]
    {
        raw.into_owned()
    }
}

fn file_stamp(meta: &std::fs::Metadata) -> (u64, i64, u32) {
    let len = meta.len();
    let (secs, nanos) = match meta.modified() {
        Ok(t) => match t.duration_since(UNIX_EPOCH) {
            Ok(d) => (d.as_secs() as i64, d.subsec_nanos()),
            Err(e) => {
                let d = e.duration();
                (-(d.as_secs() as i64), d.subsec_nanos())
            }
        },
        Err(_) => (0, 0),
    };
    (len, secs, nanos)
}

fn write_ranges(buf: &mut Vec<u8>, ranges: &[Range<usize>]) {
    buf.extend_from_slice(&(ranges.len() as u32).to_le_bytes());
    for r in ranges {
        buf.extend_from_slice(&(r.start as u64).to_le_bytes());
        buf.extend_from_slice(&(r.end as u64).to_le_bytes());
    }
}

fn read_ranges(cur: &mut &[u8]) -> Option<Vec<Range<usize>>> {
    let count = read_u32(cur)? as usize;
    if count > MAX_SPANS_PER_FILE {
        return None;
    }
    let mut out = Vec::with_capacity(count.min(4096));
    for _ in 0..count {
        let start = usize::try_from(read_u64(cur)?).ok()?;
        let end = usize::try_from(read_u64(cur)?).ok()?;
        if end < start {
            return None;
        }
        out.push(start..end);
    }
    Some(out)
}

fn read_u32(cur: &mut &[u8]) -> Option<u32> {
    if cur.len() < 4 {
        return None;
    }
    let (head, rest) = cur.split_at(4);
    *cur = rest;
    Some(u32::from_le_bytes(head.try_into().ok()?))
}

fn read_u64(cur: &mut &[u8]) -> Option<u64> {
    if cur.len() < 8 {
        return None;
    }
    let (head, rest) = cur.split_at(8);
    *cur = rest;
    Some(u64::from_le_bytes(head.try_into().ok()?))
}

fn read_i64(cur: &mut &[u8]) -> Option<i64> {
    if cur.len() < 8 {
        return None;
    }
    let (head, rest) = cur.split_at(8);
    *cur = rest;
    Some(i64::from_le_bytes(head.try_into().ok()?))
}

const BLOCK: usize = 1 << 20;
// Match larp-shader/src/dxbc.rs. Reject impossible tables before a large
// body can coalesce every other valid candidate into a single read.
const MAX_DXBC_PARTS: usize = 256;

fn reserve(buf: &mut Vec<u8>, size: usize) -> io::Result<()> {
    buf.try_reserve_exact(size)
        .map_err(|_| io::Error::from(io::ErrorKind::OutOfMemory))
}

// Cover a marker at the last byte of a block, including the preceding
// kind and size in an SGD5 record or the rest of a raw DXBC header.
const BEFORE: usize = 6;
const AFTER: usize = 31;

// Nearby candidates share a read. Never split an overlapping pair:
// a nested marker must be visited only once, in its original order.
fn cover(spans: &mut Vec<Range<usize>>, bytes: Range<usize>) {
    if let Some(last) = spans.last_mut()
        && (bytes.start < last.end || bytes.end - last.start <= BLOCK)
    {
        last.end = last.end.max(bytes.end);
    } else {
        spans.push(bytes);
    }
}

// A small file and a candidate window use the same streaming paths. Stop
// before parsing the next container if the queue closes.
fn visit_slice(data: &[u8], packed: bool, emit: &mut impl FnMut(Cow<'_, [u8]>) -> bool) -> bool {
    if packed {
        return sgd5::unpacked(data).all(|bytes| emit(Cow::Owned(bytes)));
    }
    for at in memmem::find_iter(data, b"DXBC") {
        if let Ok(shader) = Container::parse(&data[at..])
            && !emit(Cow::Borrowed(shader.raw))
        {
            return false;
        }
    }
    true
}

/// Stop reading candidates as soon as the downstream queue declines a record.
#[cfg(test)]
pub(super) fn visit(path: &Path, mut emit: impl FnMut(Cow<'_, [u8]>) -> bool) -> io::Result<()> {
    let mut file = File::open(path)?;
    let len = file.metadata()?.len();
    if len > MAX_FILE {
        return Ok(());
    }
    let len = len as usize;
    if len <= BLOCK {
        let mut data = Vec::new();
        reserve(&mut data, len)?;
        file.take(len as u64).read_to_end(&mut data)?;
        if sgd5::is_sgd5(&data) && !visit_slice(&data, true, &mut emit) {
            return Ok(());
        }
        visit_slice(&data, false, &mut emit);
        return Ok(());
    }
    scan(&mut file, len, emit)
}

/// Checks if a file is large enough to benefit from indexing and whether the
/// cached metadata matches. Returns `true` when the file needs header scanning.
pub(super) fn needs_index_scan(path: &Path, cached: Option<&IndexedFile>) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    let (len, secs, nanos) = file_stamp(&meta);
    if len <= BLOCK as u64 || len > MAX_FILE {
        return false;
    }
    !cached.is_some_and(|c| c.matches(len, secs, nanos))
}

/// Parallel-safe header-only scanner for a large file (> 1 MiB) returning only
/// compact byte spans (zero shader bodies retained in memory).
pub(super) fn scan_file_for_index(path: &Path) -> io::Result<Option<IndexedFile>> {
    let mut file = File::open(path)?;
    let meta = file.metadata()?;
    let (len, mtime_secs, mtime_nanos) = file_stamp(&meta);
    if len <= BLOCK as u64 || len > MAX_FILE {
        return Ok(None);
    }
    let (actual_len, archive, packed, raw) = discover_spans(&mut file, len as usize)?;
    Ok(Some(IndexedFile {
        len: actual_len as u64,
        mtime_secs,
        mtime_nanos,
        archive,
        packed,
        raw,
    }))
}

/// Visits shader containers using a cached [`IndexedFile`] when `(len, mtime)`
/// match, skipping sequential multi-GB scanning completely on unchanged files.
/// Returns `Ok((hit, Some(new_entry)))` when a large file was freshly scanned.
pub(super) fn visit_indexed(
    path: &Path,
    cached: Option<&IndexedFile>,
    mut emit: impl FnMut(Cow<'_, [u8]>) -> bool,
) -> io::Result<(bool, Option<IndexedFile>)> {
    let mut file = File::open(path)?;
    let meta = file.metadata()?;
    let (len, mtime_secs, mtime_nanos) = file_stamp(&meta);
    if len > MAX_FILE {
        return Ok((false, None));
    }
    let len_usize = len as usize;
    if len_usize <= BLOCK {
        let mut data = Vec::new();
        reserve(&mut data, len_usize)?;
        file.take(len).read_to_end(&mut data)?;
        if sgd5::is_sgd5(&data) && !visit_slice(&data, true, &mut emit) {
            return Ok((false, None));
        }
        visit_slice(&data, false, &mut emit);
        return Ok((false, None));
    }
    if let Some(entry) = cached
        && entry.matches(len, mtime_secs, mtime_nanos)
    {
        if entry.is_empty_of_shaders() {
            return Ok((true, None));
        }
        emit_spans(
            &mut file,
            len_usize,
            entry.archive,
            &entry.packed,
            &entry.raw,
            emit,
        )?;
        return Ok((true, None));
    }
    let (actual_len, archive, packed, raw) = discover_spans(&mut file, len_usize)?;
    emit_spans(&mut file, actual_len, archive, &packed, &raw, emit)?;
    Ok((
        false,
        Some(IndexedFile {
            len: actual_len as u64,
            mtime_secs,
            mtime_nanos,
            archive,
            packed,
            raw,
        }),
    ))
}

#[cfg(test)]
fn scan(
    input: &mut (impl Read + Seek),
    len: usize,
    emit: impl FnMut(Cow<'_, [u8]>) -> bool,
) -> io::Result<()> {
    let (actual_len, archive, packed, raw) = discover_spans(input, len)?;
    emit_spans(input, actual_len, archive, &packed, &raw, emit)
}

fn discover_spans(
    input: &mut (impl Read + Seek),
    mut len: usize,
) -> io::Result<(usize, bool, Vec<Range<usize>>, Vec<Range<usize>>)> {
    let mut raw = Vec::new();
    let mut packed = Vec::new();
    let mut archive = false;
    let mut buf = Vec::new();
    reserve(&mut buf, len.min(BLOCK + BEFORE + AFTER))?;
    let mut previous = 0;
    let mut start = 0usize;
    while start < len {
        let left = start.saturating_sub(BEFORE);
        let right = (start + BLOCK + AFTER).min(len);
        buf.drain(..left - previous);
        previous = left;
        // A file can shrink between metadata and either read. Only inspect
        // the bytes we received, including any complete records before EOF.
        let need = right - left - buf.len();
        if input.by_ref().take(need as u64).read_to_end(&mut buf)? < need {
            len = left + buf.len();
        }
        let until = (start + BLOCK).min(len);
        let data = &buf[..];
        archive = archive || sgd5::is_sgd5(data);
        let from = start - left;
        let markers = &data[from..(until - left + 3).min(data.len())];
        for pos in memmem::find_iter(markers, b"DXBC") {
            // Size is only a read hint. Container::parse still validates
            // the complete header, offsets and parts below.
            let at = start + pos;
            if len - at >= 32 {
                let word = from + pos + 24;
                let size = u32::from_le_bytes(data[word..word + 4].try_into().unwrap()) as usize;
                let parts =
                    u32::from_le_bytes(data[word + 4..word + 8].try_into().unwrap()) as usize;
                if (32..=len - at).contains(&size)
                    && parts <= MAX_DXBC_PARTS
                    && parts <= (size - 32) / 4
                {
                    cover(&mut raw, at..at + size);
                }
            }
        }
        for (offset, size) in sgd5::record_headers(data) {
            let at = left + offset;
            if (start..until).contains(&at) && size <= len - at {
                cover(&mut packed, at - BEFORE..at + size);
            }
        }
        start = until;
    }
    Ok((len, archive, packed, raw))
}

fn emit_spans(
    input: &mut (impl Read + Seek),
    mut len: usize,
    archive: bool,
    packed: &[Range<usize>],
    raw: &[Range<usize>],
    mut emit: impl FnMut(Cow<'_, [u8]>) -> bool,
) -> io::Result<()> {
    let mut buf = Vec::new();
    for (spans, is_packed) in [(packed, true), (raw, false)] {
        if is_packed && !archive {
            continue;
        }
        for range in spans {
            if range.start >= len {
                break;
            }
            input.seek(SeekFrom::Start(range.start as u64))?;
            let size = range.end.min(len) - range.start;
            buf.clear();
            reserve(&mut buf, size)?;
            if input.by_ref().take(size as u64).read_to_end(&mut buf)? < size {
                len = range.start + buf.len();
            }
            if !visit_slice(&buf, is_packed, &mut emit) {
                return Ok(());
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::sources;
    use super::*;
    use std::io::Cursor;

    #[cfg(test)]
fn scan(
        input: &mut (impl Read + Seek),
        len: usize,
        mut emit: impl FnMut(Cow<'_, [u8]>),
    ) -> io::Result<()> {
        super::scan(input, len, |bytes| {
            emit(bytes);
            true
        })
    }

    // Raw deflate containing the same empty DXBC as the small-file scan fixture.
    const PACKED: &[u8] = b"\x00\x32\x17\0\0\0\xe7\xdc\x0d\0\x17\0\0\0\x20\0\0\0\x73\x89\x70\x72\x66\xc0\x02\x14\xa0\x34\x00";

    fn raw(id: u8, size: usize) -> Vec<u8> {
        let mut data = vec![0; size];
        data[..4].copy_from_slice(b"DXBC");
        data[4] = id;
        data[24..28].copy_from_slice(&(size as u32).to_le_bytes());
        data
    }

    fn compare(data: &[u8]) -> Vec<Vec<u8>> {
        let expected: Vec<_> = sources(data)
            .into_iter()
            .filter_map(|source| source.bytes().map(Cow::into_owned))
            .collect();
        let mut got = Vec::new();
        scan(&mut Cursor::new(data), data.len(), |s| {
            got.push(s.into_owned())
        })
        .unwrap();
        assert_eq!(got, expected);
        got
    }

    #[test]
    fn packed_records_precede_raw_and_can_stop_both_scan_paths() -> io::Result<()> {
        let nonce = std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos();
        let path = std::env::temp_dir().join(format!("blackwall-mixed-{}-{nonce}", std::process::id()));
        for padding in [0, BLOCK] {
            let mut data = raw(1, 32);
            data.extend_from_slice(PACKED);
            data.extend_from_slice(PACKED);
            data.resize(data.len() + padding, 0);
            data.extend_from_slice(b"SGD5");
            std::fs::write(&path, data)?;
            let mut ids = Vec::new();
            visit(&path, |bytes| {
                ids.push(bytes[4]);
                false
            })?;
            assert_eq!(ids, [0]);
            ids.clear();
            visit(&path, |bytes| {
                ids.push(bytes[4]);
                true
            })?;
            std::fs::remove_file(&path)?;
            assert_eq!(ids, [0, 0, 1]);
        }
        Ok(())
    }

    #[test]
    fn split_headers_and_late_archive_magic_keep_packed_then_raw_order() {
        for offset in [
            BLOCK - 31,
            BLOCK - 3,
            BLOCK - 1,
            BLOCK,
            BLOCK + 1,
            BLOCK + 5,
        ] {
            let mut data = vec![0; 3 * BLOCK + 2];
            data[..32].copy_from_slice(&raw(1, 32));
            data[offset..offset + 32].copy_from_slice(&raw(2, 32));
            let start = BLOCK + offset - BEFORE;
            data[start..start + PACKED.len()].copy_from_slice(PACKED);
            data[3 * BLOCK - 2..].copy_from_slice(b"SGD5");
            let got = compare(&data);
            assert_eq!(got, [raw(0, 32), raw(1, 32), raw(2, 32)]);
            data[3 * BLOCK - 2] = 0;
            assert_eq!(compare(&data).len(), 2);
        }
    }

    #[test]
    fn nested_and_repeated_raw_containers_are_emitted_once_per_offset() {
        let mut data = raw(1, 2 * BLOCK + 32);
        for at in [BLOCK - 1, BLOCK + 31, 2 * BLOCK] {
            data[at..at + 32].copy_from_slice(&raw(2, 32));
        }
        assert_eq!(compare(&data).len(), 4);
    }

    #[test]
    fn invalid_lengths_corrupt_bodies_and_incomplete_tails_do_not_hide_valid_records() {
        let mut data = vec![0; BLOCK + 512];
        data[..4].copy_from_slice(b"SGD5");
        data[16..48].copy_from_slice(&raw(1, 32));
        data[40..44].copy_from_slice(&u32::MAX.to_le_bytes());
        data[64..96].copy_from_slice(&raw(2, 32));
        data[92..96].copy_from_slice(&1u32.to_le_bytes());
        data[128..128 + PACKED.len()].copy_from_slice(PACKED);
        data[146] = 0xff;
        data[BLOCK..BLOCK + 32].copy_from_slice(&raw(3, 32));
        data.extend_from_slice(&PACKED[..PACKED.len() - 1]);
        assert_eq!(compare(&data), [raw(3, 32)]);
        data.extend_from_slice(b"DXBC");
        compare(&data);
    }

    #[test]
    fn dense_input_handles_short_reads_without_requesting_the_whole_file() {
        struct ShortReads(Cursor<Vec<u8>>);
        impl Read for ShortReads {
            fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
                assert!(buf.len() <= BLOCK + BEFORE + AFTER);
                let len = buf.len().min(8191);
                self.0.read(&mut buf[..len])
            }
        }
        impl Seek for ShortReads {
            fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
                self.0.seek(pos)
            }
        }

        let data = raw(7, 16384).repeat(192);
        let len = data.len();
        let mut input = ShortReads(Cursor::new(data));
        let mut count = 0;
        scan(&mut input, len, |s| {
            assert_eq!(s.len(), 16384);
            count += 1;
        })
        .unwrap();
        assert_eq!(count, 192);
    }

    #[test]
    fn invalid_part_count_does_not_force_a_whole_file_reread() {
        let mut data = vec![0; 3 * BLOCK];
        data[..4].copy_from_slice(b"DXBC");
        data[24..28].copy_from_slice(&(3 * BLOCK as u32).to_le_bytes());
        data[BLOCK..BLOCK + 32].copy_from_slice(&raw(1, 32));
        data[2 * BLOCK..2 * BLOCK + 32].copy_from_slice(&raw(2, 32));
        // 257 offsets fit in the declared body but exceed the parser's limit.
        for count in [257u32, u32::MAX] {
            data[28..32].copy_from_slice(&count.to_le_bytes());
            assert!(Container::parse(&data).is_err());
            let mut input = Cursor::new(&data);
            let mut ids = Vec::new();
            scan(&mut input, data.len(), |bytes| ids.push(bytes[4])).unwrap();
            assert_eq!(ids, [1, 2]);
            assert_eq!(input.position(), (2 * BLOCK + 32) as u64);
        }
    }

    #[test]
    fn failed_buffer_growth_is_reported_as_out_of_memory() {
        let err = reserve(&mut Vec::new(), usize::MAX).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::OutOfMemory);
    }

    #[test]
    fn truncation_on_either_pass_preserves_complete_records() {
        struct Shrinking(Cursor<Vec<u8>>);
        impl Read for Shrinking {
            fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
                self.0.read(buf)
            }
        }
        impl Seek for Shrinking {
            fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
                self.0.get_mut().truncate(BLOCK + 63);
                self.0.seek(pos)
            }
        }

        let mut data = vec![0; BLOCK];
        data.extend(raw(1, 32));
        data.extend(raw(2, 32));
        let mut prefix = Cursor::new(&data[..data.len() - 1]);
        let mut first = Vec::new();
        scan(&mut prefix, data.len(), |s| first.push(s.into_owned())).unwrap();
        assert_eq!(first, [raw(1, 32)]);
        let len = data.len();
        let mut second = Vec::new();
        scan(&mut Shrinking(Cursor::new(data)), len, |s| {
            second.push(s.into_owned())
        })
        .unwrap();
        assert_eq!(second, first);
    }

    #[test]
    fn scan_index_roundtrips_matches_exact_visit_and_detects_corruption() -> io::Result<()> {
        let nonce = std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("bw-scanidx-{}-{nonce}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        let archive_path = dir.join("chunk.rpf");
        let empty_path = dir.join("audio.rpf");

        let mut data = vec![0u8; 2 * BLOCK + 128];
        data[..32].copy_from_slice(&raw(1, 32));
        let p_at = BLOCK + 16;
        data[p_at..p_at + PACKED.len()].copy_from_slice(PACKED);
        data[2 * BLOCK..2 * BLOCK + 32].copy_from_slice(&raw(2, 32));
        data[2 * BLOCK + 64..2 * BLOCK + 68].copy_from_slice(b"SGD5");
        std::fs::write(&archive_path, &data)?;
        std::fs::write(&empty_path, vec![0u8; BLOCK + 64])?;

        // Baseline direct visit
        let mut expected = Vec::new();
        visit(&archive_path, |b| {
            expected.push(b.into_owned());
            true
        })?;
        assert_eq!(expected.len(), 3);

        // First indexed pass (miss -> records entry)
        let mut idx = ScanIndex::default();
        let mut first_out = Vec::new();
        let (hit1, entry1) = visit_indexed(&archive_path, idx.get(&archive_path), |b| {
            first_out.push(b.into_owned());
            true
        })?;
        assert!(!hit1);
        assert_eq!(first_out, expected);
        idx.insert(&archive_path, entry1.unwrap());

        let (hit_empty1, empty_entry) = visit_indexed(&empty_path, idx.get(&empty_path), |_| true)?;
        assert!(!hit_empty1);
        assert!(empty_entry.as_ref().unwrap().is_empty_of_shaders());
        idx.insert(&empty_path, empty_entry.unwrap());

        idx.save(&dir);

        // Reload and verify cache hits produce 100% identical containers
        let loaded = ScanIndex::load(&dir);
        let mut second_out = Vec::new();
        let (hit2, entry2) = visit_indexed(&archive_path, loaded.get(&archive_path), |b| {
            second_out.push(b.into_owned());
            true
        })?;
        assert!(hit2);
        assert!(entry2.is_none());
        assert_eq!(second_out, expected);

        let (hit_empty2, _) = visit_indexed(&empty_path, loaded.get(&empty_path), |_| {
            panic!("empty archive should skip reads on index hit")
        })?;
        assert!(hit_empty2);

        // Corrupting one byte of the index file safely falls back to empty
        let idx_file = dir.join(INDEX_FILE);
        let mut raw_idx = std::fs::read(&idx_file)?;
        raw_idx[10] ^= 0xFF;
        std::fs::write(&idx_file, &raw_idx)?;
        let broken = ScanIndex::load(&dir);
        assert!(broken.get(&archive_path).is_none());

        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }
}
