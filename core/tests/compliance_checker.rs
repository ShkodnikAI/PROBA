//! Н1.2 (1.16), ворота «возражающий сайт не наблюдается автоматически»:
//! robots.txt (включая частичные пути), noai, TDM Reservation, rate-лимит,
//! структурный флаг «без авторизации». Фикстуры robots — факты исследования C-1 (29.11.2026).
use std::time::Duration;

use sproba_core::compliance::{
    check, describe_signals, RateLimiter, RobotsRules, Verdict, NO_CREDENTIALS, USER_AGENT,
};

const COPY_AI: &str = "User-agent: *\nDisallow: /\n";
const WRITESONIC: &str = "User-agent: *\nAllow: /\n";
const RYTR: &str = "User-agent: *\nAllow: /\nDisallow: /studio/\nDisallow: /api/\n";
const VSCODE_MARKET: &str = "User-agent: *\nDisallow: /\n";

#[test]
fn objecting_site_is_denied() {
    let r = check("https://copy.ai/pricing", "/pricing", Some(COPY_AI), None);
    assert_eq!(r.verdict, Verdict::Denied);
    assert!(describe_signals(&r.signals).contains("robots.txt"));
    let r2 = check("https://marketplace.visualstudio.com/x", "/x", Some(VSCODE_MARKET), None);
    assert_eq!(r2.verdict, Verdict::Denied);
}

#[test]
fn open_site_is_allowed_without_signals() {
    let r = check("https://writesonic.com/", "/", Some(WRITESONIC), None);
    assert_eq!(r.verdict, Verdict::Allowed);
    assert!(r.signals.is_empty());
    // флаг «без авторизации» структурный (Д1, вариант A)
    assert!(r.no_credentials && NO_CREDENTIALS);
}

#[test]
fn partial_paths_follow_longest_match() {
    let rules = RobotsRules::parse(RYTR);
    assert!(rules.is_allowed("/blog/ai-tools", USER_AGENT));
    assert!(rules.is_allowed("/", USER_AGENT));
    assert!(!rules.is_allowed("/studio/x", USER_AGENT));
    assert!(!rules.is_allowed("/api/y", USER_AGENT));
    // пустой Disallow = разрешено всё
    assert!(RobotsRules::parse("User-agent: *\nDisallow:\n").is_allowed("/any", USER_AGENT));
    // нет групп для нашего агента = разрешено
    assert!(RobotsRules::parse("User-agent: Googlebot\nDisallow: /\n").is_allowed("/x", USER_AGENT));
}

#[test]
fn noai_meta_is_denied() {
    let head = r#"<head><meta name="robots" content="noai, noindex"></head>"#;
    let r = check("https://example.com/", "/", Some(WRITESONIC), Some(head));
    assert_eq!(r.verdict, Verdict::Denied);
    assert!(describe_signals(&r.signals).contains("noai"));
}

#[test]
fn tdm_reservation_is_denied() {
    let head = r#"<head><meta name="tdm-reservation" content="https://example.com/tdm-policy"></head>"#;
    let r = check("https://example.com/", "/", None, Some(head));
    assert_eq!(r.verdict, Verdict::Denied);
    assert!(describe_signals(&r.signals).contains("TDM"));
}

#[test]
fn rate_limiter_is_code_not_memo() {
    let mut rl = RateLimiter::new(Duration::from_secs(2));
    assert!(rl.check("example.com", 1_000).is_ok());
    let e = rl.check("example.com", 1_500).unwrap_err();
    assert_eq!(e.wait_ms, 1_500);
    assert!(rl.check("example.com", 3_000).is_ok());
    assert!(rl.check("other.com", 3_100).is_ok(), "лимит на хост, не глобальный");
    assert_eq!(rl.hits.len(), 3, "журнал частоты ведётся");
}
