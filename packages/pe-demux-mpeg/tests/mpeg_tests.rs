use pe_demux_mpeg::{M2TS_PACKET_LEN, TS_PACKET_LEN, parse_mpeg_ts_slice};
use pe_types::TrackKind;

fn make_ts_pkt(pid: u16, section: &[u8]) -> [u8; TS_PACKET_LEN] {
    let mut pkt = [0xFFu8; TS_PACKET_LEN];
    pkt[0] = 0x47;
    pkt[1] = 0x40 | ((pid >> 8) as u8 & 0x1F);
    pkt[2] = (pid & 0xFF) as u8;
    pkt[3] = 0x10;
    pkt[4] = 0x00;
    pkt[5..5 + section.len()].copy_from_slice(section);
    pkt
}

#[test]
fn parses_pat_and_pmt_in_188_and_192_byte_streams() {
    let mut pat = vec![0x00, 0xB0, 13, 0x00, 0x01, 0xC1, 0x00, 0x00];
    pat.extend_from_slice(&[0x00, 0x01, 0xE1, 0x00]);
    pat.extend_from_slice(&[0, 0, 0, 0]);

    let mut pmt = vec![
        0x02, 0xB0, 23, 0x00, 0x01, 0xC1, 0x00, 0x00, 0xE1, 0x01, 0xF0, 0x00,
    ];
    pmt.extend_from_slice(&[0x24, 0xE1, 0x01, 0xF0, 0x00]);
    pmt.extend_from_slice(&[0x87, 0xE1, 0x02, 0xF0, 0x00]);
    pmt.extend_from_slice(&[0, 0, 0, 0]);

    let p0 = make_ts_pkt(0x0000, &pat);
    let p1 = make_ts_pkt(0x0100, &pmt);
    let p2 = make_ts_pkt(0x0101, &[]);

    let mut ts = Vec::new();
    ts.extend_from_slice(&p0);
    ts.extend_from_slice(&p1);
    ts.extend_from_slice(&p2);

    let s188 = parse_mpeg_ts_slice(&ts).expect("parse 188");
    assert_eq!(s188.packet_size, TS_PACKET_LEN);
    assert_eq!(s188.pmt_pid, Some(0x0100));
    assert_eq!(s188.streams.len(), 2);
    assert_eq!(s188.streams[0].kind, TrackKind::Video);
    assert_eq!(s188.streams[0].codec_name, "H.265/HEVC");
    assert_eq!(s188.streams[1].kind, TrackKind::Audio);
    assert_eq!(s188.streams[1].codec_name, "E-AC-3");

    let mut m2ts = Vec::new();
    for pkt in [p0, p1, p2] {
        m2ts.extend_from_slice(&[0, 0, 0, 0]);
        m2ts.extend_from_slice(&pkt);
    }
    let s192 = parse_mpeg_ts_slice(&m2ts).expect("parse 192");
    assert_eq!(s192.packet_size, M2TS_PACKET_LEN);
    assert_eq!(s192.streams.len(), 2);
    assert!(parse_mpeg_ts_slice(b"not mpeg ts").is_none());
}
