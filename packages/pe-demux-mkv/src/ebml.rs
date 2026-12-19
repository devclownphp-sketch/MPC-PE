#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EbmlHeader {
    pub id: u32,
    pub size: Option<u64>,
    pub header_len: usize,
}

pub fn read_element_id(data: &[u8]) -> Option<(u32, usize)> {
    let first = *data.first()?;
    if first == 0 {
        return None;
    }
    let width = first.leading_zeros() as usize + 1;
    if width > 4 || data.len() < width {
        return None;
    }
    let mut id = 0u32;
    for &b in &data[..width] {
        id = (id << 8) | b as u32;
    }
    Some((id, width))
}

pub fn read_element_size(data: &[u8]) -> Option<(Option<u64>, usize)> {
    let first = *data.first()?;
    if first == 0 {
        return None;
    }
    let width = first.leading_zeros() as usize + 1;
    if width > 8 || data.len() < width {
        return None;
    }
    let mask = 0xFFu8.checked_shr(width as u32).unwrap_or(0);
    let mut val = (first & mask) as u64;
    let mut all_ones = (first & mask) == mask;
    for &b in &data[1..width] {
        val = (val << 8) | b as u64;
        if b != 0xFF {
            all_ones = false;
        }
    }
    if all_ones {
        Some((None, width))
    } else {
        Some((Some(val), width))
    }
}

pub fn read_ebml_header(data: &[u8]) -> Option<EbmlHeader> {
    let (id, id_len) = read_element_id(data)?;
    let (size, sz_len) = read_element_size(&data[id_len..])?;
    Some(EbmlHeader {
        id,
        size,
        header_len: id_len + sz_len,
    })
}

pub fn read_uint(payload: &[u8]) -> Option<u64> {
    if payload.is_empty() || payload.len() > 8 {
        return None;
    }
    let mut val = 0u64;
    for &b in payload {
        val = (val << 8) | b as u64;
    }
    Some(val)
}

pub fn read_float(payload: &[u8]) -> Option<f64> {
    match payload.len() {
        4 => Some(f32::from_be_bytes([payload[0], payload[1], payload[2], payload[3]]) as f64),
        8 => Some(f64::from_be_bytes([
            payload[0], payload[1], payload[2], payload[3], payload[4], payload[5], payload[6],
            payload[7],
        ])),
        _ => None,
    }
}

pub fn read_utf8_trimmed(payload: &[u8]) -> String {
    let end = payload
        .iter()
        .position(|&b| b == 0)
        .unwrap_or(payload.len());
    String::from_utf8_lossy(&payload[..end]).into_owned()
}
