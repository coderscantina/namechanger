//! A baseline grayscale JPEG with an EXIF APP1 segment. Every 8x8 block is flat mid gray, so the
//! scan is two zero bits per block and any decoder reads it.

/// The EXIF tags the fixtures write. Rationals are (numerator, denominator).
pub struct Exif<'a> {
    /// `YYYY:MM:DD HH:MM:SS`, local time of the camera.
    pub taken: &'a str,
    /// `+02:00`, written as OffsetTimeOriginal when set.
    pub offset: Option<&'a str>,
    pub make: &'a str,
    pub model: &'a str,
    pub lens: &'a str,
    pub iso: u16,
    pub aperture: (u32, u32),
    pub shutter: (u32, u32),
    pub focal_length: (u32, u32),
}

pub fn jpeg(width: u16, height: u16, exif: Option<&Exif>) -> Vec<u8> {
    let mut out = vec![0xFF, 0xD8];
    if let Some(exif) = exif {
        let tiff = tiff(exif, width, height);
        segment(&mut out, 0xE1, &[b"Exif\0\0".as_slice(), &tiff].concat());
    }
    // Quantization table 0, all ones.
    segment(&mut out, 0xDB, &[[0u8].as_slice(), &[1; 64]].concat());
    let [h1, h0] = height.to_be_bytes();
    let [w1, w0] = width.to_be_bytes();
    segment(&mut out, 0xC0, &[8, h1, h0, w1, w0, 1, 1, 0x11, 0]);
    // One Huffman code of length 1 in each table: DC category 0 and AC end of block.
    let table = |class: u8| [[class].as_slice(), &[1], &[0; 15], &[0]].concat();
    segment(&mut out, 0xC4, &table(0x00));
    segment(&mut out, 0xC4, &table(0x10));
    segment(&mut out, 0xDA, &[1, 1, 0x00, 0, 63, 0]);
    let blocks = usize::from(width.div_ceil(8)) * usize::from(height.div_ceil(8));
    let bits = blocks * 2;
    out.extend(std::iter::repeat_n(0u8, bits / 8));
    if bits % 8 != 0 {
        // The rest of the last byte is padded with one bits.
        out.push(0xFF >> (bits % 8));
    }
    out.extend([0xFF, 0xD9]);
    out
}

fn segment(out: &mut Vec<u8>, marker: u8, body: &[u8]) {
    let length = u16::try_from(body.len() + 2).expect("segments stay below 64 KiB");
    out.extend([0xFF, marker]);
    out.extend(length.to_be_bytes());
    out.extend(body);
}

enum Tag<'a> {
    Ascii(&'a str),
    Short(u16),
    Long(u32),
    Rational((u32, u32)),
}

/// A big-endian TIFF structure: IFD0 with the camera, pointing at the EXIF IFD with the shot.
fn tiff(exif: &Exif, width: u16, height: u16) -> Vec<u8> {
    let ifd0_len = |entries: usize| 2 + entries * 12 + 4;
    let mut ifd0 = vec![
        (0x010F, Tag::Ascii(exif.make)),
        (0x0110, Tag::Ascii(exif.model)),
        (0x0132, Tag::Ascii(exif.taken)),
    ];
    let mut shot = vec![
        (0x829A, Tag::Rational(exif.shutter)),
        (0x829D, Tag::Rational(exif.aperture)),
        (0x8827, Tag::Short(exif.iso)),
        (0x9003, Tag::Ascii(exif.taken)),
        (0x9004, Tag::Ascii(exif.taken)),
    ];
    if let Some(offset) = exif.offset {
        shot.push((0x9011, Tag::Ascii(offset)));
    }
    shot.extend([
        (0x920A, Tag::Rational(exif.focal_length)),
        (0xA002, Tag::Long(width.into())),
        (0xA003, Tag::Long(height.into())),
        (0xA434, Tag::Ascii(exif.lens)),
    ]);
    // IFD0 gets one more entry, the pointer, so its data size is known before the pointer value.
    let ifd0_data = ifd(&ifd0, 8 + ifd0_len(ifd0.len() + 1) as u32).1.len();
    let exif_offset = (8 + ifd0_len(ifd0.len() + 1) + ifd0_data) as u32;
    ifd0.push((0x8769, Tag::Long(exif_offset)));
    let mut out = b"MM\0\x2A\0\0\0\x08".to_vec();
    let (entries, data) = ifd(&ifd0, 8);
    out.extend(entries);
    out.extend(data);
    let (entries, data) = ifd(&shot, exif_offset);
    out.extend(entries);
    out.extend(data);
    out
}

/// The entries of one IFD at `offset` and the data area that follows them.
fn ifd(tags: &[(u16, Tag)], offset: u32) -> (Vec<u8>, Vec<u8>) {
    let data_start = offset + 2 + tags.len() as u32 * 12 + 4;
    let mut entries = (tags.len() as u16).to_be_bytes().to_vec();
    let mut data = Vec::new();
    for (id, tag) in tags {
        let (kind, count, bytes) = match tag {
            Tag::Ascii(text) => (2u16, text.len() + 1, [text.as_bytes(), &[0]].concat()),
            Tag::Short(value) => (3, 1, value.to_be_bytes().to_vec()),
            Tag::Long(value) => (4, 1, value.to_be_bytes().to_vec()),
            Tag::Rational((n, d)) => (5, 1, [n.to_be_bytes(), d.to_be_bytes()].concat()),
        };
        entries.extend(id.to_be_bytes());
        entries.extend(kind.to_be_bytes());
        entries.extend((count as u32).to_be_bytes());
        if bytes.len() <= 4 {
            let mut inline = bytes;
            inline.resize(4, 0);
            entries.extend(inline);
        } else {
            entries.extend((data_start + data.len() as u32).to_be_bytes());
            data.extend(bytes);
            if data.len() % 2 == 1 {
                data.push(0);
            }
        }
    }
    entries.extend(0u32.to_be_bytes());
    (entries, data)
}
