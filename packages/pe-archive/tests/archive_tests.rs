use std::io::{Cursor, Read, Seek, SeekFrom};

use pe_archive::{ArchiveKind, ArchiveSliceReader, inspect_archive};

fn build_stored_zip(name: &str, payload: &[u8], method: u16) -> Vec<u8> {
    let mut out = Vec::new();
    let name_bytes = name.as_bytes();
    let lfh_off = out.len() as u32;

    out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
    out.extend_from_slice(&20u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&method.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(name_bytes);
    out.extend_from_slice(payload);

    let cd_off = out.len() as u32;
    out.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
    out.extend_from_slice(&20u16.to_le_bytes());
    out.extend_from_slice(&20u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&method.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&lfh_off.to_le_bytes());
    out.extend_from_slice(name_bytes);

    let cd_size = (out.len() as u32) - cd_off;
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_off.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

fn build_stored_rar4(name: &str, payload: &[u8]) -> Vec<u8> {
    let mut out = vec![0x52, 0x61, 0x72, 0x21, 0x1A, 0x07, 0x00];
    let name_bytes = name.as_bytes();
    let hsize = (32 + name_bytes.len()) as u16;
    out.extend_from_slice(&0u16.to_le_bytes());
    out.push(0x74);
    out.extend_from_slice(&0x8000u16.to_le_bytes());
    out.extend_from_slice(&hsize.to_le_bytes());
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.push(2);
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.push(29);
    out.push(0x30);
    out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(name_bytes);
    out.extend_from_slice(payload);
    out
}

fn build_minimal_iso(filename: &str, payload: &[u8]) -> Vec<u8> {
    let mut img = vec![0u8; 20 * 2048];
    let pvd = &mut img[16 * 2048..17 * 2048];
    pvd[0] = 1;
    pvd[1..6].copy_from_slice(b"CD001");
    pvd[6] = 1;
    pvd[156] = 34;
    pvd[158..162].copy_from_slice(&18u32.to_le_bytes());
    pvd[166..170].copy_from_slice(&2048u32.to_le_bytes());
    pvd[181] = 0x02;
    pvd[188] = 1;

    let name_bytes = filename.as_bytes();
    let rec_len = 33 + name_bytes.len() + usize::from(name_bytes.len().is_multiple_of(2));
    let dir = &mut img[18 * 2048..19 * 2048];
    dir[0] = rec_len as u8;
    dir[2..6].copy_from_slice(&19u32.to_le_bytes());
    dir[10..14].copy_from_slice(&(payload.len() as u32).to_le_bytes());
    dir[25] = 0x00;
    dir[32] = name_bytes.len() as u8;
    dir[33..33 + name_bytes.len()].copy_from_slice(name_bytes);

    img[19 * 2048..19 * 2048 + payload.len()].copy_from_slice(payload);
    img
}

#[test]
fn stored_zip_and_compressed_zip_detected_cleanly() {
    let mkv_magic = b"\x1A\x45\xDF\xA3MPC-PE-ZERO-EXTRACT-ZIP";
    let zip_bytes = build_stored_zip("Season1/Episode01.mkv", mkv_magic, 0);
    let mut cur = Cursor::new(zip_bytes.clone());
    let idx = inspect_archive(&mut cur).unwrap();
    assert_eq!(idx.kind, ArchiveKind::Zip);
    assert_eq!(idx.playable_count, 1);
    let entry = &idx.entries[0];
    assert!(entry.stored_uncompressed && entry.is_media);

    let mut slice_reader =
        ArchiveSliceReader::new(Cursor::new(zip_bytes), entry.data_offset, entry.byte_len).unwrap();
    slice_reader.seek(SeekFrom::Start(4)).unwrap();
    let mut out = Vec::new();
    slice_reader.read_to_end(&mut out).unwrap();
    assert_eq!(&out, b"MPC-PE-ZERO-EXTRACT-ZIP");

    let deflate_zip = build_stored_zip("Compressed.mkv", mkv_magic, 8);
    let idx2 = inspect_archive(&mut Cursor::new(deflate_zip)).unwrap();
    assert_eq!(idx2.playable_count, 0);
    assert!(!idx2.entries[0].stored_uncompressed);
}

#[test]
fn stored_rar4_and_iso9660_stream_directly() {
    let payload = b"\x00\x00\x00\x18ftypmp42MPC-PE-RAR";
    let rar = build_stored_rar4("Movies/Clip.mp4", payload);
    let idx = inspect_archive(&mut Cursor::new(rar.clone())).unwrap();
    assert_eq!(idx.kind, ArchiveKind::Rar4);
    assert_eq!(idx.playable_count, 1);
    let mut sr = ArchiveSliceReader::new(
        Cursor::new(rar),
        idx.entries[0].data_offset,
        idx.entries[0].byte_len,
    )
    .unwrap();
    let mut got = Vec::new();
    sr.read_to_end(&mut got).unwrap();
    assert_eq!(got, payload);

    let iso_payload = b"MPC-PE-ISO-BDMV-STREAM-TEST";
    let iso = build_minimal_iso("MOVIE.M2TS;1", iso_payload);
    let iso_idx = inspect_archive(&mut Cursor::new(iso.clone())).unwrap();
    assert_eq!(iso_idx.kind, ArchiveKind::Iso9660);
    assert_eq!(iso_idx.playable_count, 1);
    assert_eq!(iso_idx.entries[0].name, "MOVIE.M2TS");
    let mut isr = ArchiveSliceReader::new(
        Cursor::new(iso),
        iso_idx.entries[0].data_offset,
        iso_idx.entries[0].byte_len,
    )
    .unwrap();
    let mut got_iso = Vec::new();
    isr.read_to_end(&mut got_iso).unwrap();
    assert_eq!(got_iso, iso_payload);
}
