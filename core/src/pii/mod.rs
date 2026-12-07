//! Н1.3 (1.4, расширение): PII-редакция захватов ПО УМОЛЧАНИЮ (док. 15 §1.3, §2 слой 4).
//! Детерминированное маскирование в текстах: e-mail, телефоны с «+», длинные
//! цифровые номера (карты), IPv4, @-упоминания. Применяется хранилищем доказательств
//! ко всем текстовым полезным нагрузкам — структурно, а не по соглашению.
//! Честные границы: локальные короткие номера (7–9 цифр без «+»), имена и лица на
//! изображениях не маскируются — изображения идут через визуальный контур (Н1.7).
use std::fmt;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PiiKind {
    Email,
    Phone,
    Card,
    Ipv4,
    Handle,
}

impl fmt::Display for PiiKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            Self::Email => "email",
            Self::Phone => "phone",
            Self::Card => "card",
            Self::Ipv4 => "ipv4",
            Self::Handle => "handle",
        };
        f.write_str(s)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RedactionReport {
    pub text: String,
    pub counts: Vec<(PiiKind, usize)>,
    pub total: usize,
}

impl RedactionReport {
    pub fn describe(&self) -> String {
        if self.total == 0 {
            return "PII не обнаружен".to_string();
        }
        self.counts
            .iter()
            .map(|(k, n)| format!("{k}:{n}"))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// Маскирование по умолчанию: вход — произвольный текст, выход — текст, в котором
/// совпадения заменены на `[PII:<вид>]`. Повторный прогон идемпотентен.
pub fn redact(text: &str) -> RedactionReport {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut counts: Vec<(PiiKind, usize)> = Vec::new();
    let mut total = 0usize;
    let mut i = 0usize;
    let mask = |out: &mut String, counts: &mut Vec<(PiiKind, usize)>, total: &mut usize, kind: PiiKind| {
        out.push_str(&format!("[PII:{kind}]"));
        if let Some(slot) = counts.iter_mut().find(|(k, _)| *k == kind) {
            slot.1 += 1;
        } else {
            counts.push((kind, 1));
        }
        *total += 1;
    };

    while i < chars.len() {
        let c = chars[i];
        // 1. Телефон, начинающийся с «+»: цифры, пробелы, скобки, дефисы, точки.
        if c == '+' {
            let mut j = i + 1;
            let mut digits = 0usize;
            while j < chars.len() {
                let ch = chars[j];
                if ch.is_ascii_digit() {
                    digits += 1;
                    j += 1;
                } else if (ch == ' ' || ch == '-' || ch == '(' || ch == ')' || ch == '.') && digits > 0 {
                    // разделитель допускается, только если за ним снова цифра
                    let mut k = j;
                    while k < chars.len() && (chars[k] == ' ' || chars[k] == '-' || chars[k] == '(' || chars[k] == ')' || chars[k] == '.') {
                        k += 1;
                    }
                    if k < chars.len() && chars[k].is_ascii_digit() && digits < 15 {
                        j = k;
                    } else {
                        break;
                    }
                } else {
                    break;
                }
            }
            if digits >= 7 {
                mask(&mut out, &mut counts, &mut total, PiiKind::Phone);
                i = j;
                continue;
            }
        }
        // 2. Цифровой блок: карта (13–19), телефон (10–12), иначе IPv4-проверка.
        if c.is_ascii_digit() {
            let mut j = i;
            while j < chars.len() && chars[j].is_ascii_digit() {
                j += 1;
            }
            let len = j - i;
            if (13..=19).contains(&len) {
                mask(&mut out, &mut counts, &mut total, PiiKind::Card);
                i = j;
                continue;
            }
            if (10..=12).contains(&len) {
                mask(&mut out, &mut counts, &mut total, PiiKind::Phone);
                i = j;
                continue;
            }
            // IPv4: четыре октета через точку
            if len <= 3 && matches!(chars.get(j), Some('.')) {
                if let Some(end) = try_ipv4(&chars, i) {
                    mask(&mut out, &mut counts, &mut total, PiiKind::Ipv4);
                    i = end;
                    continue;
                }
            }
        }
        // 3. E-mail / @-упоминание.
        if c == '@' {
            // локальная часть влево
            let mut start = i;
            while start > 0 {
                let p = chars[start - 1];
                if p.is_ascii_alphanumeric() || matches!(p, '.' | '_' | '%' | '+' | '-') {
                    start -= 1;
                } else {
                    break;
                }
            }
            // домен вправо
            let mut j = i + 1;
            let mut dots = 0usize;
            while j < chars.len() && (chars[j].is_ascii_alphanumeric() || chars[j] == '-' || chars[j] == '.') {
                if chars[j] == '.' {
                    dots += 1;
                }
                j += 1;
            }
            // домен не должен заканчиваться точкой/дефисом
            while j > i + 1 && (chars[j - 1] == '.' || chars[j - 1] == '-') {
                j -= 1;
                if chars[j] == '.' {
                    dots -= 1;
                }
            }
            if i > start && dots >= 1 && j > i + 1 {
                mask(&mut out, &mut counts, &mut total, PiiKind::Email);
                i = j;
                continue;
            }
            // иначе — @-упоминание
            let mut h = i + 1;
            while h < chars.len() && (chars[h].is_ascii_alphanumeric() || chars[h] == '_') {
                h += 1;
            }
            if h > i + 1 {
                mask(&mut out, &mut counts, &mut total, PiiKind::Handle);
                i = h;
                continue;
            }
        }
        out.push(c);
        i += 1;
    }
    RedactionReport { text: out, counts, total }
}

fn try_ipv4(chars: &[char], start: usize) -> Option<usize> {
    let mut i = start;
    let mut octets = 0usize;
    loop {
        let mut j = i;
        while j < chars.len() && chars[j].is_ascii_digit() {
            j += 1;
        }
        if j == i || j - i > 3 {
            return None;
        }
        let val: u32 = chars[i..j].iter().collect::<String>().parse().ok()?;
        if val > 255 {
            return None;
        }
        octets += 1;
        i = j;
        if octets == 4 {
            // после последнего октета не должно быть ещё одной цифры/точки
            if matches!(chars.get(i), Some('.') | Some('0'..='9')) {
                return None;
            }
            return Some(i);
        }
        if chars.get(i) != Some(&'.') {
            return None;
        }
        i += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_all_kinds() {
        let r = redact("Пишите на ivan@example.com или @shkodnik, тел +375 29 123-45-67, карта 4111111111111111, сервер 192.168.0.1");
        assert!(r.text.contains("[PII:email]"));
        assert!(r.text.contains("[PII:handle]"));
        assert!(r.text.contains("[PII:phone]"));
        assert!(r.text.contains("[PII:card]"));
        assert!(r.text.contains("[PII:ipv4]"));
        assert!(!r.text.contains("ivan@example.com"));
        assert!(!r.text.contains("123-45-67"));
        assert_eq!(r.total, 5);
    }

    #[test]
    fn idempotent() {
        let once = redact("a@b.co +79991234567").text;
        assert_eq!(redact(&once).text, once);
        assert_eq!(redact(&once).total, 0);
    }

    #[test]
    fn clean_text_untouched() {
        let t = "Цены: $19/мес, 3 категории, версия 0.3.0, раздел changelog";
        let r = redact(t);
        assert_eq!(r.text, t);
        assert_eq!(r.total, 0);
        assert_eq!(r.describe(), "PII не обнаружен");
    }
}
