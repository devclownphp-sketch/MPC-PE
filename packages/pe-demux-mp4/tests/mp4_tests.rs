use pe_demux_mp4::{find_top_level_box, parse_mp4_slice};
use pe_types::{MediaContainer, ReferenceTime, TrackKind};

fn mp4_box(fourcc: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let sz = (8 + payload.len()) as u32;
    let mut out = Vec::with_capacity(sz as usize);
    out.extend_from_slice(&sz.to_be_bytes());
    out.extend_from_slice(fourcc);
    out.extend_from_slice(payload);
    out
}

#[test]
fn parses_ftyp_moov_tracks_and_co64_fast_start() {
    let ftyp = mp4_box(b"ftyp", b"isom\x00\x00\x02\x00isommp41");

    let mut mvhd_p = vec![0u8; 100];
    mvhd_p[12..16].copy_from_slice(&1000u32.to_be_bytes());
    mvhd_p[16..20].copy_from_slice(&60_000u32.to_be_bytes());
    let mvhd = mp4_box(b"mvhd", &mvhd_p);

    let mut tkhd_p = vec![0u8; 84];
    tkhd_p[12..16].copy_from_slice(&1u32.to_be_bytes());
    tkhd_p[76..80].copy_from_slice(&(3840u32 << 16).to_be_bytes());
    tkhd_p[80..84].copy_from_slice(&(2160u32 << 16).to_be_bytes());
    let tkhd = mp4_box(b"tkhd", &tkhd_p);

    let mut mdhd_p = vec![0u8; 24];
    mdhd_p[12..16].copy_from_slice(&1000u32.to_be_bytes());
    mdhd_p[16..20].copy_from_slice(&60_000u32.to_be_bytes());
    let packed_hin: u16 =
        (((b'h' - 0x60) as u16) << 10) | (((b'i' - 0x60) as u16) << 5) | ((b'n' - 0x60) as u16);
    mdhd_p[20..22].copy_from_slice(&packed_hin.to_be_bytes());
    let mdhd = mp4_box(b"mdhd", &mdhd_p);

    let mut hdlr_p = vec![0u8; 16];
    hdlr_p[8..12].copy_from_slice(b"vide");
    let hdlr = mp4_box(b"hdlr", &hdlr_p);

    let mut entry_p = vec![0u8; 32];
    entry_p[24..26].copy_from_slice(&3840u16.to_be_bytes());
    entry_p[26..28].copy_from_slice(&2160u16.to_be_bytes());
    let hvc1 = mp4_box(b"hvc1", &entry_p);
    let mut stsd_p = vec![0u8; 8];
    stsd_p[4..8].copy_from_slice(&1u32.to_be_bytes());
    stsd_p.extend_from_slice(&hvc1);
    let stsd = mp4_box(b"stsd", &stsd_p);

    let mut co64_p = vec![0u8; 16];
    co64_p[4..8].copy_from_slice(&1u32.to_be_bytes());
    co64_p[8..16].copy_from_slice(&120_000_000_000u64.to_be_bytes());
    let co64 = mp4_box(b"co64", &co64_p);

    let mut stbl_p = stsd;
    stbl_p.extend_from_slice(&co64);
    let minf = mp4_box(b"minf", &mp4_box(b"stbl", &stbl_p));
    let mut mdia_p = mdhd;
    mdia_p.extend_from_slice(&hdlr);
    mdia_p.extend_from_slice(&minf);
    let mut trak_p = tkhd;
    trak_p.extend_from_slice(&mp4_box(b"mdia", &mdia_p));
    let mut moov_p = mvhd;
    moov_p.extend_from_slice(&mp4_box(b"trak", &trak_p));
    let moov = mp4_box(b"moov", &moov_p);
    let mdat = mp4_box(b"mdat", &[0u8; 32]);

    let mut file = ftyp;
    file.extend_from_slice(&moov);
    file.extend_from_slice(&mdat);

    let parsed = parse_mp4_slice(&file).expect("parse mp4");
    assert_eq!(parsed.container, MediaContainer::Mp4);
    assert!(parsed.is_fast_start());
    assert_eq!(parsed.duration, Some(ReferenceTime::from_millis(60_000)));
    assert_eq!(parsed.tracks.len(), 1);
    let tr = &parsed.tracks[0];
    assert_eq!(tr.kind, TrackKind::Video);
    assert_eq!(tr.codec, "hvc1");
    assert_eq!(tr.language, "hin");
    assert_eq!((tr.width, tr.height), (Some(3840), Some(2160)));
    assert_eq!(tr.chunk_offsets, vec![120_000_000_000u64]);

    let (moov_pos, _) = find_top_level_box(&file, *b"moov").unwrap();
    assert_eq!(moov_pos as u64, parsed.moov_offset.unwrap());
    assert!(parse_mp4_slice(b"GARBAGE").is_none());
}
