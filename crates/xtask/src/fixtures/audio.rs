//! Tiny valid MP3 and FLAC files: silent audio behind real tags.

/// Tag values. `track` and `disc` are written as `n/total`.
pub struct Tags<'a> {
    pub title: &'a str,
    pub artist: &'a str,
    pub album_artist: &'a str,
    pub album: &'a str,
    pub track: (u32, u32),
    pub disc: (u32, u32),
    pub year: u32,
    pub genre: &'a str,
}

/// An ID3v2.4 tag with UTF-8 text frames, then a few silent MPEG-1 Layer III frames.
pub fn mp3(tags: &Tags) -> Vec<u8> {
    let track = format!("{}/{}", tags.track.0, tags.track.1);
    let disc = format!("{}/{}", tags.disc.0, tags.disc.1);
    let year = tags.year.to_string();
    let frames = [
        (b"TIT2", tags.title),
        (b"TPE1", tags.artist),
        (b"TPE2", tags.album_artist),
        (b"TALB", tags.album),
        (b"TRCK", track.as_str()),
        (b"TPOS", disc.as_str()),
        (b"TDRC", year.as_str()),
        (b"TCON", tags.genre),
    ];
    let mut body = Vec::new();
    for (id, text) in frames {
        body.extend(id);
        body.extend(syncsafe(text.len() as u32 + 1));
        body.extend([0, 0, 3]);
        body.extend(text.as_bytes());
    }
    let mut out = b"ID3\x04\x00\x00".to_vec();
    out.extend(syncsafe(body.len() as u32));
    out.extend(body);
    // 128 kbit/s, 44.1 kHz, mono: 417 bytes per frame, zero side info decodes to silence.
    for _ in 0..8 {
        out.extend([0xFF, 0xFB, 0x90, 0xC4]);
        out.extend([0; 413]);
    }
    out
}

fn syncsafe(value: u32) -> [u8; 4] {
    [
        (value >> 21) as u8 & 0x7F,
        (value >> 14) as u8 & 0x7F,
        (value >> 7) as u8 & 0x7F,
        value as u8 & 0x7F,
    ]
}

const BLOCK: u32 = 4096;
const FRAMES: u8 = 4;

/// STREAMINFO, a Vorbis comment block and a few constant-zero frames, 16-bit mono 44.1 kHz.
pub fn flac(tags: &Tags) -> Vec<u8> {
    let mut out = b"fLaC".to_vec();
    let mut info = Vec::new();
    info.extend((BLOCK as u16).to_be_bytes());
    info.extend((BLOCK as u16).to_be_bytes());
    info.extend([0; 6]);
    let samples = u64::from(BLOCK) * u64::from(FRAMES);
    let packed = (44_100u64 << 44) | (15 << 36) | samples;
    info.extend(packed.to_be_bytes());
    // An all-zero MD5 means "not computed".
    info.extend([0; 16]);
    metadata_block(&mut out, 0, false, &info);

    let comments = [
        ("TITLE", tags.title.to_owned()),
        ("ARTIST", tags.artist.to_owned()),
        ("ALBUMARTIST", tags.album_artist.to_owned()),
        ("ALBUM", tags.album.to_owned()),
        ("TRACKNUMBER", tags.track.0.to_string()),
        ("TRACKTOTAL", tags.track.1.to_string()),
        ("DISCNUMBER", tags.disc.0.to_string()),
        ("DISCTOTAL", tags.disc.1.to_string()),
        ("DATE", tags.year.to_string()),
        ("GENRE", tags.genre.to_owned()),
    ];
    let vendor = b"namechanger fixtures";
    let mut block = (vendor.len() as u32).to_le_bytes().to_vec();
    block.extend(vendor);
    block.extend((comments.len() as u32).to_le_bytes());
    for (key, value) in comments {
        let comment = format!("{key}={value}");
        block.extend((comment.len() as u32).to_le_bytes());
        block.extend(comment.as_bytes());
    }
    metadata_block(&mut out, 4, true, &block);

    for number in 0..FRAMES {
        // Sync, fixed blocking; 4096 samples, 44.1 kHz; mono, 16 bit; frame number.
        let mut frame = vec![0xFF, 0xF8, 0xC9, 0x08, number];
        frame.push(crc8(&frame));
        // A CONSTANT subframe holding sample value 0.
        frame.extend([0x00, 0x00, 0x00]);
        frame.extend(crc16(&frame).to_be_bytes());
        out.extend(frame);
    }
    out
}

fn metadata_block(out: &mut Vec<u8>, kind: u8, last: bool, body: &[u8]) {
    out.push(if last { 0x80 | kind } else { kind });
    out.extend(&(body.len() as u32).to_be_bytes()[1..]);
    out.extend(body);
}

fn crc8(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0u8, |mut crc, &byte| {
        crc ^= byte;
        for _ in 0..8 {
            crc = if crc & 0x80 != 0 {
                (crc << 1) ^ 0x07
            } else {
                crc << 1
            };
        }
        crc
    })
}

fn crc16(bytes: &[u8]) -> u16 {
    bytes.iter().fold(0u16, |mut crc, &byte| {
        crc ^= u16::from(byte) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 {
                (crc << 1) ^ 0x8005
            } else {
                crc << 1
            };
        }
        crc
    })
}
