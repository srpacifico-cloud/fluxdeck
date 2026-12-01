//! Leitura e escrita de legendas (SRT/VTT) e proteção da formatação durante a tradução.

#[derive(Clone, Debug, PartialEq)]
pub struct Cue {
    pub start: String,
    pub end: String,
    pub text: String,
}

pub(crate) fn fix_ms(s: &str) -> String {
    let (sec, ms) = s.split_once(',').unwrap_or((s, "0"));
    format!("{:0>2},{:0<3}", sec, &ms[..ms.len().min(3)])
}

pub(crate) fn norm_time(t: &str) -> String {
    let t = t.replace('.', ",");
    let p: Vec<&str> = t.split(':').collect();
    match p.len() {
        3 => format!("{:0>2}:{:0>2}:{}", p[0], p[1], fix_ms(p[2])),
        2 => format!("00:{:0>2}:{}", p[0], fix_ms(p[1])),
        _ => String::new(),
    }
}

/// Lê SRT ou WebVTT. Blocos sem "-->" (cabeçalho WEBVTT, NOTE, STYLE) são ignorados.
pub fn parse(raw: &str) -> Vec<Cue> {
    let raw = raw.trim_start_matches('\u{feff}').replace("\r\n", "\n").replace('\r', "\n");
    let mut cues = vec![];
    for block in raw.split("\n\n") {
        let lines: Vec<&str> = block.lines().collect();
        let Some(ti) = lines.iter().position(|l| l.contains("-->")) else { continue };
        let Some((s, rest)) = lines[ti].split_once("-->") else { continue };
        let start = norm_time(s.trim());
        let end = norm_time(rest.split_whitespace().next().unwrap_or(""));
        if start.is_empty() || end.is_empty() {
            continue;
        }
        let text = lines[ti + 1..].join("\n").trim().to_string();
        if !text.is_empty() {
            cues.push(Cue { start, end, text });
        }
    }
    cues
}

pub fn to_srt(cues: &[Cue], texts: &[String]) -> String {
    let mut out = String::new();
    for (i, (c, t)) in cues.iter().zip(texts).enumerate() {
        out.push_str(&format!("{}\n{} --> {}\n{}\n\n", i + 1, c.start, c.end, t));
    }
    out
}

/// Texto "limpo" para traduzir: sem tags, numa linha só; guarda o que precisa voltar depois.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Prep {
    pub text: String,
    pub italic: bool,
    pub dialog: bool,
    pub an: String,
}

pub fn prep(text: &str) -> Prep {
    let t = text.trim();
    let an = if t.starts_with("{\\an") { t.split('}').next().map(|x| format!("{x}}}")).unwrap_or_default() } else { String::new() };
    let lines: Vec<&str> = t.lines().collect();
    let dialog = lines.len() >= 2 && lines.iter().all(|l| l.trim_start_matches(['<', 'i', '>', ' ']).starts_with('-'));
    let italic = t.starts_with("<i>") && t.trim_end().ends_with("</i>");
    let (mut out, mut depth_tag, mut depth_brace) = (String::new(), 0u32, 0u32);
    for ch in t.chars() {
        match ch {
            '<' => depth_tag += 1,
            '>' if depth_tag > 0 => depth_tag -= 1,
            '{' => depth_brace += 1,
            '}' if depth_brace > 0 => depth_brace -= 1,
            _ if depth_tag == 0 && depth_brace == 0 => out.push(if ch == '\n' { ' ' } else { ch }),
            _ => {}
        }
    }
    let text = out.split_whitespace().collect::<Vec<_>>().join(" ");
    Prep { text, italic, dialog, an }
}

pub(crate) fn wrap(text: &str, max: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= max {
        return text.to_string();
    }
    let mid = chars.len() / 2;
    let mut best = None;
    'outer: for d in 0..chars.len() {
        for i in [mid.saturating_sub(d), mid + d] {
            if i > 0 && i < chars.len() && chars[i] == ' ' {
                best = Some(i);
                break 'outer;
            }
        }
    }
    match best {
        Some(i) => format!("{}\n{}", chars[..i].iter().collect::<String>().trim(), chars[i + 1..].iter().collect::<String>().trim()),
        None => text.to_string(),
    }
}

/// Devolve ao texto traduzido a formatação original (itálico, posição, diálogo com travessão) e quebra em até 2 linhas.
pub fn post(translated: &str, p: &Prep) -> String {
    let t = translated.trim();
    let mut s = if p.dialog && t.contains(" - ") {
        let parts: Vec<&str> = t.split(" - ").collect();
        let first = parts[0].trim_start_matches('-').trim();
        std::iter::once(format!("- {first}")).chain(parts[1..].iter().map(|x| format!("- {}", x.trim()))).collect::<Vec<_>>().join("\n")
    } else {
        wrap(t, 42)
    };
    if p.italic {
        s = s.lines().map(|l| format!("<i>{l}</i>")).collect::<Vec<_>>().join("\n");
    }
    format!("{}{}", p.an, s)
}
