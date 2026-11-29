//! Text folding for place search, ported from Python `domain/textnorm.py`.
//! Accent/case/punctuation folding, Arabic mark removal and article stripping.

pub const ARTICLES: [&str; 15] = [
    "la", "le", "les", "el", "al", "l", "de", "du", "des", "d", "ez", "es", "en", "ech", "et",
];

/// Lowercase, accent-free, punctuation-free, single-spaced.
/// Latin diacritics are folded via an explicit map (no external unicode crate);
/// Arabic harakat are removed and variant letters normalised as in Python.
pub fn fold(text: &str) -> String {
    let lower = text.to_lowercase();
    let mut out = String::with_capacity(lower.len());
    for ch in lower.chars() {
        // Arabic diacritics U+0610..U+061A, U+064B..U+065F, U+0670, U+0640
        let cp = ch as u32;
        if (0x0610..=0x061a).contains(&cp)
            || (0x064b..=0x065f).contains(&cp)
            || cp == 0x0670
            || cp == 0x0640
        {
            continue;
        }
        let mapped = match ch {
            'أ' | 'إ' | 'آ' => 'ا', // alef variants -> alef
            'ى' => 'ي',             // alef maqsura -> ya
            'ة' => 'ه',             // teh marbuta -> he
            _ => fold_latin(ch),
        };
        if mapped.is_whitespace() || "-,_/.;:()'’‘`\"".contains(mapped) {
            out.push(' ');
        } else {
            out.push(mapped);
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn fold_latin(ch: char) -> char {
    match ch {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => 'a',
        'ç' => 'c',
        'è' | 'é' | 'ê' | 'ë' => 'e',
        'ì' | 'í' | 'î' | 'ï' => 'i',
        'ñ' => 'n',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' => 'o',
        'ù' | 'ú' | 'û' | 'ü' => 'u',
        'ý' | 'ÿ' => 'y',
        'œ' => 'o',
        _ => ch,
    }
}

pub fn core_tokens(folded: &str) -> Vec<&str> {
    let toks: Vec<&str> = folded.split_whitespace().collect();
    let core: Vec<&str> = toks
        .iter()
        .copied()
        .filter(|t| !ARTICLES.contains(t))
        .collect();
    if core.is_empty() {
        toks
    } else {
        core
    }
}
