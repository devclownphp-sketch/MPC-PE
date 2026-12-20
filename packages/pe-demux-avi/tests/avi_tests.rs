use pe_demux_avi::{detect_container, parse_avi_slice, parse_flac_slice, parse_wav_slice};
use pe_types::{MediaContainer, ReferenceTime};

#[test]
fn parses_avi_wav_and_flac_headers() {
    let mut avih_p = vec![0u8; 56];
    avih_p[0..4].copy_from_slice(&41_667u32.to_le_bytes());
    avih_p[16..20].copy_from_slice(&240u32.to_le_bytes());
    avih_p[24..28].copy_from_slice(&2u32.to_le_bytes());
    avih_p[32..36].copy_from_slice(&1920u32.to_le_bytes());
    avih_p[36..40].copy_from_slice(&1080u32.to_le_bytes());
    let mut hdrl = b"hdrl".to_vec();
    hdrl.extend_from_slice(b"avih");
    hdrl.extend_from_slice(&(avih_p.len() as u32).to_le_bytes());
    hdrl.extend_from_slice(&avih_p);
    let mut avi = b"RIFF".to_vec();
    avi.extend_from_slice(&((4 + 8 + hdrl.len()) as u32).to_le_bytes());
    avi.extend_from_slice(b"AVI ");
    avi.extend_from_slice(b"LIST");
    avi.extend_from_slice(&(hdrl.len() as u32).to_le_bytes());
    avi.extend_from_slice(&hdrl);

    assert_eq!(detect_container(&avi), MediaContainer::Avi);
    let a = parse_avi_slice(&avi).expect("parse avi");
    assert_eq!((a.width, a.height, a.streams), (1920, 1080, 2));
    assert_eq!(a.duration.unwrap().to_millis(), 10_000);

    let mut fmt_p = vec![0u8; 16];
    fmt_p[0..2].copy_from_slice(&1u16.to_le_bytes());
    fmt_p[2..4].copy_from_slice(&2u16.to_le_bytes());
    fmt_p[4..8].copy_from_slice(&48_000u32.to_le_bytes());
    fmt_p[8..12].copy_from_slice(&192_000u32.to_le_bytes());
    fmt_p[14..16].copy_from_slice(&16u16.to_le_bytes());
    let mut wav = b"RIFF".to_vec();
    wav.extend_from_slice(&40u32.to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&(fmt_p.len() as u32).to_le_bytes());
    wav.extend_from_slice(&fmt_p);
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&384_000u32.to_le_bytes());

    let w = parse_wav_slice(&wav).expect("parse wav");
    assert_eq!(
        (w.channels, w.sample_rate_hz, w.bits_per_sample),
        (2, 48_000, 16)
    );
    assert_eq!(w.duration, Some(ReferenceTime::from_millis(2000)));

    let mut flac = vec![0u8; 42];
    flac[0..4].copy_from_slice(b"fLaC");
    flac[4] = 0x80;
    flac[7] = 34;
    let sr: u32 = 96_000;
    flac[18] = (sr >> 12) as u8;
    flac[19] = (sr >> 4) as u8;
    flac[20] = ((sr & 0x0F) as u8) << 4 | (1 << 1) | 1;
    flac[21] = 7 << 4;
    let total_samples: u32 = 96_000 * 5;
    flac[22..26].copy_from_slice(&total_samples.to_be_bytes());
    let fl = parse_flac_slice(&flac).expect("parse flac");
    assert_eq!(
        (fl.sample_rate_hz, fl.channels, fl.bits_per_sample),
        (96_000, 2, 24)
    );
    assert_eq!(fl.duration, Some(ReferenceTime::from_millis(5000)));
}
