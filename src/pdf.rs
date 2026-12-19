//! Minimal PDF writer: A4 pages, Helvetica (WinAnsi, so French accents work), text, rules and bars.
//! No external dependency, no font files, deterministic output.

pub const W: f32 = 595.0;
pub const H: f32 = 842.0;
pub const MARGIN: f32 = 48.0;

fn win_ansi(s: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len());
    for c in s.chars() {
        let b = match c {
            '\u{20}'..='\u{7e}' | '\u{a0}'..='\u{ff}' => c as u32 as u8,
            '€' => 0x80,
            '…' => 0x85,
            '‘' | '’' => 0x27,
            '“' | '”' => 0x22,
            '–' => 0x96,
            '—' => 0x97,
            '\u{202f}' | '\u{2009}' => b' ',
            '\n' | '\t' => b' ',
            _ => b'?',
        };
        match b {
            b'(' | b')' | b'\\' => {
                out.push(b'\\');
                out.push(b);
            }
            _ => out.push(b),
        }
    }
    out
}

/// Rough Helvetica width, good enough to wrap lines (slightly pessimistic on purpose).
pub fn text_width(s: &str, size: f32, bold: bool) -> f32 {
    s.chars()
        .map(|c| match c {
            'i' | 'j' | 'l' | 'I' | '.' | ',' | ':' | ';' | '\'' | '!' | '|' | ' ' => 0.28,
            'f' | 't' | 'r' | '(' | ')' | '-' | '/' => 0.35,
            'm' | 'w' | 'M' | 'W' | '%' | '@' => 0.85,
            'A'..='Z' | '0'..='9' => 0.62,
            _ => 0.54,
        })
        .sum::<f32>()
        * size
        * if bold { 1.07 } else { 1.0 }
}

pub fn wrap(s: &str, size: f32, bold: bool, width: f32) -> Vec<String> {
    let mut lines = Vec::new();
    let mut cur = String::new();
    for word in s.split_whitespace() {
        let mut word = word.to_string();
        // A single very long token (URL) is cut so that it never overflows the page.
        while text_width(&word, size, bold) > width {
            let mut cut = word.chars().count().saturating_sub(1).max(1);
            while cut > 1 && text_width(&word.chars().take(cut).collect::<String>(), size, bold) > width {
                cut -= 1;
            }
            if !cur.is_empty() {
                lines.push(std::mem::take(&mut cur));
            }
            lines.push(word.chars().take(cut).collect());
            word = word.chars().skip(cut).collect();
        }
        let trial = if cur.is_empty() { word.clone() } else { format!("{cur} {word}") };
        if text_width(&trial, size, bold) <= width {
            cur = trial;
        } else {
            lines.push(std::mem::take(&mut cur));
            cur = word;
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines
}

pub struct Doc {
    pages: Vec<Vec<u8>>,
    pub y: f32,
    footer: String,
}

impl Doc {
    pub fn new(footer: &str) -> Self {
        let mut d = Self { pages: Vec::new(), y: 0.0, footer: footer.to_string() };
        d.page();
        d
    }

    pub fn page(&mut self) {
        self.pages.push(Vec::new());
        self.y = H - MARGIN;
    }

    fn cur(&mut self) -> &mut Vec<u8> {
        self.pages.last_mut().unwrap()
    }

    fn raw(&mut self, s: &str) {
        self.cur().extend_from_slice(s.as_bytes());
    }

    pub fn room(&mut self, need: f32) {
        if self.y - need < MARGIN + 20.0 {
            self.page();
        }
    }

    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, rgb: (f32, f32, f32)) {
        self.raw(&format!("{:.3} {:.3} {:.3} rg {x:.2} {y:.2} {w:.2} {h:.2} re f\n", rgb.0, rgb.1, rgb.2));
    }

    pub fn text_at(&mut self, x: f32, y: f32, size: f32, bold: bool, rgb: (f32, f32, f32), s: &str) {
        let mut buf = format!("BT {:.3} {:.3} {:.3} rg /{} {size:.1} Tf {x:.2} {y:.2} Td (", rgb.0, rgb.1, rgb.2, if bold { "F2" } else { "F1" }).into_bytes();
        buf.extend(win_ansi(s));
        buf.extend_from_slice(b") Tj ET\n");
        self.cur().extend(buf);
    }

    /// Flowing paragraph at the current position.
    pub fn para(&mut self, s: &str, size: f32, bold: bool, rgb: (f32, f32, f32), indent: f32) {
        let lines = wrap(s, size, bold, W - 2.0 * MARGIN - indent);
        for l in lines {
            self.room(size * 1.5);
            self.y -= size * 1.35;
            let y = self.y;
            self.text_at(MARGIN + indent, y, size, bold, rgb, &l);
        }
    }

    pub fn gap(&mut self, g: f32) {
        self.y -= g;
    }

    pub fn heading(&mut self, s: &str) {
        self.room(50.0);
        self.gap(14.0);
        self.y -= 11.0;
        self.rect(MARGIN, self.y - 3.0, 3.0, 14.0, (0.0, 0.55, 0.85));
        let y = self.y;
        self.text_at(MARGIN + 10.0, y, 12.5, true, (0.04, 0.12, 0.22), &s.to_uppercase());
        self.gap(8.0);
    }

    /// Horizontal bar rows: (label, value). Bars scale to the largest value.
    pub fn bars(&mut self, rows: &[(String, i64)], label_w: f32) {
        let max = rows.iter().map(|r| r.1).max().unwrap_or(1).max(1) as f32;
        let track = W - 2.0 * MARGIN - label_w - 40.0;
        for (label, v) in rows {
            self.room(16.0);
            self.y -= 14.0;
            let y = self.y;
            let l = wrap(label, 9.0, false, label_w - 6.0).into_iter().next().unwrap_or_default();
            self.text_at(MARGIN, y, 9.0, false, (0.2, 0.25, 0.3), &l);
            self.rect(MARGIN + label_w, y - 2.0, track, 9.0, (0.92, 0.95, 0.98));
            self.rect(MARGIN + label_w, y - 2.0, (track * *v as f32 / max).max(if *v > 0 { 1.5 } else { 0.0 }), 9.0, (0.0, 0.55, 0.85));
            self.text_at(MARGIN + label_w + track + 6.0, y, 9.0, true, (0.04, 0.12, 0.22), &v.to_string());
        }
    }

    pub fn finish(mut self, title: &str) -> Vec<u8> {
        let n = self.pages.len();
        for i in 0..n {
            let footer = format!("{}  -  page {} / {}", self.footer, i + 1, n);
            let mut buf = format!("0.55 0.6 0.66 rg BT /F1 8 Tf {MARGIN:.2} 28 Td (").into_bytes();
            buf.extend(win_ansi(&footer));
            buf.extend_from_slice(b") Tj ET\n");
            self.pages[i].extend(buf);
        }
        // objects: 1 catalog, 2 pages, 3 F1, 4 F2, 5 info, then (page, content) pairs
        let mut out: Vec<u8> = b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n".to_vec();
        let mut offsets: Vec<usize> = Vec::new();
        let mut obj = |out: &mut Vec<u8>, body: Vec<u8>| {
            offsets.push(out.len());
            out.extend(format!("{} 0 obj\n", offsets.len()).bytes());
            out.extend(body);
            out.extend_from_slice(b"\nendobj\n");
        };
        let kids: Vec<String> = (0..n).map(|i| format!("{} 0 R", 6 + 2 * i)).collect();
        obj(&mut out, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec());
        obj(&mut out, format!("<< /Type /Pages /Kids [{}] /Count {n} >>", kids.join(" ")).into_bytes());
        obj(&mut out, b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".to_vec());
        obj(&mut out, b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>".to_vec());
        let mut info = b"<< /Title (".to_vec();
        info.extend(win_ansi(title));
        info.extend_from_slice(b") /Producer (ARGUS) >>");
        obj(&mut out, info);
        for (i, content) in self.pages.iter().enumerate() {
            obj(
                &mut out,
                format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {W} {H}] /Resources << /Font << /F1 3 0 R /F2 4 0 R >> >> /Contents {} 0 R >>", 7 + 2 * i).into_bytes(),
            );
            let mut body = format!("<< /Length {} >>\nstream\n", content.len()).into_bytes();
            body.extend(content);
            body.extend_from_slice(b"endstream");
            obj(&mut out, body);
        }
        let xref = out.len();
        out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len() + 1).bytes());
        for o in &offsets {
            out.extend(format!("{o:010} 00000 n \n").bytes());
        }
        out.extend(format!("trailer\n<< /Size {} /Root 1 0 R /Info 5 0 R >>\nstartxref\n{xref}\n%%EOF\n", offsets.len() + 1).bytes());
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn produces_a_well_formed_pdf_with_accents_and_parentheses() {
        let mut d = Doc::new("test");
        d.heading("Récits à traiter");
        d.para("Déclaration (officielle) « démenti » — état d'alerte \\ ok", 10.0, false, (0.0, 0.0, 0.0), 0.0);
        for i in 0..120 {
            d.para(&format!("ligne {i} avec du texte assez long pour remplir la page et forcer un changement de page"), 10.0, false, (0.0, 0.0, 0.0), 0.0);
        }
        let pdf = d.finish("Rapport");
        assert!(pdf.starts_with(b"%PDF-1.4") && pdf.ends_with(b"%%EOF\n"));
        let s = String::from_utf8_lossy(&pdf);
        assert!(s.contains("/Count 3") || s.contains("/Count 2"), "several pages expected");
        assert!(pdf.windows(3).any(|w| w == b"D\xe9c"), "é encoded as WinAnsi");
        // the startxref offset must point at the xref table
        let pos: usize = s.rsplit("startxref\n").next().unwrap().lines().next().unwrap().parse().unwrap();
        assert_eq!(&pdf[pos..pos + 4], b"xref");
    }

    #[test]
    fn long_tokens_are_cut() {
        let l = wrap(&"x".repeat(400), 9.0, false, 200.0);
        assert!(l.len() > 1 && l.iter().all(|s| text_width(s, 9.0, false) <= 200.0));
    }
}
