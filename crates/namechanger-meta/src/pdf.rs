//! PDF title, author, subject, creation date and page count, from the info dictionary with the
//! XMP packet as a fallback.
//!
//! A minimal reader instead of a PDF library: it reads the file tail, the cross-reference
//! sections (tables and compressed streams) and the handful of objects it needs, so a 500 MB
//! scan costs a few kilobytes. Encrypted files only report their page count.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::rc::Rc;

use jiff::Timestamp;
use namechanger_core::metadata::PdfField;
use namechanger_core::{Field, Metadata, Value};

use crate::time;

/// Decoded streams larger than this are treated as broken.
const STREAM_LIMIT: usize = 64 << 20;

pub(crate) fn read(file: File) -> Metadata {
    let Some(mut doc) = Doc::open(file) else {
        return Metadata::default();
    };
    let mut values = Vec::new();
    let encrypted = doc.trailer.get(b"Encrypt").is_some();
    let info = doc.trailer.get(b"Info").cloned();
    let info = info
        .and_then(|info| doc.resolve(info))
        .and_then(Obj::into_dict);
    if let Some(info) = info.filter(|_| !encrypted) {
        let text = |key: &[u8]| info.get(key).and_then(Obj::as_bytes).and_then(text_string);
        values.extend([
            (PdfField::Title, text(b"Title").map(Value::Text)),
            (PdfField::Author, text(b"Author").map(Value::Text)),
            (PdfField::Subject, text(b"Subject").map(Value::Text)),
            (
                PdfField::Created,
                info.get(b"CreationDate")
                    .and_then(Obj::as_bytes)
                    .and_then(pdf_date)
                    .map(Value::Timestamp),
            ),
        ]);
    }
    let root = doc.trailer.get(b"Root").cloned();
    let root = root
        .and_then(|root| doc.resolve(root))
        .and_then(Obj::into_dict);
    if let Some(root) = root {
        let pages = root.get(b"Pages").cloned();
        let count = pages
            .and_then(|pages| doc.resolve(pages))
            .and_then(Obj::into_dict)
            .and_then(|pages| pages.get(b"Count")?.as_number());
        values.push((PdfField::Pages, count.map(Value::Number)));

        let complete = values.iter().filter(|(_, value)| value.is_some()).count() == 5;
        if !encrypted
            && !complete
            && let Some(Obj::Ref(metadata)) = root.get(b"Metadata")
            && let Some(packet) = doc.stream(*metadata)
        {
            let xmp = xmp(&String::from_utf8_lossy(&packet));
            for (field, value) in xmp {
                match values.iter_mut().find(|(f, _)| *f == field) {
                    Some((_, slot @ None)) => *slot = Some(value),
                    Some(_) => {}
                    None => values.push((field, Some(value))),
                }
            }
        }
    }
    values
        .into_iter()
        .filter_map(|(field, value)| Some((Field::Pdf(field), value?)))
        .collect()
}

#[derive(Clone, Debug, PartialEq)]
enum Obj {
    Null,
    Bool(bool),
    Number(f64),
    String(Vec<u8>),
    Name(Vec<u8>),
    Array(Vec<Obj>),
    Dict(Dict),
    /// An indirect reference; the generation is ignored.
    Ref(u32),
}

impl Obj {
    fn into_dict(self) -> Option<Dict> {
        match self {
            Self::Dict(dict) => Some(dict),
            _ => None,
        }
    }

    fn as_bytes(&self) -> Option<&[u8]> {
        match self {
            Self::String(bytes) => Some(bytes),
            _ => None,
        }
    }

    fn as_number(&self) -> Option<f64> {
        match self {
            Self::Number(number) => Some(*number),
            _ => None,
        }
    }

    fn as_usize(&self) -> Option<usize> {
        let number = self.as_number()?;
        (number >= 0.0 && number.fract() == 0.0).then_some(number as usize)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Dict(Vec<(Vec<u8>, Obj)>);

impl Dict {
    fn get(&self, key: &[u8]) -> Option<&Obj> {
        self.0
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, value)| value)
    }
}

#[derive(Clone, Copy)]
enum Location {
    Offset(u64),
    /// Object number of the object stream and the index inside it.
    InStream(u32, usize),
}

struct Doc {
    file: File,
    len: u64,
    xref: HashMap<u32, Location>,
    trailer: Dict,
    object_streams: HashMap<u32, Rc<Vec<u8>>>,
}

impl Doc {
    fn open(mut file: File) -> Option<Self> {
        let len = file.metadata().ok()?.len();
        let mut head = [0u8; 1024];
        let read = read_up_to(&mut file, &mut head).ok()?;
        memmem(&head[..read], b"%PDF-")?;
        let mut doc = Self {
            file,
            len,
            xref: HashMap::new(),
            trailer: Dict::default(),
            object_streams: HashMap::new(),
        };
        let tail_len = len.min(4096);
        let tail = doc.read_at(len - tail_len, tail_len as usize)?;
        let at = rfind(&tail, b"startxref")?;
        let mut parser = Parser::new(&tail[at + 9..]);
        let mut next = parser.integer().ok().map(|offset| offset as u64);
        let mut seen = HashSet::new();
        while let Some(offset) = next.filter(|offset| seen.insert(*offset)) {
            let trailer = doc.section(offset)?;
            if let Some(stream) = trailer.get(b"XRefStm").and_then(Obj::as_usize) {
                // Hybrid files list objects in object streams only in this extra stream.
                if seen.insert(stream as u64) {
                    doc.section(stream as u64);
                }
            }
            next = trailer
                .get(b"Prev")
                .and_then(Obj::as_usize)
                .map(|p| p as u64);
            for (key, value) in trailer.0 {
                if doc.trailer.get(&key).is_none() {
                    doc.trailer.0.push((key, value));
                }
            }
        }
        Some(doc)
    }

    fn read_at(&mut self, offset: u64, len: usize) -> Option<Vec<u8>> {
        self.file.seek(SeekFrom::Start(offset)).ok()?;
        let mut buffer = vec![0; len];
        let read = read_up_to(&mut self.file, &mut buffer).ok()?;
        buffer.truncate(read);
        Some(buffer)
    }

    /// Runs `parse` on a window at `offset`, growing the window while the parse runs out of
    /// bytes, so a small object costs one small read.
    fn parse_at<T>(&mut self, offset: u64, parse: impl Fn(&mut Parser) -> Parsed<T>) -> Option<T> {
        let mut window = 4096usize;
        loop {
            let buffer = self.read_at(offset, window)?;
            let complete = buffer.len() < window;
            match parse(&mut Parser::new(&buffer)) {
                Ok(value) => return Some(value),
                Err(Fail::Incomplete) if !complete && window < STREAM_LIMIT => window *= 4,
                Err(_) => return None,
            }
        }
    }

    /// Reads one cross-reference section, table or stream, adds the entries not known from a
    /// newer section and returns its trailer.
    fn section(&mut self, offset: u64) -> Option<Dict> {
        let table = self.parse_at(offset, |p| {
            if !p.keyword(b"xref")? {
                return Ok(None);
            }
            let mut entries = Vec::new();
            loop {
                if p.keyword(b"trailer")? {
                    return Ok(Some((
                        entries,
                        p.object()?.into_dict().ok_or(Fail::Invalid)?,
                    )));
                }
                let first = p.integer()? as u32;
                let count = p.integer()? as u32;
                for number in first..first.saturating_add(count) {
                    let at = p.integer()?;
                    let _generation = p.integer()?;
                    p.skip_space()?;
                    if p.byte()? == b'n' && at > 0 {
                        entries.push((number, Location::Offset(at as u64)));
                    }
                }
            }
        })?;
        if let Some((entries, trailer)) = table {
            for (number, location) in entries {
                self.xref.entry(number).or_insert(location);
            }
            return Some(trailer);
        }

        let (Obj::Dict(dict), Some(data)) = self.indirect_at(offset)? else {
            return None;
        };
        let bytes = self.stream_data(&dict, data)?;
        let widths: Vec<usize> = match dict.get(b"W") {
            Some(Obj::Array(widths)) => widths.iter().filter_map(Obj::as_usize).collect(),
            _ => return None,
        };
        let [w0, w1, w2] = widths[..] else {
            return None;
        };
        let size = dict.get(b"Size").and_then(Obj::as_usize)?;
        let index: Vec<usize> = match dict.get(b"Index") {
            Some(Obj::Array(index)) => index.iter().filter_map(Obj::as_usize).collect(),
            _ => vec![0, size],
        };
        let row = w0 + w1 + w2;
        let field = |bytes: &[u8]| bytes.iter().fold(0u64, |n, &b| n << 8 | u64::from(b));
        let mut rows = bytes.chunks_exact(row.max(1));
        for &[first, count] in index.as_chunks::<2>().0 {
            for number in first..first + count {
                let Some(entry) = rows.next() else {
                    break;
                };
                let kind = if w0 == 0 { 1 } else { field(&entry[..w0]) };
                let second = field(&entry[w0..w0 + w1]);
                let third = field(&entry[w0 + w1..]);
                let location = match kind {
                    1 => Location::Offset(second),
                    2 => Location::InStream(second as u32, third as usize),
                    _ => continue,
                };
                self.xref.entry(number as u32).or_insert(location);
            }
        }
        Some(dict)
    }

    /// The object `n g obj ...` at `offset`, and where its stream data starts if it has one.
    fn indirect_at(&mut self, offset: u64) -> Option<(Obj, Option<u64>)> {
        let (object, data) = self.parse_at(offset, |p| {
            p.integer()?;
            p.integer()?;
            if !p.keyword(b"obj")? {
                return Err(Fail::Invalid);
            }
            let object = p.object()?;
            let data = p.stream_start()?;
            Ok((object, data))
        })?;
        Some((object, data.map(|at| offset + at as u64)))
    }

    fn object(&mut self, number: u32) -> Option<Obj> {
        match *self.xref.get(&number)? {
            Location::Offset(offset) => self.indirect_at(offset).map(|(object, _)| object),
            Location::InStream(stream, index) => {
                let data = match self.object_streams.get(&stream) {
                    Some(data) => data.clone(),
                    None => {
                        let data = Rc::new(self.stream(stream)?);
                        self.object_streams.insert(stream, data.clone());
                        data
                    }
                };
                let Location::Offset(offset) = *self.xref.get(&stream)? else {
                    return None;
                };
                let (Obj::Dict(dict), _) = self.indirect_at(offset)? else {
                    return None;
                };
                let first = dict.get(b"First").and_then(Obj::as_usize)?;
                let mut header = Parser::new(&data);
                let mut at = None;
                for i in 0..=index {
                    header.integer().ok()?;
                    let offset = header.integer().ok()? as usize;
                    if i == index {
                        at = Some(offset);
                    }
                }
                Parser::new(data.get(first + at?..)?).object().ok()
            }
        }
    }

    /// The decoded data of stream object `number`.
    fn stream(&mut self, number: u32) -> Option<Vec<u8>> {
        let Location::Offset(offset) = *self.xref.get(&number)? else {
            return None;
        };
        let (Obj::Dict(dict), Some(data)) = self.indirect_at(offset)? else {
            return None;
        };
        self.stream_data(&dict, data)
    }

    fn stream_data(&mut self, dict: &Dict, at: u64) -> Option<Vec<u8>> {
        let length = dict.get(b"Length")?.clone();
        let length = self.resolve(length)?.as_usize()?;
        if at.checked_add(length as u64)? > self.len || length > STREAM_LIMIT {
            return None;
        }
        let mut data = self.read_at(at, length)?;
        let filters = match dict.get(b"Filter") {
            None => Vec::new(),
            Some(Obj::Name(name)) => vec![name.clone()],
            Some(Obj::Array(names)) => names
                .iter()
                .map(|name| match name {
                    Obj::Name(name) => Some(name.clone()),
                    _ => None,
                })
                .collect::<Option<_>>()?,
            Some(_) => return None,
        };
        for filter in filters {
            if filter != b"FlateDecode" {
                return None;
            }
            data = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(&data, STREAM_LIMIT)
                .ok()?;
        }
        match dict.get(b"DecodeParms") {
            Some(Obj::Dict(params)) => {
                let get = |key: &[u8], default| {
                    params.get(key).and_then(Obj::as_usize).unwrap_or(default)
                };
                match get(b"Predictor", 1) {
                    1 => Some(data),
                    10.. => {
                        let bytes_per_pixel =
                            (get(b"Colors", 1) * get(b"BitsPerComponent", 8)).div_ceil(8);
                        let columns = get(b"Columns", 1) * bytes_per_pixel;
                        unpredict_png(&data, columns, bytes_per_pixel)
                    }
                    _ => None,
                }
            }
            _ => Some(data),
        }
    }

    /// Follows one indirect reference.
    fn resolve(&mut self, object: Obj) -> Option<Obj> {
        match object {
            Obj::Ref(number) => self.object(number),
            other => Some(other),
        }
    }
}

/// Undoes PNG row filters (predictors 10 to 15), which compressed xref streams use.
fn unpredict_png(data: &[u8], columns: usize, bpp: usize) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(data.len());
    let mut previous = vec![0u8; columns];
    for row in data.chunks(columns + 1) {
        let (&filter, row) = row.split_first()?;
        let mut current = row.to_vec();
        for i in 0..current.len() {
            let left = if i >= bpp { current[i - bpp] } else { 0 };
            let up = previous.get(i).copied().unwrap_or(0);
            let up_left = if i >= bpp { previous[i - bpp] } else { 0 };
            let predicted = match filter {
                0 => 0,
                1 => left,
                2 => up,
                3 => ((u16::from(left) + u16::from(up)) / 2) as u8,
                4 => paeth(left, up, up_left),
                _ => return None,
            };
            current[i] = current[i].wrapping_add(predicted);
        }
        out.extend_from_slice(&current);
        previous = current;
    }
    Some(out)
}

fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let p = i16::from(a) + i16::from(b) - i16::from(c);
    let (pa, pb, pc) = (
        (p - i16::from(a)).abs(),
        (p - i16::from(b)).abs(),
        (p - i16::from(c)).abs(),
    );
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}

#[derive(Debug, PartialEq)]
enum Fail {
    /// The window ended inside the object; a larger window may succeed.
    Incomplete,
    Invalid,
}

type Parsed<T> = Result<T, Fail>;

/// A PDF object parser over a byte window.
struct Parser<'a> {
    bytes: &'a [u8],
    at: usize,
}

fn is_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | b'\x0C' | b'\0')
}

fn is_delimiter(byte: u8) -> bool {
    is_space(byte) || b"()<>[]{}/%".contains(&byte)
}

impl<'a> Parser<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, at: 0 }
    }

    fn peek(&self) -> Parsed<u8> {
        self.bytes.get(self.at).copied().ok_or(Fail::Incomplete)
    }

    fn byte(&mut self) -> Parsed<u8> {
        let byte = self.peek()?;
        self.at += 1;
        Ok(byte)
    }

    fn skip_space(&mut self) -> Parsed<()> {
        loop {
            match self.peek()? {
                byte if is_space(byte) => self.at += 1,
                b'%' => while !matches!(self.byte()?, b'\n' | b'\r') {},
                _ => return Ok(()),
            }
        }
    }

    /// Consumes `word` if it comes next as a whole token.
    fn keyword(&mut self, word: &[u8]) -> Parsed<bool> {
        self.skip_space()?;
        let end = self.at + word.len();
        if self.bytes.len() < end + 1 {
            return Err(Fail::Incomplete);
        }
        if &self.bytes[self.at..end] == word && is_delimiter(self.bytes[end]) {
            self.at = end;
            return Ok(true);
        }
        Ok(false)
    }

    fn integer(&mut self) -> Parsed<i64> {
        self.skip_space()?;
        let start = self.at;
        while self.peek()?.is_ascii_digit() {
            self.at += 1;
        }
        std::str::from_utf8(&self.bytes[start..self.at])
            .ok()
            .and_then(|digits| digits.parse().ok())
            .ok_or(Fail::Invalid)
    }

    fn object(&mut self) -> Parsed<Obj> {
        self.skip_space()?;
        match self.peek()? {
            b'<' => {
                self.at += 1;
                if self.peek()? == b'<' {
                    self.at += 1;
                    self.dict().map(Obj::Dict)
                } else {
                    self.hex_string().map(Obj::String)
                }
            }
            b'(' => self.literal_string().map(Obj::String),
            b'/' => self.name().map(Obj::Name),
            b'[' => {
                self.at += 1;
                let mut items = Vec::new();
                loop {
                    self.skip_space()?;
                    if self.peek()? == b']' {
                        self.at += 1;
                        return Ok(Obj::Array(items));
                    }
                    items.push(self.object()?);
                }
            }
            b'+' | b'-' | b'.' | b'0'..=b'9' => self.number_or_ref(),
            _ => {
                let start = self.at;
                while !is_delimiter(self.peek()?) {
                    self.at += 1;
                }
                match &self.bytes[start..self.at] {
                    b"true" => Ok(Obj::Bool(true)),
                    b"false" => Ok(Obj::Bool(false)),
                    b"null" => Ok(Obj::Null),
                    _ => Err(Fail::Invalid),
                }
            }
        }
    }

    fn dict(&mut self) -> Parsed<Dict> {
        let mut entries = Vec::new();
        loop {
            self.skip_space()?;
            if self.peek()? == b'>' {
                self.at += 1;
                return if self.byte()? == b'>' {
                    Ok(Dict(entries))
                } else {
                    Err(Fail::Invalid)
                };
            }
            if self.peek()? != b'/' {
                return Err(Fail::Invalid);
            }
            let key = self.name()?;
            entries.push((key, self.object()?));
        }
    }

    fn name(&mut self) -> Parsed<Vec<u8>> {
        self.at += 1;
        let mut name = Vec::new();
        while !is_delimiter(self.peek()?) {
            let byte = self.byte()?;
            if byte == b'#' {
                let high = hex_digit(self.byte()?).ok_or(Fail::Invalid)?;
                let low = hex_digit(self.byte()?).ok_or(Fail::Invalid)?;
                name.push(high << 4 | low);
            } else {
                name.push(byte);
            }
        }
        Ok(name)
    }

    fn number_or_ref(&mut self) -> Parsed<Obj> {
        let start = self.at;
        while matches!(self.peek()?, b'+' | b'-' | b'.' | b'0'..=b'9') {
            self.at += 1;
        }
        let text = std::str::from_utf8(&self.bytes[start..self.at]).map_err(|_| Fail::Invalid)?;
        let number: f64 = text.parse().map_err(|_| Fail::Invalid)?;
        if text.bytes().all(|b| b.is_ascii_digit()) {
            // `12 0 R` is a reference; anything else leaves the number alone.
            let after = self.at;
            self.skip_space()?;
            if self.peek()?.is_ascii_digit() {
                self.integer()?;
                self.skip_space()?;
                if self.peek()? == b'R' {
                    self.at += 1;
                    return Ok(Obj::Ref(number as u32));
                }
            }
            self.at = after;
        }
        Ok(Obj::Number(number))
    }

    fn literal_string(&mut self) -> Parsed<Vec<u8>> {
        self.at += 1;
        let mut out = Vec::new();
        let mut depth = 1;
        loop {
            match self.byte()? {
                b'(' => {
                    depth += 1;
                    out.push(b'(');
                }
                b')' => {
                    depth -= 1;
                    if depth == 0 {
                        return Ok(out);
                    }
                    out.push(b')');
                }
                b'\\' => match self.byte()? {
                    b'n' => out.push(b'\n'),
                    b'r' => out.push(b'\r'),
                    b't' => out.push(b'\t'),
                    b'b' => out.push(0x08),
                    b'f' => out.push(0x0C),
                    b'\r' => {
                        if self.peek()? == b'\n' {
                            self.at += 1;
                        }
                    }
                    b'\n' => {}
                    digit @ b'0'..=b'7' => {
                        let mut value = u32::from(digit - b'0');
                        for _ in 0..2 {
                            match self.peek()? {
                                next @ b'0'..=b'7' => {
                                    value = value * 8 + u32::from(next - b'0');
                                    self.at += 1;
                                }
                                _ => break,
                            }
                        }
                        out.push(value as u8);
                    }
                    other => out.push(other),
                },
                byte => out.push(byte),
            }
        }
    }

    fn hex_string(&mut self) -> Parsed<Vec<u8>> {
        let mut digits = Vec::new();
        loop {
            match self.byte()? {
                b'>' => break,
                byte if is_space(byte) => {}
                byte => digits.push(hex_digit(byte).ok_or(Fail::Invalid)?),
            }
        }
        Ok(digits
            .chunks(2)
            .map(|pair| pair[0] << 4 | pair.get(1).copied().unwrap_or(0))
            .collect())
    }

    /// After an object: the offset of its stream data, if `stream` follows.
    fn stream_start(&mut self) -> Parsed<Option<usize>> {
        if !self.keyword(b"stream")? {
            return Ok(None);
        }
        if self.peek()? == b'\r' {
            self.at += 1;
        }
        if self.peek()? == b'\n' {
            self.at += 1;
        }
        Ok(Some(self.at))
    }
}

fn hex_digit(byte: u8) -> Option<u8> {
    (byte as char).to_digit(16).map(|digit| digit as u8)
}

fn read_up_to(file: &mut File, buffer: &mut [u8]) -> std::io::Result<usize> {
    let mut filled = 0;
    while filled < buffer.len() {
        match file.read(&mut buffer[filled..])? {
            0 => break,
            read => filled += read,
        }
    }
    Ok(filled)
}

fn memmem(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn rfind(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).rposition(|w| w == needle)
}

/// A PDF text string: UTF-16BE or UTF-8 with a byte order mark, PDFDocEncoding otherwise.
fn text_string(bytes: &[u8]) -> Option<String> {
    let text = if let Some(utf16) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        let units: Vec<u16> = utf16
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&pair| u16::from_be_bytes(pair))
            .collect();
        String::from_utf16_lossy(&units)
    } else if let Some(utf8) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        String::from_utf8_lossy(utf8).into_owned()
    } else {
        bytes.iter().map(|&byte| pdf_doc_char(byte)).collect()
    };
    let text = text.trim_matches(|c: char| c == '\0' || c.is_whitespace());
    (!text.is_empty()).then(|| text.to_owned())
}

/// PDFDocEncoding is Latin-1 except 0x80 to 0xA0 (PDF 32000 annex D).
fn pdf_doc_char(byte: u8) -> char {
    const HIGH: [char; 33] = [
        '\u{2022}', '\u{2020}', '\u{2021}', '\u{2026}', '\u{2014}', '\u{2013}', '\u{0192}',
        '\u{2044}', '\u{2039}', '\u{203A}', '\u{2212}', '\u{2030}', '\u{201E}', '\u{201C}',
        '\u{201D}', '\u{2018}', '\u{2019}', '\u{201A}', '\u{2122}', '\u{FB01}', '\u{FB02}',
        '\u{0141}', '\u{0152}', '\u{0160}', '\u{0178}', '\u{017D}', '\u{0131}', '\u{0142}',
        '\u{0153}', '\u{0161}', '\u{017E}', '\u{FFFD}', '\u{20AC}',
    ];
    match byte {
        0x80..=0xA0 => HIGH[usize::from(byte - 0x80)],
        _ => char::from(byte),
    }
}

/// `D:YYYYMMDDHHmmSSOHH'mm'`, every part after the year optional. Without `O` the time is local.
fn pdf_date(bytes: &[u8]) -> Option<Timestamp> {
    let text = std::str::from_utf8(bytes).ok()?.trim();
    let text = text.strip_prefix("D:").unwrap_or(text);
    let digits = text.bytes().take_while(u8::is_ascii_digit).count();
    let part = |from: usize, len: usize, default: u8| -> Option<u8> {
        if digits >= from + len {
            text.get(from..from + len)?.parse().ok()
        } else {
            Some(default)
        }
    };
    if digits < 4 {
        return None;
    }
    let year: i16 = text.get(..4)?.parse().ok()?;
    let zone = &text[digits..];
    let offset = match zone.as_bytes().first() {
        Some(b'Z') => Some(0),
        Some(sign @ (b'+' | b'-')) => {
            let rest: String = zone[1..].chars().filter(char::is_ascii_digit).collect();
            let hours: i32 = rest.get(..2)?.parse().ok()?;
            let minutes: i32 = rest.get(2..4).and_then(|m| m.parse().ok()).unwrap_or(0);
            let seconds = (hours * 60 + minutes) * 60;
            Some(if *sign == b'-' { -seconds } else { seconds })
        }
        _ => None,
    };
    time::civil(
        year,
        part(4, 2, 1)?,
        part(6, 2, 1)?,
        part(8, 2, 0)?,
        part(10, 2, 0)?,
        part(12, 2, 0)?,
        offset,
    )
}

/// The PDF fields an XMP packet holds: `dc:title`, `dc:creator`, `dc:description` and
/// `xmp:CreateDate`.
fn xmp(packet: &str) -> Vec<(PdfField, Value)> {
    let mut values = Vec::new();
    let first = |name| element(packet, name).and_then(|body| list_items(body).next());
    if let Some(title) = first("dc:title") {
        values.push((PdfField::Title, Value::Text(title)));
    }
    if let Some(creators) = element(packet, "dc:creator") {
        let creators: Vec<String> = list_items(creators).collect();
        if !creators.is_empty() {
            values.push((PdfField::Author, Value::Text(creators.join(", "))));
        }
    }
    if let Some(subject) = first("dc:description") {
        values.push((PdfField::Subject, Value::Text(subject)));
    }
    let created = ["xmp:CreateDate", "xap:CreateDate"]
        .iter()
        .find_map(|name| {
            element(packet, name)
                .map(unescape)
                .or_else(|| attribute(packet, name))
        });
    if let Some(created) = created.as_deref().and_then(iso_date) {
        values.push((PdfField::Created, Value::Timestamp(created)));
    }
    values
}

/// The text between `<name ...>` and `</name>`.
fn element<'a>(xml: &'a str, name: &str) -> Option<&'a str> {
    let mut from = 0;
    while let Some(found) = xml[from..].find(&format!("<{name}")) {
        let start = from + found + name.len() + 1;
        let rest = &xml[start..];
        match rest.chars().next() {
            Some('>') | Some(' ') | Some('\t') | Some('\n') | Some('\r') => {
                let open_end = start + rest.find('>')?;
                if xml[..open_end].ends_with('/') {
                    return None;
                }
                let body = &xml[open_end + 1..];
                return body.find(&format!("</{name}>")).map(|end| &body[..end]);
            }
            _ => from = start,
        }
    }
    None
}

/// `name="value"` anywhere in the packet, for the attribute form of simple properties.
fn attribute(xml: &str, name: &str) -> Option<String> {
    let start = xml.find(&format!("{name}="))? + name.len() + 1;
    let quote = xml[start..]
        .chars()
        .next()
        .filter(|c| *c == '"' || *c == '\'')?;
    let value = &xml[start + 1..];
    Some(unescape(&value[..value.find(quote)?]))
}

/// The non-empty `rdf:li` values of an `rdf:Alt`, `rdf:Seq` or `rdf:Bag`.
fn list_items(body: &str) -> impl Iterator<Item = String> + '_ {
    let mut rest = body;
    std::iter::from_fn(move || {
        loop {
            let open = rest.find("<rdf:li")?;
            let after = &rest[open..];
            let content_start = after.find('>')? + 1;
            let content = &after[content_start..];
            let end = content.find("</rdf:li>")?;
            rest = &content[end..];
            let value = unescape(content[..end].trim());
            if !value.is_empty() {
                return Some(value);
            }
        }
    })
}

fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let entity_end = rest[amp..].find(';').map(|end| amp + end);
        let decoded = entity_end.and_then(|end| {
            let entity = &rest[amp + 1..end];
            let char = match entity {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                _ => {
                    let code = entity.strip_prefix('#')?;
                    let code = match code.strip_prefix('x') {
                        Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                        None => code.parse().ok()?,
                    };
                    char::from_u32(code)?
                }
            };
            Some((char, end))
        });
        match decoded {
            Some((char, end)) => {
                out.push(char);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[amp + 1..];
            }
        }
    }
    out.push_str(rest);
    out.trim().to_owned()
}

/// ISO 8601 as XMP writes it: with an offset, without one (local), or a bare date.
fn iso_date(text: &str) -> Option<Timestamp> {
    let text = text.trim();
    if let Ok(timestamp) = text.parse::<Timestamp>() {
        return Some(timestamp);
    }
    let datetime = text.parse::<jiff::civil::DateTime>().ok().or_else(|| {
        text.parse::<jiff::civil::Date>()
            .ok()
            .map(|date| date.to_datetime(jiff::civil::Time::midnight()))
    })?;
    jiff::tz::TimeZone::system().to_timestamp(datetime).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_with_and_without_offsets() {
        let utc = |text: &str| pdf_date(text.as_bytes()).map(|t| t.to_string());
        assert_eq!(
            utc("D:20240109093000+01'00'").as_deref(),
            Some("2024-01-09T08:30:00Z")
        );
        assert_eq!(
            utc("D:20240109093000Z").as_deref(),
            Some("2024-01-09T09:30:00Z")
        );
        assert_eq!(
            utc("D:202401090930-05'30").as_deref(),
            Some("2024-01-09T15:00:00Z")
        );
        assert!(pdf_date(b"D:2024").is_some());
        assert!(pdf_date(b"yesterday").is_none());
    }

    #[test]
    fn strings_decode_escapes_and_encodings() {
        let mut parser = Parser::new(b"(Caf\\351 \\(1\\)) <FEFF00430061006600E9> ");
        let literal = parser.object().unwrap();
        let hex = parser.object().unwrap();
        assert_eq!(
            text_string(literal.as_bytes().unwrap()).unwrap(),
            "Café (1)"
        );
        assert_eq!(text_string(hex.as_bytes().unwrap()).unwrap(), "Café");
        assert_eq!(text_string(b"\x93ve \x80").unwrap(), "\u{FB01}ve \u{2022}");
    }

    #[test]
    fn references_and_numbers_parse_apart() {
        let mut parser = Parser::new(b"<< /Info 3 0 R /Count 3 /W [1 2 1] /X -1.5 >> ");
        let Obj::Dict(dict) = parser.object().unwrap() else {
            panic!("not a dict");
        };
        assert_eq!(dict.get(b"Info"), Some(&Obj::Ref(3)));
        assert_eq!(dict.get(b"Count"), Some(&Obj::Number(3.0)));
        assert_eq!(dict.get(b"X"), Some(&Obj::Number(-1.5)));
    }

    #[test]
    fn a_cut_window_asks_for_more() {
        assert_eq!(
            Parser::new(b"<< /Title (Holi").object(),
            Err(Fail::Incomplete)
        );
    }

    /// A PDF 1.5 file as current writers make it: the catalog, pages and info in a compressed
    /// object stream, a compressed xref stream with the PNG Up predictor, and the title only
    /// in the XMP packet.
    fn compressed_pdf() -> Vec<u8> {
        use miniz_oxide::deflate::compress_to_vec_zlib;
        let members = [
            (1, "<< /Type /Catalog /Pages 2 0 R /Metadata 5 0 R >>"),
            (2, "<< /Type /Pages /Kids [] /Count 2 >>"),
            (
                4,
                "<< /Producer (test) /CreationDate (D:20240109093000Z) >>",
            ),
        ];
        let mut header = String::new();
        let mut body = String::new();
        for (number, object) in members {
            header.push_str(&format!("{number} {} ", body.len()));
            body.push_str(object);
            body.push(' ');
        }
        let packed = compress_to_vec_zlib(format!("{header}{body}").as_bytes(), 6);
        let xmp = "<x:xmpmeta><dc:title><rdf:Alt><rdf:li>Compressed</rdf:li></rdf:Alt></dc:title>\
                   <dc:creator><rdf:Seq><rdf:li>Alex</rdf:li></rdf:Seq></dc:creator></x:xmpmeta>";

        let mut out = b"%PDF-1.5\n".to_vec();
        let object_stream = out.len();
        out.extend(
            format!(
                "3 0 obj\n<< /Type /ObjStm /N 3 /First {} /Length {} /Filter /FlateDecode >>\nstream\n",
                header.len(),
                packed.len()
            )
            .as_bytes(),
        );
        out.extend(&packed);
        out.extend(b"\nendstream\nendobj\n");
        let metadata = out.len();
        out.extend(
            format!(
                "5 0 obj\n<< /Type /Metadata /Length {} >>\nstream\n{xmp}\nendstream\nendobj\n",
                xmp.len()
            )
            .as_bytes(),
        );
        let xref = out.len();
        let rows: [(u8, u16, u8); 7] = [
            (0, 0, 0),
            (2, 3, 0),
            (2, 3, 1),
            (1, object_stream as u16, 0),
            (2, 3, 2),
            (1, metadata as u16, 0),
            (1, xref as u16, 0),
        ];
        let mut predicted = Vec::new();
        let mut previous = [0u8; 4];
        for (kind, second, third) in rows {
            let [high, low] = second.to_be_bytes();
            let row = [kind, high, low, third];
            predicted.push(2);
            predicted.extend(row.iter().zip(previous).map(|(b, p)| b.wrapping_sub(p)));
            previous = row;
        }
        let packed = compress_to_vec_zlib(&predicted, 6);
        out.extend(
            format!(
                "6 0 obj\n<< /Type /XRef /Size 7 /W [1 2 1] /Root 1 0 R /Info 4 0 R /Length {} \
                 /Filter /FlateDecode /DecodeParms << /Predictor 12 /Columns 4 >> >>\nstream\n",
                packed.len()
            )
            .as_bytes(),
        );
        out.extend(&packed);
        out.extend(format!("\nendstream\nendobj\nstartxref\n{xref}\n%%EOF\n").as_bytes());
        out
    }

    #[test]
    fn compressed_object_and_xref_streams_with_xmp() {
        let mut file = tempfile::tempfile().unwrap();
        std::io::Write::write_all(&mut file, &compressed_pdf()).unwrap();
        file.seek(SeekFrom::Start(0)).unwrap();
        let metadata = read(file);
        let get = |field| metadata.get(Field::Pdf(field)).cloned();
        assert_eq!(get(PdfField::Title), Some(Value::Text("Compressed".into())));
        assert_eq!(get(PdfField::Author), Some(Value::Text("Alex".into())));
        assert_eq!(get(PdfField::Pages), Some(Value::Number(2.0)));
        let created: Timestamp = "2024-01-09T09:30:00Z".parse().unwrap();
        assert_eq!(get(PdfField::Created), Some(Value::Timestamp(created)));
        assert_eq!(get(PdfField::Subject), None);
    }

    #[test]
    fn xmp_fields_in_element_and_attribute_form() {
        let packet = r#"<x:xmpmeta><rdf:RDF><rdf:Description xmp:CreateDate="2024-01-09T09:30:00+01:00">
            <dc:title><rdf:Alt><rdf:li xml:lang="x-default">Fish &amp; Chips</rdf:li></rdf:Alt></dc:title>
            <dc:creator><rdf:Seq><rdf:li>Alex</rdf:li><rdf:li>Sam</rdf:li></rdf:Seq></dc:creator>
            </rdf:Description></rdf:RDF></x:xmpmeta>"#;
        let values = xmp(packet);
        assert!(values.contains(&(PdfField::Title, Value::Text("Fish & Chips".into()))));
        assert!(values.contains(&(PdfField::Author, Value::Text("Alex, Sam".into()))));
        let created: Timestamp = "2024-01-09T08:30:00Z".parse().unwrap();
        assert!(values.contains(&(PdfField::Created, Value::Timestamp(created))));
    }
}
