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

const SMALL_WORDS: [&str; 13] = [
    "de", "du", "des", "la", "le", "les", "el", "al", "et", "sur", "en", "d", "l",
];

/// Title-case an ALL-CAPS stop name ("BIZERTE" -> "Bizerte"); mixed case is
/// left alone. Mirrors Python `textnorm.pretty`.
pub fn pretty(name: &str) -> String {
    let n = name.trim();
    let letters: Vec<char> = n.chars().filter(|c| c.is_alphabetic()).collect();
    if letters.is_empty() || !letters.iter().all(|c| c.is_uppercase()) {
        return n.to_string();
    }
    let mut out: Vec<String> = Vec::new();
    for (i, w) in n.split(' ').enumerate() {
        let upper = py_isupper(w);
        let short_tag =
            w.chars().count() <= 3 && upper && matches!(w, "TGM" | "RFR" | "RR" | "RN" | "GP");
        if w.chars().any(|c| c.is_numeric()) || short_tag {
            out.push(w.to_string());
        } else if i > 0 && SMALL_WORDS.contains(&w.to_lowercase().as_str()) {
            out.push(w.to_lowercase());
        } else {
            let parts: Vec<String> = w.split('-').map(py_capitalize).collect();
            out.push(parts.join("-"));
        }
    }
    out.join(" ")
}

/// Python `str.isupper`: at least one cased character, and all of them upper.
fn py_isupper(s: &str) -> bool {
    let cased: Vec<char> = s.chars().filter(|c| c.is_alphabetic()).collect();
    !cased.is_empty() && cased.iter().all(|c| c.is_uppercase())
}

/// Python `str.capitalize`: first character upper-case, the rest lower-case.
fn py_capitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        None => String::new(),
        Some(first) => {
            let mut out: String = first.to_uppercase().collect();
            out.extend(chars.flat_map(char::to_lowercase));
            out
        }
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
