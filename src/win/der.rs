//! Đọc cấu trúc DER bên trong một chữ ký PKCS #7.

pub struct Item<'a> {
    pub tag: u8,
    pub body: &'a [u8],
}

pub const SEQUENCE: u8 = 0x30;
pub const OCTETS: u8 = 0x04;

/// Tách một phần tử ở đầu b, trả về nó và phần còn lại.
fn take(b: &[u8]) -> Option<(Item<'_>, &[u8])> {
    let (&tag, rest) = b.split_first()?;
    if tag & 0x1f == 0x1f {
        return None; // thẻ nhiều byte, không có trong các file S-ware đọc
    }
    let (&first, mut rest) = rest.split_first()?;
    let n = if first < 0x80 {
        first as usize
    } else {
        let count = (first & 0x7f) as usize; // 0 là độ dài không xác định, DER cấm dùng
        if count == 0 || count > 4 || count > rest.len() {
            return None;
        }
        let n = rest[..count].iter().fold(0usize, |n, b| n << 8 | *b as usize);
        rest = &rest[count..];
        n
    };
    (n <= rest.len()).then(|| (Item { tag, body: &rest[..n] }, &rest[n..]))
}

/// Các phần tử trong một SEQUENCE nằm ở đầu b.
pub fn sequence(b: &[u8]) -> Option<Vec<Item<'_>>> {
    let (outer, _) = take(b)?;
    if outer.tag == SEQUENCE { items(outer.body) } else { None }
}

pub fn items(mut b: &[u8]) -> Option<Vec<Item<'_>>> {
    let mut out = vec![];
    while !b.is_empty() {
        let (item, rest) = take(b)?;
        out.push(item);
        b = rest;
    }
    Some(out)
}

/// Nội dung được ký trong một file PKCS #7: phần nằm trong [0] của encapContentInfo.
pub fn signed_content(der: &[u8]) -> Option<&[u8]> {
    let outer = sequence(der)?; // ContentInfo: loại, rồi tới [0] bọc SignedData
    let parts = sequence(outer.get(1).filter(|_| outer.len() == 2)?.body)?;
    let info = parts.get(2).filter(|i| i.tag == SEQUENCE)?;
    let info = items(info.body)?;
    Some(info.get(1).filter(|_| info.len() == 2)?.body)
}

#[cfg(test)]
pub mod build {
    pub fn tlv(tag: u8, body: &[u8]) -> Vec<u8> {
        let mut out = vec![tag];
        if body.len() < 0x80 {
            out.push(body.len() as u8);
        } else {
            out.push(0x84);
            out.extend_from_slice(&(body.len() as u32).to_be_bytes());
        }
        out.extend_from_slice(body);
        out
    }
    pub fn seq(parts: &[&[u8]]) -> Vec<u8> {
        tlv(super::SEQUENCE, &parts.concat())
    }
    pub const OID: [u8; 4] = [6, 2, 42, 3];

    /// Bọc content như một file PKCS #7 thật.
    pub fn signed(content: &[u8]) -> Vec<u8> {
        let info = seq(&[&OID, &tlv(0xa0, content)]);
        let data = seq(&[&[2, 1, 1], &tlv(0x31, &[]), &info]);
        seq(&[&OID, &tlv(0xa0, &data)])
    }
}
