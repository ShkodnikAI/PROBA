//! Н1.3 (1.15): коллектор публичных текстовых источников цели (док. 02, п. 1.15).
//! Посевной список разделов (корень, pricing, changelog, blog, docs, whats-new);
//! сбор — через абстракцию `Fetch`: живой контур идёт browser-toolset'ом движка
//! (свой оркестратор: HTTP-инструмента в чистой комнате у движка нет), тесты —
//! фикстуры. Перед первым запросом — комплаенс-ворота Н1.2, между запросами —
//! rate-лимит. Заявленная иерархия фич (заголовки) извлекается в хранилище
//! доказательств с URL и датой.
use std::collections::HashMap;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::adapter::{AdapterError, EngineAdapter};
use crate::compliance::{RateLimiter, Verdict};
use crate::evidence::{EvidenceStore, PayloadKind};
use crate::project::Project;
use crate::targets::TargetRecord;

/// Посевной список разделов цели (док. 02, п. 1.15).
pub const SEED_SECTIONS: [&str; 6] = ["", "pricing", "changelog", "blog", "docs", "whats-new"];

/// Надёжность метода «заявленная функциональность»: цель пишет о себе сама —
/// это свидетельство, а не наблюдение (док. 06 §2.5).
pub const DECLARED_RELIABILITY: f32 = 0.6;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutlineNode {
    pub level: u8,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutlinePayload {
    pub url: String,
    pub section: String,
    pub fetched_at: i64,
    pub nodes: Vec<OutlineNode>,
}

#[derive(Debug)]
pub enum FetchError {
    NotFound,
    Other(String),
}

/// Страница, полученная от источника. `text` — видимый текст/разметка заголовков.
pub struct FetchedPage {
    pub url: String,
    pub fetched_at: i64,
    pub text: String,
}

pub trait Fetch {
    fn fetch(&mut self, url: &str) -> Result<FetchedPage, FetchError>;
}

fn now_unix() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// Офлайн-фикстура для тестов и воспроизводимых прогонов.
pub struct FixtureFetch {
    pages: HashMap<String, String>,
}

impl FixtureFetch {
    pub fn new() -> Self {
        Self { pages: HashMap::new() }
    }
    pub fn add(&mut self, url: &str, text: &str) {
        self.pages.insert(url.to_string(), text.to_string());
    }
}

impl Default for FixtureFetch {
    fn default() -> Self {
        Self::new()
    }
}

impl Fetch for FixtureFetch {
    fn fetch(&mut self, url: &str) -> Result<FetchedPage, FetchError> {
        match self.pages.get(url) {
            Some(text) => Ok(FetchedPage { url: url.to_string(), fetched_at: now_unix(), text: text.clone() }),
            None => Err(FetchError::NotFound),
        }
    }
}

/// Живой контур: движок чистой комнаты, toolset `browser` (22 инструмента,
/// включается `enable_toolset`). ВНИМАНИЕ: путь не покрыт CI-тестами — требует
/// сеть и chromium; проверяется живым прогоном Н1.8, честная граница записывается
/// в ограничения каждой записи.
pub struct EngineFetch<'a> {
    pub adapter: &'a mut EngineAdapter,
    enabled: bool,
}

impl<'a> EngineFetch<'a> {
    pub fn new(adapter: &'a mut EngineAdapter) -> Self {
        Self { adapter, enabled: false }
    }
}

impl Fetch for EngineFetch<'_> {
    fn fetch(&mut self, url: &str) -> Result<FetchedPage, FetchError> {
        if !self.enabled {
            self.adapter
                .call_tool("enable_toolset", &json!({"id": "browser"}))
                .map_err(|e| FetchError::Other(e.to_string()))?;
            self.enabled = true;
        }
        let resp = self
            .adapter
            .call_tool("web_page_show", &json!({"url": url}))
            .map_err(|e| FetchError::Other(e.to_string()))?;
        let text = resp
            .get("content")
            .and_then(|c| c.get(0))
            .and_then(|t| t.get("text"))
            .and_then(|t| t.as_str())
            .ok_or_else(|| FetchError::Other("нет текста в ответе движка".into()))?
            .to_string();
        Ok(FetchedPage { url: url.to_string(), fetched_at: now_unix(), text })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CollectedPage {
    pub url: String,
    pub section: String,
    pub evidence_id: u64,
    pub nodes: usize,
}

pub struct Collector<'a> {
    store: &'a EvidenceStore,
    limiter: RateLimiter,
}

impl<'a> Collector<'a> {
    pub fn new(store: &'a EvidenceStore, min_interval: Duration) -> Self {
        Self { store, limiter: RateLimiter::new(min_interval) }
    }

    /// Сбор цели: только Url; комплаенс-отчёт обязателен, возражающая цель без
    /// явного решения пользователя (Н1.2) не собирается вообще.
    pub fn collect_target<F: Fetch>(
        &mut self,
        target: &TargetRecord,
        fetcher: &mut F,
    ) -> Result<Vec<CollectedPage>, AdapterError> {
        use crate::targets::TargetKind;
        if target.kind != TargetKind::Url {
            return Err(AdapterError::Project(format!(
                "коллектор 1.15 работает с Url-целями, дан {:?}",
                target.kind
            )));
        }
        let report = target.compliance.as_ref().ok_or_else(|| {
            AdapterError::Compliance("цель без комплаенс-отчёта не собирается (Н1.2, шаг 3)".into())
        })?;
        if report.verdict == Verdict::Denied && target.override_note.is_none() {
            return Err(AdapterError::Compliance(format!(
                "цель {} возражает против наблюдения: автоматический сбор запрещён",
                target.identifier
            )));
        }
        let base = target.identifier.trim_end_matches('/');
        let host = url_host(base);
        let mut out = Vec::new();
        for section in SEED_SECTIONS {
            let url = if section.is_empty() {
                format!("{base}/")
            } else {
                format!("{base}/{section}")
            };
            // rate-лимит как код: до запроса, а не памяткой после
            let now_ms = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_millis() as i64)
                .unwrap_or(0);
            if let Err(too_soon) = self.limiter.check(host, now_ms) {
                return Err(AdapterError::Compliance(format!(
                    "rate-лимит: подождите {} мс перед запросом {host}",
                    too_soon.wait_ms
                )));
            }
            let page = match fetcher.fetch(&url) {
                Ok(p) => p,
                Err(FetchError::NotFound) => continue, // раздела нет — честно пропускаем
                Err(FetchError::Other(e)) => {
                    return Err(AdapterError::Compliance(format!("сбор {url}: {e}")))
                }
            };
            // PII-редакция по умолчанию (док. 15 слой 4): недоверенный текст
            // страницы маскируется ДО извлечения иерархии и записи в хранилище.
            let red = crate::pii::redact(&page.text);
            if red.total > 0 {
                self.store.journal(
                    "pii_redaction",
                    &format!("collector url={} замаскировано {}", page.url, red.describe()),
                )?;
            }
            let nodes = extract_outline(&red.text);
            let payload = OutlinePayload {
                url: page.url.clone(),
                section: section.to_string(),
                fetched_at: page.fetched_at,
                nodes: nodes.clone(),
            };
            let bytes = serde_json::to_vec(&payload)
                .map_err(|e| AdapterError::Evidence(e.to_string()))?;
            let rec = self.store.add(
                "collector-1.15",
                &target.id,
                &target.version,
                DECLARED_RELIABILITY,
                &[
                    "заявленная функциональность: слова цели о себе, не проверенные наблюдением".into(),
                    "живой контур (browser-toolset) вне CI не проверялся, если сбор шёл из фикстур".into(),
                    "PII-редакция применена хранилищем по умолчанию".into(),
                ],
                PayloadKind::Outline,
                &bytes,
            )?;
            let id = rec
                .ext_id
                .strip_prefix("EV-")
                .and_then(|n| n.parse::<u64>().ok())
                .unwrap_or(0);
            out.push(CollectedPage {
                url: page.url,
                section: section.to_string(),
                evidence_id: id,
                nodes: nodes.len(),
            });
        }
        Ok(out)
    }
}

fn url_host(url: &str) -> &str {
    let after_scheme = url.split_once("://").map(|(_, rest)| rest).unwrap_or(url);
    after_scheme.split(['/', '?', '#']).next().unwrap_or(after_scheme)
}

/// Иерархия заголовков: markdown (`#`…`######`) и HTML (`<h1>`…`<h4>`).
pub fn extract_outline(text: &str) -> Vec<OutlineNode> {
    let mut out = Vec::new();
    for line in text.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix('#') {
            let level = 1 + rest.chars().take_while(|c| *c == '#').count();
            let title = rest.trim_start_matches('#').trim().to_string();
            if level <= 6 && !title.is_empty() {
                out.push(OutlineNode { level: level as u8, title });
            }
            continue;
        }
        let lower = t.to_ascii_lowercase();
        for lvl in 1..=4u8 {
            let open = format!("<h{lvl}");
            let close = format!("</h{lvl}>");
            if lower.starts_with(&open) {
                if let Some(end) = lower.find(&close) {
                    let inner = &t[t.to_ascii_lowercase().find('>').map(|p| p + 1).unwrap_or(0)..end];
                    let title = strip_tags(inner).trim().to_string();
                    if !title.is_empty() {
                        out.push(OutlineNode { level: lvl, title });
                    }
                }
                break;
            }
        }
    }
    out
}

fn strip_tags(s: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out
}

/// Проект + цели — удобный вход для будущих оркестраторов (Н1.7).
pub fn url_targets(project: &Project) -> Result<Vec<TargetRecord>, AdapterError> {
    use crate::targets::{all, TargetKind};
    Ok(all(project)?.into_iter().filter(|t| t.kind == TargetKind::Url).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outline_markdown_and_html() {
        let md = "# pricing\n## Free tier\n### Export CSV\ntext";
        let nodes = extract_outline(md);
        assert_eq!(nodes.len(), 3);
        assert_eq!(nodes[0], OutlineNode { level: 1, title: "pricing".into() });
        assert_eq!(nodes[2].level, 3);
        let html = "<h2><a href='/x'>Changelog</a></h2>";
        let h = extract_outline(html);
        assert_eq!(h, vec![OutlineNode { level: 2, title: "Changelog".into() }]);
    }

    #[test]
    fn host_parsing() {
        assert_eq!(url_host("https://rytr.me/pricing"), "rytr.me");
        assert_eq!(url_host("https://example.com"), "example.com");
    }
}
