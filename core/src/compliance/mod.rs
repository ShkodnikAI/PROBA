//! Н1.2 (1.16): комплаенс-чекер машиночитаемых сигналов (док. 15 §1.2, §5).
//! robots.txt / `noai` / TDM Reservation; rate-лимит — код, а не памятка;
//! отсутствие авторизации — структурный флаг (Д1, вариант A: «учётка — это ворота»).
//! Политика: возражающий сайт не наблюдается автоматически; обход — только явное
//! решение пользователя с записью в журнал (запись против него самого).
use std::collections::HashMap;
use std::time::Duration;

use serde::{Deserialize, Serialize};

/// Флаг «без авторизации»: наблюдение никогда не использует логины, куки, токены.
pub const NO_CREDENTIALS: bool = true;

/// Наш user-agent для проверки robots.txt.
pub const USER_AGENT: &str = "sproba";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Signal {
    RobotsDisallow { path: String },
    NoAiMeta,
    TdmReservation { source: String },
}

impl Signal {
    pub fn describe(&self) -> String {
        match self {
            Self::RobotsDisallow { path } => format!("robots.txt запрещает {path}"),
            Self::NoAiMeta => "мета-тег noai".to_string(),
            Self::TdmReservation { source } => format!("TDM opt-out ({source})"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Verdict {
    Allowed,
    Denied,
}

/// Отчёт проверки: попадает в журнал и в Legal posture (док. 15 §5, пункт 1.16).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ComplianceReport {
    pub url: String,
    pub verdict: Verdict,
    pub no_credentials: bool,
    pub checked_at: i64,
    pub signals: Vec<Signal>,
}

struct RobotGroup {
    agents: Vec<String>,
    rules: Vec<(bool, String)>, // (allow?, path)
}

/// Минимальный разбор robots.txt: группы user-agent, правила Allow/Disallow.
pub struct RobotsRules {
    groups: Vec<RobotGroup>,
}

impl RobotsRules {
    pub fn parse(text: &str) -> Self {
        let mut groups: Vec<RobotGroup> = Vec::new();
        let mut cur: Option<RobotGroup> = None;
        for raw in text.lines() {
            let line = raw.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            let Some((key, val)) = line.split_once(':') else { continue };
            let key = key.trim().to_ascii_lowercase();
            let val = val.trim().to_string();
            match key.as_str() {
                "user-agent" => {
                    if let Some(g) = cur.as_mut() {
                        if !g.rules.is_empty() {
                            let finished = std::mem::replace(
                                g,
                                RobotGroup { agents: Vec::new(), rules: Vec::new() },
                            );
                            groups.push(finished);
                        }
                    }
                    let g = cur.get_or_insert_with(|| RobotGroup {
                        agents: Vec::new(),
                        rules: Vec::new(),
                    });
                    g.agents.push(val.to_ascii_lowercase());
                }
                "disallow" => {
                    if let Some(g) = cur.as_mut() {
                        g.rules.push((false, val));
                    }
                }
                "allow" => {
                    if let Some(g) = cur.as_mut() {
                        g.rules.push((true, val));
                    }
                }
                _ => {}
            }
        }
        if let Some(g) = cur {
            groups.push(g);
        }
        Self { groups }
    }

    /// Вердикт для пути: более специфичная группа агента важнее `*`;
    /// внутри группы — самое длинное совпадение пути; пустой Disallow = всё разрешено;
    /// нет подходящей группы = разрешено (роботс не ограничивает).
    pub fn is_allowed(&self, path: &str, ua: &str) -> bool {
        let ua = ua.to_ascii_lowercase();
        let mut best: Option<&RobotGroup> = None;
        let mut best_specific = false;
        for g in &self.groups {
            let specific = g.agents.iter().any(|a| a != "*" && ua.starts_with(a.as_str()));
            let wildcard = g.agents.iter().any(|a| a == "*");
            if specific && !best_specific {
                best = Some(g);
                best_specific = true;
            } else if wildcard && best.is_none() {
                best = Some(g);
            }
        }
        let Some(g) = best else { return true };
        let mut matched: Option<(usize, bool)> = None;
        for (allow, p) in &g.rules {
            if p.is_empty() {
                continue;
            }
            if path.starts_with(p.as_str()) && matched.map_or(true, |(l, _)| p.len() > l) {
                matched = Some((p.len(), *allow));
            }
        }
        matched.map_or(true, |(_, allow)| allow)
    }
}

fn attr(tag: &str, key: &str) -> Option<String> {
    for q in ['"', '\''] {
        let pat = format!("{key}={q}");
        if let Some(i) = tag.find(&pat) {
            let v = &tag[i + pat.len()..];
            if let Some(j) = v.find(q) {
                return Some(v[..j].to_string());
            }
        }
    }
    None
}

/// Сигналы в HTML: `noai` в мета-теге robots и TDM Reservation Protocol.
pub fn scan_html_signals(html: &str) -> Vec<Signal> {
    let mut out = Vec::new();
    let lower = html.to_ascii_lowercase();
    let mut rest = lower.as_str();
    while let Some(start) = rest.find("<meta") {
        let after = &rest[start..];
        let end = after.find('>').unwrap_or(after.len());
        let tag = &after[..end];
        rest = &after[end.min(after.len())..];
        let name = attr(tag, "name");
        let content = attr(tag, "content").unwrap_or_default();
        match name.as_deref() {
            Some("robots") => {
                if content.split([',', ' ']).any(|t| t == "noai") {
                    out.push(Signal::NoAiMeta);
                }
            }
            Some("tdm-reservation") => out.push(Signal::TdmReservation {
                source: "meta tdm-reservation".to_string(),
            }),
            _ => {}
        }
    }
    out
}

/// Итоговая проверка цели по URL: robots.txt для пути + сигналы HTML-головы.
pub fn check(
    url: &str,
    path: &str,
    robots_txt: Option<&str>,
    html_head: Option<&str>,
) -> ComplianceReport {
    let mut signals = Vec::new();
    if let Some(txt) = robots_txt {
        let rules = RobotsRules::parse(txt);
        if !rules.is_allowed(path, USER_AGENT) {
            signals.push(Signal::RobotsDisallow { path: path.to_string() });
        }
    }
    if let Some(head) = html_head {
        signals.extend(scan_html_signals(head));
    }
    ComplianceReport {
        url: url.to_string(),
        verdict: if signals.is_empty() { Verdict::Allowed } else { Verdict::Denied },
        no_credentials: NO_CREDENTIALS,
        checked_at: crate::project::Project::now_unix(),
        signals,
    }
}

pub fn describe_signals(signals: &[Signal]) -> String {
    signals
        .iter()
        .map(Signal::describe)
        .collect::<Vec<_>>()
        .join("; ")
}

/// Rate-лимит как код: минимальный интервал на хост + журнал частоты (док. 15 §2, слой 3).
pub struct RateLimiter {
    min_interval_ms: u64,
    last: HashMap<String, i64>,
    /// Журнал частоты: (хост, метка времени мс) по каждому разрешённому запросу.
    pub hits: Vec<(String, i64)>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct TooSoon {
    pub wait_ms: u64,
}

impl RateLimiter {
    pub fn new(min_interval: Duration) -> Self {
        Self {
            min_interval_ms: min_interval.as_millis() as u64,
            last: HashMap::new(),
            hits: Vec::new(),
        }
    }

    pub fn check(&mut self, host: &str, now_ms: i64) -> Result<(), TooSoon> {
        if let Some(prev) = self.last.get(host) {
            let elapsed = now_ms - prev;
            if elapsed < self.min_interval_ms as i64 {
                return Err(TooSoon { wait_ms: (self.min_interval_ms as i64 - elapsed) as u64 });
            }
        }
        self.last.insert(host.to_string(), now_ms);
        self.hits.push((host.to_string(), now_ms));
        Ok(())
    }
}
