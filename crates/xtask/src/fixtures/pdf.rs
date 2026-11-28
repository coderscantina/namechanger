//! A minimal PDF with blank pages and an info dictionary.

pub struct Info<'a> {
    pub title: &'a str,
    pub author: &'a str,
    pub subject: &'a str,
    /// PDF date, `D:20240109093000+01'00'`.
    pub created: &'a str,
    pub pages: u32,
}

pub fn pdf(info: &Info) -> Vec<u8> {
    let pages = info.pages.max(1);
    let first_page = 4;
    let kids: Vec<String> = (0..pages)
        .map(|i| format!("{} 0 R", first_page + i))
        .collect();
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        format!(
            "<< /Type /Pages /Kids [{}] /Count {pages} >>",
            kids.join(" ")
        ),
        format!(
            "<< /Title {} /Author {} /Subject {} /Creator (namechanger fixtures) /CreationDate ({}) /ModDate ({}) >>",
            text(info.title),
            text(info.author),
            text(info.subject),
            info.created,
            info.created
        ),
    ];
    objects.extend(
        (0..pages).map(|_| "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] >>".to_owned()),
    );

    let mut out = b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut offsets = Vec::new();
    for (index, object) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend(format!("{} 0 obj\n{object}\nendobj\n", index + 1).as_bytes());
    }
    let xref = out.len();
    out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
    for offset in offsets {
        out.extend(format!("{offset:010} 00000 n \n").as_bytes());
    }
    out.extend(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R /Info 3 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    out
}

/// A PDF text string: literal when ASCII, UTF-16BE with a byte order mark otherwise.
fn text(value: &str) -> String {
    if value.is_ascii() {
        let escaped = value
            .replace('\\', "\\\\")
            .replace('(', "\\(")
            .replace(')', "\\)");
        format!("({escaped})")
    } else {
        let hex: String = value
            .encode_utf16()
            .map(|unit| format!("{unit:04X}"))
            .collect();
        format!("<FEFF{hex}>")
    }
}
