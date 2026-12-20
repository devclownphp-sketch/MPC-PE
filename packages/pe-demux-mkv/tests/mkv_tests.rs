use pe_demux_mkv::parse_mkv_slice;
use pe_types::{MediaContainer, ReferenceTime, TrackKind};

fn encode_vint_size(len: usize) -> Vec<u8> {
    if len < 0x7F {
        vec![0x80 | len as u8]
    } else if len < 0x3FFF {
        vec![0x40 | ((len >> 8) as u8), (len & 0xFF) as u8]
    } else {
        panic!("test element too large");
    }
}

fn elem(id: &[u8], payload: &[u8]) -> Vec<u8> {
    let mut v = Vec::new();
    v.extend_from_slice(id);
    v.extend_from_slice(&encode_vint_size(payload.len()));
    v.extend_from_slice(payload);
    v
}

#[test]
fn parses_ebml_info_tracks_and_cues_with_seek_lookup() {
    let ebml = elem(&[0x1A, 0x45, 0xDF, 0xA3], &elem(&[0x42, 0x82], b"matroska"));

    let mut info_body = Vec::new();
    info_body.extend_from_slice(&elem(&[0x2A, 0xD7, 0xB1], &1_000_000u32.to_be_bytes()));
    info_body.extend_from_slice(&elem(&[0x44, 0x89], &120_000.0f64.to_be_bytes()));
    info_body.extend_from_slice(&elem(&[0x7B, 0xA9], b"MPC-PE Pink Demo"));
    let info = elem(&[0x15, 0x49, 0xA9, 0x66], &info_body);

    let mut v_sub = Vec::new();
    v_sub.extend_from_slice(&elem(&[0xB0], &3840u16.to_be_bytes()));
    v_sub.extend_from_slice(&elem(&[0xBA], &2160u16.to_be_bytes()));
    let mut v_trk = Vec::new();
    v_trk.extend_from_slice(&elem(&[0xD7], &[1]));
    v_trk.extend_from_slice(&elem(&[0x83], &[1]));
    v_trk.extend_from_slice(&elem(&[0x86], b"V_MPEGH/ISO/HEVC"));
    v_trk.extend_from_slice(&elem(&[0x22, 0xB5, 0x9C], b"eng"));
    v_trk.extend_from_slice(&elem(&[0xE0], &v_sub));

    let mut a_sub = Vec::new();
    a_sub.extend_from_slice(&elem(&[0xB5], &48_000.0f32.to_be_bytes()));
    a_sub.extend_from_slice(&elem(&[0x9F], &[6]));
    let mut a_trk = Vec::new();
    a_trk.extend_from_slice(&elem(&[0xD7], &[2]));
    a_trk.extend_from_slice(&elem(&[0x83], &[2]));
    a_trk.extend_from_slice(&elem(&[0x86], b"A_EAC3"));
    a_trk.extend_from_slice(&elem(&[0x53, 0x6E], b"Hindi 5.1"));
    a_trk.extend_from_slice(&elem(&[0xE1], &a_sub));

    let mut tracks_body = Vec::new();
    tracks_body.extend_from_slice(&elem(&[0xAE], &v_trk));
    tracks_body.extend_from_slice(&elem(&[0xAE], &a_trk));
    let tracks = elem(&[0x16, 0x54, 0xAE, 0x6B], &tracks_body);

    let mut c1_pos = Vec::new();
    c1_pos.extend_from_slice(&elem(&[0xF7], &[1]));
    c1_pos.extend_from_slice(&elem(&[0xF1], &1024u32.to_be_bytes()));
    let mut c1 = Vec::new();
    c1.extend_from_slice(&elem(&[0xB3], &0u32.to_be_bytes()));
    c1.extend_from_slice(&elem(&[0xB7], &c1_pos));

    let mut c2_pos = Vec::new();
    c2_pos.extend_from_slice(&elem(&[0xF7], &[1]));
    c2_pos.extend_from_slice(&elem(&[0xF1], &4096u32.to_be_bytes()));
    let mut c2 = Vec::new();
    c2.extend_from_slice(&elem(&[0xB3], &30_000u32.to_be_bytes()));
    c2.extend_from_slice(&elem(&[0xB7], &c2_pos));

    let mut cues_body = Vec::new();
    cues_body.extend_from_slice(&elem(&[0xBB], &c1));
    cues_body.extend_from_slice(&elem(&[0xBB], &c2));
    let cues = elem(&[0x1C, 0x53, 0xBB, 0x6B], &cues_body);

    let mut seg_body = Vec::new();
    seg_body.extend_from_slice(&info);
    seg_body.extend_from_slice(&tracks);
    seg_body.extend_from_slice(&cues);
    let seg = elem(&[0x18, 0x53, 0x80, 0x67], &seg_body);

    let mut file = ebml;
    file.extend_from_slice(&seg);

    let parsed = parse_mkv_slice(&file).expect("parse mkv");
    assert_eq!(parsed.container, MediaContainer::Matroska);
    assert_eq!(parsed.title.as_deref(), Some("MPC-PE Pink Demo"));
    assert_eq!(parsed.duration, Some(ReferenceTime::from_millis(120_000)));
    assert_eq!(parsed.tracks.len(), 2);
    assert_eq!(parsed.tracks[0].kind, TrackKind::Video);
    assert_eq!(parsed.tracks[0].width, Some(3840));
    assert_eq!(parsed.tracks[0].height, Some(2160));
    assert_eq!(parsed.tracks[1].kind, TrackKind::Audio);
    assert_eq!(parsed.tracks[1].name, "Hindi 5.1");
    assert_eq!(parsed.tracks[1].channels, Some(6));
    assert_eq!(parsed.cues.len(), 2);

    let cue_hit = parsed
        .find_cue_at(ReferenceTime::from_millis(45_000), Some(1))
        .expect("cue");
    assert_eq!(cue_hit.time, ReferenceTime::from_millis(30_000));
    assert_eq!(
        cue_hit.cluster_offset_abs,
        parsed.segment_data_offset + 4096
    );
}

#[test]
fn rejects_non_ebml_bytes_without_panicking() {
    assert!(parse_mkv_slice(b"").is_none());
    assert!(parse_mkv_slice(b"RIFF\x00\x00\x00\x00AVI ").is_none());
}
