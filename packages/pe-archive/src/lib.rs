#![forbid(unsafe_code)]

use std::io::{self, Read, Seek, SeekFrom};

use serde::{Deserialize, Serialize};

pub const MAX_ARCHIVE_ENTRIES: usize = 4096;
pub const MAX_ISO_RECURSION_DEPTH: usize = 16;
pub const MAX_ENTRY_NAME_BYTES: usize = 1024;
const ZIP_EOCD_SIG: u32 = 0x0605_4b50;
const ZIP64_EOCD_LOCATOR_SIG: u32 = 0x0706_4b50;
const ZIP64_EOCD_SIG: u32 = 0x0606_4b50;
const ZIP_CD_SIG: u32 = 0x0201_4b50;
const ZIP_LFH_SIG: u32 = 0x0403_4b50;
const RAR4_MAGIC: [u8; 7] = [0x52, 0x61, 0x72, 0x21, 0x1A, 0x07, 0x00];
const RAR5_MAGIC: [u8; 8] = [0x52, 0x61, 0x72, 0x21, 0x1A, 0x07, 0x01, 0x00];
const ISO_SECTOR_SIZE: u64 = 2048;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArchiveKind {
    Zip,
    Rar4,
    Rar5,
    Iso9660,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArchiveEntry {
    pub index: usize,
    pub name: String,
    pub data_offset: u64,
    pub byte_len: u64,
    pub stored_uncompressed: bool,
    pub is_media: bool,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArchiveIndex {
    pub kind: ArchiveKind,
    pub archive_size: u64,
    pub entries: Vec<ArchiveEntry>,
    pub playable_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArchiveError {
    Io(String),
    UnrecognizedFormat,
    CorruptHeader(String),
    OutOfBounds,
}

impl From<io::Error> for ArchiveError {
    fn from(e: io::Error) -> Self {
        Self::Io(e.to_string())
    }
}

pub fn is_media_extension(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    let Some((_, ext)) = lower.rsplit_once('.') else {
        return false;
    };
    matches!(
        ext,
        "mkv"
            | "mp4"
            | "m4v"
            | "mov"
            | "avi"
            | "webm"
            | "ts"
            | "m2ts"
            | "mts"
            | "vob"
            | "mpg"
            | "mpeg"
            | "flv"
            | "wmv"
            | "ogv"
            | "mxf"
            | "flac"
            | "mp3"
            | "wav"
            | "opus"
            | "ogg"
            | "m4a"
            | "aac"
            | "ac3"
            | "eac3"
            | "dts"
            | "alac"
    )
}

fn sanitize_entry_name(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len().min(MAX_ENTRY_NAME_BYTES));
    for ch in raw.chars() {
        if out.len() >= MAX_ENTRY_NAME_BYTES {
            break;
        }
        if ch.is_control() || ch == '\0' {
            continue;
        }
        if ch == '\\' {
            out.push('/');
        } else {
            out.push(ch);
        }
    }
    let cleaned_parts: Vec<&str> = out
        .split('/')
        .filter(|seg| !seg.is_empty() && *seg != "." && *seg != "..")
        .collect();
    if cleaned_parts.is_empty() {
        "unnamed.bin".to_string()
    } else {
        cleaned_parts.join("/")
    }
}

pub fn inspect_archive<R: Read + Seek>(reader: &mut R) -> Result<ArchiveIndex, ArchiveError> {
    let archive_size = reader.seek(SeekFrom::End(0))?;
    if archive_size < 16 {
        return Err(ArchiveError::UnrecognizedFormat);
    }

    reader.seek(SeekFrom::Start(0))?;
    let mut head = [0u8; 8];
    reader.read_exact(&mut head)?;

    if head == RAR5_MAGIC {
        return parse_rar5(reader, archive_size);
    }
    if head[..7] == RAR4_MAGIC {
        return parse_rar4(reader, archive_size);
    }

    if archive_size >= 32_768 + 64 {
        reader.seek(SeekFrom::Start(32_768))?;
        let mut pvd_head = [0u8; 6];
        if reader.read_exact(&mut pvd_head).is_ok() && pvd_head == [1, b'C', b'D', b'0', b'0', b'1']
        {
            return parse_iso9660(reader, archive_size);
        }
    }

    if let Ok(zip_idx) = parse_zip(reader, archive_size) {
        return Ok(zip_idx);
    }

    Err(ArchiveError::UnrecognizedFormat)
}

fn parse_zip<R: Read + Seek>(
    reader: &mut R,
    archive_size: u64,
) -> Result<ArchiveIndex, ArchiveError> {
    let scan_len = archive_size.min(65_557) as usize;
    let scan_start = archive_size - (scan_len as u64);
    reader.seek(SeekFrom::Start(scan_start))?;
    let mut tail = vec![0u8; scan_len];
    reader.read_exact(&mut tail)?;

    let mut eocd_rel = None;
    if tail.len() >= 22 {
        for pos in (0..=tail.len() - 22).rev() {
            if le_u32(&tail, pos) == ZIP_EOCD_SIG {
                eocd_rel = Some(pos);
                break;
            }
        }
    }
    let eocd_pos = eocd_rel.ok_or(ArchiveError::UnrecognizedFormat)?;
    let eocd_abs = scan_start + (eocd_pos as u64);

    let mut cd_entries = le_u16(&tail, eocd_pos + 10) as u64;
    let mut cd_size = le_u32(&tail, eocd_pos + 12) as u64;
    let mut cd_offset = le_u32(&tail, eocd_pos + 16) as u64;

    if (cd_offset == 0xFFFF_FFFF || cd_size == 0xFFFF_FFFF || cd_entries == 0xFFFF)
        && eocd_abs >= 20
    {
        reader.seek(SeekFrom::Start(eocd_abs - 20))?;
        let mut loc = [0u8; 20];
        if reader.read_exact(&mut loc).is_ok() && le_u32(&loc, 0) == ZIP64_EOCD_LOCATOR_SIG {
            let z64_off = le_u64(&loc, 8);
            if z64_off.checked_add(56).is_some_and(|e| e <= archive_size) {
                reader.seek(SeekFrom::Start(z64_off))?;
                let mut z64 = [0u8; 56];
                reader.read_exact(&mut z64)?;
                if le_u32(&z64, 0) == ZIP64_EOCD_SIG {
                    cd_entries = le_u64(&z64, 32);
                    cd_size = le_u64(&z64, 40);
                    cd_offset = le_u64(&z64, 48);
                }
            }
        }
    }

    if cd_offset
        .checked_add(cd_size)
        .is_none_or(|end| end > archive_size)
    {
        return Err(ArchiveError::CorruptHeader(
            "ZIP central directory exceeds file size".to_string(),
        ));
    }

    let capped_cd_size = cd_size.min(32 * 1024 * 1024) as usize;
    reader.seek(SeekFrom::Start(cd_offset))?;
    let mut cd_buf = vec![0u8; capped_cd_size];
    reader.read_exact(&mut cd_buf)?;

    let mut entries = Vec::new();
    let mut cur = 0usize;
    let max_entries = (cd_entries as usize).min(MAX_ARCHIVE_ENTRIES);

    while entries.len() < max_entries && cur + 46 <= cd_buf.len() {
        if le_u32(&cd_buf, cur) != ZIP_CD_SIG {
            break;
        }
        let method = le_u16(&cd_buf, cur + 10);
        let mut comp_size = le_u32(&cd_buf, cur + 20) as u64;
        let mut uncomp_size = le_u32(&cd_buf, cur + 24) as u64;
        let name_len = le_u16(&cd_buf, cur + 28) as usize;
        let extra_len = le_u16(&cd_buf, cur + 30) as usize;
        let comment_len = le_u16(&cd_buf, cur + 32) as usize;
        let mut lfh_offset = le_u32(&cd_buf, cur + 42) as u64;

        let name_start = cur + 46;
        let extra_start = name_start + name_len;
        let next = extra_start + extra_len + comment_len;
        if next > cd_buf.len() {
            break;
        }

        if uncomp_size == 0xFFFF_FFFF || comp_size == 0xFFFF_FFFF || lfh_offset == 0xFFFF_FFFF {
            let mut epos = extra_start;
            let eend = extra_start + extra_len;
            while epos + 4 <= eend {
                let tag = le_u16(&cd_buf, epos);
                let sz = le_u16(&cd_buf, epos + 2) as usize;
                let data_start = epos + 4;
                let data_end = data_start.saturating_add(sz).min(eend);
                if tag == 0x0001 {
                    let mut zpos = data_start;
                    if uncomp_size == 0xFFFF_FFFF && zpos + 8 <= data_end {
                        uncomp_size = le_u64(&cd_buf, zpos);
                        zpos += 8;
                    }
                    if comp_size == 0xFFFF_FFFF && zpos + 8 <= data_end {
                        comp_size = le_u64(&cd_buf, zpos);
                        zpos += 8;
                    }
                    if lfh_offset == 0xFFFF_FFFF && zpos + 8 <= data_end {
                        lfh_offset = le_u64(&cd_buf, zpos);
                    }
                    break;
                }
                epos = data_end;
            }
        }

        let raw_name = String::from_utf8_lossy(&cd_buf[name_start..extra_start]);
        cur = next;

        if raw_name.ends_with('/') {
            continue;
        }
        let name = sanitize_entry_name(&raw_name);
        let stored = method == 0;
        let is_media = is_media_extension(&name);

        let mut data_offset = 0u64;
        let mut valid_slice = false;
        if stored
            && lfh_offset
                .checked_add(30)
                .is_some_and(|e| e <= archive_size)
        {
            reader.seek(SeekFrom::Start(lfh_offset))?;
            let mut lfh = [0u8; 30];
            if reader.read_exact(&mut lfh).is_ok() && le_u32(&lfh, 0) == ZIP_LFH_SIG {
                let lfh_name_len = le_u16(&lfh, 26) as u64;
                let lfh_extra_len = le_u16(&lfh, 28) as u64;
                if let Some(off) = lfh_offset
                    .checked_add(30)
                    .and_then(|v| v.checked_add(lfh_name_len))
                    .and_then(|v| v.checked_add(lfh_extra_len))
                    && off
                        .checked_add(comp_size)
                        .is_some_and(|end| end <= archive_size)
                {
                    data_offset = off;
                    valid_slice = true;
                }
            }
        }

        let note = if !stored {
            format!("Compressed ZIP method {method}; store mode (0) streams directly")
        } else if !valid_slice {
            "Local header offset out of bounds".to_string()
        } else {
            "Direct zero-extraction ZIP stored slice".to_string()
        };

        entries.push(ArchiveEntry {
            index: entries.len(),
            name,
            data_offset,
            byte_len: if stored { comp_size } else { uncomp_size },
            stored_uncompressed: stored && valid_slice,
            is_media,
            note,
        });
    }

    let playable_count = entries
        .iter()
        .filter(|e| e.stored_uncompressed && e.is_media && e.byte_len > 0)
        .count();

    Ok(ArchiveIndex {
        kind: ArchiveKind::Zip,
        archive_size,
        entries,
        playable_count,
    })
}

fn parse_rar4<R: Read + Seek>(
    reader: &mut R,
    archive_size: u64,
) -> Result<ArchiveIndex, ArchiveError> {
    let mut pos: u64 = 7;
    let mut entries = Vec::new();

    while pos + 7 <= archive_size && entries.len() < MAX_ARCHIVE_ENTRIES {
        reader.seek(SeekFrom::Start(pos))?;
        let mut base = [0u8; 7];
        reader.read_exact(&mut base)?;
        let htype = base[2];
        let flags = le_u16(&base, 3);
        let hsize = le_u16(&base, 5) as u64;
        if hsize < 7 || pos.checked_add(hsize).is_none_or(|e| e > archive_size) {
            break;
        }

        let mut add_size = 0u64;
        if (flags & 0x8000) != 0 && hsize >= 11 {
            let mut sz_bytes = [0u8; 4];
            reader.read_exact(&mut sz_bytes)?;
            add_size = u32::from_le_bytes(sz_bytes) as u64;
        }

        if htype == 0x74 && hsize >= 32 {
            let mut fhdr = vec![0u8; (hsize - 7).min(4096) as usize];
            reader.seek(SeekFrom::Start(pos + 7))?;
            reader.read_exact(&mut fhdr)?;
            let mut pack_size = le_u32(&fhdr, 0) as u64;
            let method = fhdr[18];
            let name_len = le_u16(&fhdr, 19) as usize;
            let mut name_off = 25usize;
            if (flags & 0x0100) != 0 && fhdr.len() >= 33 {
                let high_pack = le_u32(&fhdr, 25) as u64;
                pack_size |= high_pack << 32;
                name_off = 33;
            }
            add_size = pack_size;
            let name_end = name_off.saturating_add(name_len).min(fhdr.len());
            let raw_name = String::from_utf8_lossy(&fhdr[name_off..name_end]);
            let name = sanitize_entry_name(&raw_name);
            let stored = method == 0x30;
            let data_offset = pos + hsize;
            let valid = data_offset
                .checked_add(pack_size)
                .is_some_and(|e| e <= archive_size);
            let is_media = is_media_extension(&name);
            entries.push(ArchiveEntry {
                index: entries.len(),
                name,
                data_offset: if valid { data_offset } else { 0 },
                byte_len: pack_size,
                stored_uncompressed: stored && valid,
                is_media,
                note: if stored && valid {
                    "Direct zero-extraction RAR4 stored slice".to_string()
                } else {
                    format!("Compressed RAR4 method 0x{method:02x}; store mode streams directly")
                },
            });
        } else if htype == 0x7B {
            break;
        }

        let Some(next) = pos.checked_add(hsize).and_then(|v| v.checked_add(add_size)) else {
            break;
        };
        if next <= pos {
            break;
        }
        pos = next;
    }

    let playable_count = entries
        .iter()
        .filter(|e| e.stored_uncompressed && e.is_media && e.byte_len > 0)
        .count();

    Ok(ArchiveIndex {
        kind: ArchiveKind::Rar4,
        archive_size,
        entries,
        playable_count,
    })
}

fn read_rar5_vint(buf: &[u8], cursor: &mut usize) -> Option<u64> {
    let mut value = 0u64;
    let mut shift = 0u32;
    for _ in 0..10 {
        let b = *buf.get(*cursor)?;
        *cursor += 1;
        value |= ((b & 0x7F) as u64) << shift;
        if (b & 0x80) == 0 {
            return Some(value);
        }
        shift += 7;
        if shift >= 64 {
            return None;
        }
    }
    None
}

fn parse_rar5<R: Read + Seek>(
    reader: &mut R,
    archive_size: u64,
) -> Result<ArchiveIndex, ArchiveError> {
    let mut pos: u64 = 8;
    let mut entries = Vec::new();

    while pos + 8 <= archive_size && entries.len() < MAX_ARCHIVE_ENTRIES {
        reader.seek(SeekFrom::Start(pos))?;
        let mut prefix = [0u8; 16];
        let got = reader.read(&mut prefix)?;
        if got < 7 {
            break;
        }
        let mut c = 4usize;
        let Some(hdr_size) = read_rar5_vint(&prefix[..got], &mut c) else {
            break;
        };
        let hdr_body_start = pos + (c as u64);
        let Some(data_start) = hdr_body_start.checked_add(hdr_size) else {
            break;
        };
        if data_start > archive_size || hdr_size == 0 || hdr_size > 1024 * 1024 {
            break;
        }
        reader.seek(SeekFrom::Start(hdr_body_start))?;
        let mut body = vec![0u8; hdr_size as usize];
        reader.read_exact(&mut body)?;

        let mut bc = 0usize;
        let Some(htype) = read_rar5_vint(&body, &mut bc) else {
            break;
        };
        let Some(hflags) = read_rar5_vint(&body, &mut bc) else {
            break;
        };
        let _extra_size = if (hflags & 0x0001) != 0 {
            read_rar5_vint(&body, &mut bc).unwrap_or(0)
        } else {
            0
        };
        let data_size = if (hflags & 0x0002) != 0 {
            read_rar5_vint(&body, &mut bc).unwrap_or(0)
        } else {
            0
        };

        if htype == 2 {
            let Some(file_flags) = read_rar5_vint(&body, &mut bc) else {
                break;
            };
            let _unpacked_size = read_rar5_vint(&body, &mut bc).unwrap_or(0);
            let _attrs = read_rar5_vint(&body, &mut bc).unwrap_or(0);
            if (file_flags & 0x0002) != 0 {
                bc = bc.saturating_add(4);
            }
            if (file_flags & 0x0004) != 0 {
                bc = bc.saturating_add(4);
            }
            let comp_info = read_rar5_vint(&body, &mut bc).unwrap_or(0);
            let _host_os = read_rar5_vint(&body, &mut bc).unwrap_or(0);
            let name_len = read_rar5_vint(&body, &mut bc).unwrap_or(0) as usize;
            let is_dir = (file_flags & 0x0001) != 0;
            let comp_method = (comp_info >> 7) & 0x07;
            if !is_dir && bc + name_len <= body.len() {
                let raw_name = String::from_utf8_lossy(&body[bc..bc + name_len]);
                let name = sanitize_entry_name(&raw_name);
                let stored = comp_method == 0;
                let valid = data_start
                    .checked_add(data_size)
                    .is_some_and(|e| e <= archive_size);
                let is_media = is_media_extension(&name);
                entries.push(ArchiveEntry {
                    index: entries.len(),
                    name,
                    data_offset: if valid { data_start } else { 0 },
                    byte_len: data_size,
                    stored_uncompressed: stored && valid,
                    is_media,
                    note: if stored && valid {
                        "Direct zero-extraction RAR5 stored slice".to_string()
                    } else {
                        format!(
                            "Compressed RAR5 method {comp_method}; store mode (0) streams directly"
                        )
                    },
                });
            }
        } else if htype == 5 {
            break;
        }

        let Some(next) = data_start.checked_add(data_size) else {
            break;
        };
        if next <= pos {
            break;
        }
        pos = next;
    }

    let playable_count = entries
        .iter()
        .filter(|e| e.stored_uncompressed && e.is_media && e.byte_len > 0)
        .count();

    Ok(ArchiveIndex {
        kind: ArchiveKind::Rar5,
        archive_size,
        entries,
        playable_count,
    })
}

fn parse_iso9660<R: Read + Seek>(
    reader: &mut R,
    archive_size: u64,
) -> Result<ArchiveIndex, ArchiveError> {
    reader.seek(SeekFrom::Start(16 * ISO_SECTOR_SIZE))?;
    let mut pvd = [0u8; 2048];
    reader.read_exact(&mut pvd)?;
    if pvd[0] != 1 || &pvd[1..6] != b"CD001" {
        return Err(ArchiveError::UnrecognizedFormat);
    }

    let root_rec = &pvd[156..190];
    let root_lba = le_u32(root_rec, 2) as u64;
    let root_len = le_u32(root_rec, 10) as u64;

    let mut entries = Vec::new();
    walk_iso_dir(
        reader,
        archive_size,
        root_lba,
        root_len,
        "",
        0,
        &mut entries,
    )?;

    let playable_count = entries
        .iter()
        .filter(|e| e.stored_uncompressed && e.is_media && e.byte_len > 0)
        .count();

    Ok(ArchiveIndex {
        kind: ArchiveKind::Iso9660,
        archive_size,
        entries,
        playable_count,
    })
}

fn walk_iso_dir<R: Read + Seek>(
    reader: &mut R,
    archive_size: u64,
    lba: u64,
    dir_len: u64,
    prefix: &str,
    depth: usize,
    entries: &mut Vec<ArchiveEntry>,
) -> Result<(), ArchiveError> {
    if depth >= MAX_ISO_RECURSION_DEPTH || entries.len() >= MAX_ARCHIVE_ENTRIES || dir_len == 0 {
        return Ok(());
    }
    let dir_off = lba
        .checked_mul(ISO_SECTOR_SIZE)
        .ok_or(ArchiveError::OutOfBounds)?;
    let capped_len = dir_len.min(4 * 1024 * 1024);
    if dir_off
        .checked_add(capped_len)
        .is_none_or(|e| e > archive_size)
    {
        return Ok(());
    }
    reader.seek(SeekFrom::Start(dir_off))?;
    let mut buf = vec![0u8; capped_len as usize];
    reader.read_exact(&mut buf)?;

    let mut pos = 0usize;
    while pos < buf.len() && entries.len() < MAX_ARCHIVE_ENTRIES {
        let rec_len = buf[pos] as usize;
        if rec_len == 0 {
            let next_sector = ((pos / 2048) + 1) * 2048;
            if next_sector >= buf.len() {
                break;
            }
            pos = next_sector;
            continue;
        }
        if rec_len < 34 || pos + rec_len > buf.len() {
            break;
        }
        let rec = &buf[pos..pos + rec_len];
        pos += rec_len;

        let ext_lba = le_u32(rec, 2) as u64;
        let data_len = le_u32(rec, 10) as u64;
        let flags = rec[25];
        let id_len = rec[32] as usize;
        if 33 + id_len > rec.len() || id_len == 0 {
            continue;
        }
        let raw_id = &rec[33..33 + id_len];
        if id_len == 1 && (raw_id[0] == 0x00 || raw_id[0] == 0x01) {
            continue;
        }
        let mut id_str = String::from_utf8_lossy(raw_id).to_string();
        if let Some(semi) = id_str.find(';') {
            id_str.truncate(semi);
        }
        if id_str.ends_with('.') {
            id_str.pop();
        }
        let full_raw = if prefix.is_empty() {
            id_str
        } else {
            format!("{prefix}/{id_str}")
        };
        let clean = sanitize_entry_name(&full_raw);

        if (flags & 0x02) != 0 {
            walk_iso_dir(
                reader,
                archive_size,
                ext_lba,
                data_len,
                &clean,
                depth + 1,
                entries,
            )?;
        } else {
            let data_offset = ext_lba.saturating_mul(ISO_SECTOR_SIZE);
            let valid = data_offset
                .checked_add(data_len)
                .is_some_and(|e| e <= archive_size);
            let is_media = is_media_extension(&clean);
            entries.push(ArchiveEntry {
                index: entries.len(),
                name: clean,
                data_offset: if valid { data_offset } else { 0 },
                byte_len: data_len,
                stored_uncompressed: valid,
                is_media,
                note: if valid {
                    "Direct zero-extraction ISO-9660 sector slice".to_string()
                } else {
                    "ISO extent out of bounds".to_string()
                },
            });
        }
    }
    Ok(())
}

pub struct ArchiveSliceReader<R: Read + Seek> {
    inner: R,
    base_offset: u64,
    byte_len: u64,
    pos: u64,
}

impl<R: Read + Seek> ArchiveSliceReader<R> {
    pub fn new(mut inner: R, base_offset: u64, byte_len: u64) -> io::Result<Self> {
        let total = inner.seek(SeekFrom::End(0))?;
        let end = base_offset
            .checked_add(byte_len)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "slice overflow"))?;
        if end > total {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "archive slice exceeds file size",
            ));
        }
        inner.seek(SeekFrom::Start(base_offset))?;
        Ok(Self {
            inner,
            base_offset,
            byte_len,
            pos: 0,
        })
    }

    pub fn len(&self) -> u64 {
        self.byte_len
    }

    pub fn is_empty(&self) -> bool {
        self.byte_len == 0
    }
}

impl<R: Read + Seek> Read for ArchiveSliceReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.pos >= self.byte_len {
            return Ok(0);
        }
        let rem = (self.byte_len - self.pos) as usize;
        let max_n = buf.len().min(rem);
        let got = self.inner.read(&mut buf[..max_n])?;
        self.pos = self.pos.saturating_add(got as u64);
        Ok(got)
    }
}

impl<R: Read + Seek> Seek for ArchiveSliceReader<R> {
    fn seek(&mut self, style: SeekFrom) -> io::Result<u64> {
        let next_i128 = match style {
            SeekFrom::Start(v) => v as i128,
            SeekFrom::Current(d) => (self.pos as i128) + (d as i128),
            SeekFrom::End(d) => (self.byte_len as i128) + (d as i128),
        };
        if next_i128 < 0 || next_i128 > (self.byte_len as i128) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "seek out of archive slice bounds",
            ));
        }
        let next = next_i128 as u64;
        self.inner.seek(SeekFrom::Start(self.base_offset + next))?;
        self.pos = next;
        Ok(self.pos)
    }
}

fn le_u16(b: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([b[off], b[off + 1]])
}

fn le_u32(b: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
}

fn le_u64(b: &[u8], off: usize) -> u64 {
    u64::from_le_bytes([
        b[off],
        b[off + 1],
        b[off + 2],
        b[off + 3],
        b[off + 4],
        b[off + 5],
        b[off + 6],
        b[off + 7],
    ])
}
