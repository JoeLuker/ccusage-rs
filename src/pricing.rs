//! Anthropic first-party API list prices, US dollars per million tokens.
//!
//! One row per exact model id, every rate written out: cache multipliers
//! are NOT uniform (cache reads are 0.025x input on Fable and Mythos 5.1 and
//! 5.2, 0.05x on Opus and Sonnet 5.5 and 5.6, and 0.1x on the others), so
//! deriving rates from input price is wrong.
//! A model id that is not in the table is unpriced, never matched to an
//! older sibling: a point release can change price (Opus 5.5 is $4/$20,
//! Opus 5 is $5/$25). Callers must surface unpriced usage.
//!
//! Dated ids (`claude-haiku-4-5-20251001`) price as their undated id.
//! Fast-mode rows are the documented fast input/output prices with the
//! standard cache multipliers applied on top, per the pricing page.
//!
//! Read on 2026-12-24. Two prices were no longer on the page at that reading
//! and are kept as read on 2026-10-01, for records of past calls: Opus 4.8
//! fast mode and Claude 3.5 Haiku.
//!
//! Not modelled: the Batch API discount (50%) and the US-only inference
//! multiplier (1.1x).

use crate::usage::{Billed, Speed, Tokens};
use serde::Serialize;

/// Where every row below was read from, and when.
pub const SOURCE: &str = "https://platform.claude.com/docs/en/about-claude/pricing";
pub const VERIFIED: &str = "2026-12-24";

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Price {
    pub input: f64,
    pub write_5m: f64,
    pub write_1h: f64,
    pub read: f64,
    pub output: f64,
}

const fn p(input: f64, write_5m: f64, write_1h: f64, read: f64, output: f64) -> Price {
    Price { input, write_5m, write_1h, read, output }
}

struct Row {
    id: &'static str,
    standard: Price,
    fast: Option<Price>,
}

const ROWS: &[Row] = &[
    Row { id: "claude-fable-5-2", standard: p(8.0, 10.0, 16.0, 0.2, 40.0), fast: Some(p(16.0, 20.0, 32.0, 0.4, 80.0)) },
    Row { id: "claude-mythos-5-2", standard: p(8.0, 10.0, 16.0, 0.2, 40.0), fast: Some(p(16.0, 20.0, 32.0, 0.4, 80.0)) },
    Row { id: "claude-fable-5-1", standard: p(10.0, 12.5, 20.0, 0.25, 50.0), fast: None },
    Row { id: "claude-mythos-5-1", standard: p(10.0, 12.5, 20.0, 0.25, 50.0), fast: None },
    Row { id: "claude-fable-5", standard: p(10.0, 12.5, 20.0, 1.0, 50.0), fast: None },
    Row { id: "claude-mythos-5", standard: p(10.0, 12.5, 20.0, 1.0, 50.0), fast: None },
    // Opus 5.6 fast mode is published for Claude on Google Cloud, not for the
    // Claude API.
    Row { id: "claude-opus-5-6", standard: p(4.0, 5.0, 8.0, 0.2, 20.0), fast: Some(p(8.0, 10.0, 16.0, 0.4, 40.0)) },
    Row { id: "claude-opus-5-5", standard: p(4.0, 5.0, 8.0, 0.2, 20.0), fast: Some(p(8.0, 10.0, 16.0, 0.4, 40.0)) },
    Row { id: "claude-opus-5", standard: p(5.0, 6.25, 10.0, 0.5, 25.0), fast: Some(p(10.0, 12.5, 20.0, 1.0, 50.0)) },
    Row { id: "claude-opus-4-8", standard: p(5.0, 6.25, 10.0, 0.5, 25.0), fast: Some(p(10.0, 12.5, 20.0, 1.0, 50.0)) },
    Row { id: "claude-opus-4-7", standard: p(5.0, 6.25, 10.0, 0.5, 25.0), fast: None },
    Row { id: "claude-opus-4-6", standard: p(5.0, 6.25, 10.0, 0.5, 25.0), fast: None },
    Row { id: "claude-opus-4-5", standard: p(5.0, 6.25, 10.0, 0.5, 25.0), fast: None },
    Row { id: "claude-opus-4-1", standard: p(15.0, 18.75, 30.0, 1.5, 75.0), fast: None },
    Row { id: "claude-opus-4", standard: p(15.0, 18.75, 30.0, 1.5, 75.0), fast: None },
    Row { id: "claude-sonnet-5-6", standard: p(2.0, 2.5, 4.0, 0.1, 10.0), fast: None },
    Row { id: "claude-sonnet-5-5", standard: p(2.0, 2.5, 4.0, 0.1, 10.0), fast: None },
    Row { id: "claude-sonnet-5", standard: p(2.0, 2.5, 4.0, 0.2, 10.0), fast: None },
    Row { id: "claude-sonnet-4-6", standard: p(3.0, 3.75, 6.0, 0.3, 15.0), fast: None },
    Row { id: "claude-sonnet-4-5", standard: p(3.0, 3.75, 6.0, 0.3, 15.0), fast: None },
    Row { id: "claude-sonnet-4", standard: p(3.0, 3.75, 6.0, 0.3, 15.0), fast: None },
    Row { id: "claude-haiku-5-5", standard: p(0.10, 0.125, 0.20, 0.01, 0.50), fast: None },
    Row { id: "claude-haiku-4-5", standard: p(1.0, 1.25, 2.0, 0.1, 5.0), fast: None },
    Row { id: "claude-3-5-haiku", standard: p(0.8, 1.0, 1.6, 0.08, 4.0), fast: None },
];

/// Prompts over the threshold bill every token at these rates instead of the
/// row's standard rates. The threshold is `Tokens::context()`: uncached input,
/// cache writes and cache reads together. Published on the same pricing page
/// as the rows above, under Haiku 5.5 "for prompts over 100,000 tokens".
const LONG_CONTEXT: &[(&str, u64, Price)] = &[
    ("claude-haiku-5-5", 100_000, p(0.50, 0.625, 1.0, 0.05, 2.50)),
];

/// `claude-haiku-4-5-20251001` -> `claude-haiku-4-5`.
fn undated(model: &str) -> &str {
    match model.rsplit_once('-') {
        Some((head, tail)) if tail.len() == 8 && tail.bytes().all(|b| b.is_ascii_digit()) => head,
        _ => model,
    }
}

/// The rates one call bills at, or None when the model or speed is not in
/// the table.
pub fn price(model: &str, speed: &Speed) -> Option<Price> {
    let id = undated(model);
    let row = ROWS.iter().find(|row| row.id == id)?;
    match speed {
        Speed::Standard => Some(row.standard),
        Speed::Fast => row.fast,
        Speed::Other(_) => None,
    }
}

/// Dollars per token category.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct Dollars {
    pub input: f64,
    pub output: f64,
    pub write_5m: f64,
    pub write_1h: f64,
    pub read: f64,
}

impl Dollars {
    pub fn total(&self) -> f64 {
        self.input + self.output + self.write_5m + self.write_1h + self.read
    }

    pub fn add(&mut self, other: &Dollars) {
        self.input += other.input;
        self.output += other.output;
        self.write_5m += other.write_5m;
        self.write_1h += other.write_1h;
        self.read += other.read;
    }
}

impl Price {
    pub fn dollars(&self, tokens: &Tokens) -> Dollars {
        let per = |n: u64, rate: f64| n as f64 * rate / 1_000_000.0;
        Dollars {
            input: per(tokens.input, self.input),
            output: per(tokens.output, self.output),
            write_5m: per(tokens.write_5m, self.write_5m),
            write_1h: per(tokens.write_1h, self.write_1h),
            read: per(tokens.read, self.read),
        }
    }
}

/// What one call cost, or None when it cannot be priced.
pub fn cost(model: &str, billed: &Billed) -> Option<Dollars> {
    let id = undated(model);
    let over = LONG_CONTEXT
        .iter()
        .find(|(m, threshold, _)| *m == id && billed.tokens.context() > *threshold)
        .map(|(_, _, rate)| *rate);
    over.or_else(|| price(model, &billed.speed)).map(|p| p.dollars(&billed.tokens))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_id_seen_in_the_estate_corpus_prices() {
        // The model ids present in ~/.claude/projects on 2026-10-01.
        for id in [
            "claude-sonnet-5", "claude-opus-5", "claude-opus-4-8", "claude-opus-4-6",
            "claude-opus-4-7", "claude-fable-5", "claude-opus-5-5", "claude-fable-5-1",
            "claude-haiku-4-5-20251001", "claude-sonnet-4-6", "claude-sonnet-5-5",
            "claude-opus-4-5-20251101", "claude-sonnet-4-5-20250929",
        ] {
            assert!(price(id, &Speed::Standard).is_some(), "{id} unpriced");
        }
    }

    #[test]
    fn point_releases_do_not_inherit_their_predecessor() {
        assert_eq!(price("claude-opus-5-5", &Speed::Standard).unwrap().input, 4.0);
        assert_eq!(price("claude-opus-5", &Speed::Standard).unwrap().input, 5.0);
        assert_eq!(price("claude-fable-5-1", &Speed::Standard).unwrap().read, 0.25);
        assert_eq!(price("claude-fable-5", &Speed::Standard).unwrap().read, 1.0);
        assert!(price("claude-opus-5-7", &Speed::Standard).is_none());
        assert!(price("claude-opus-50", &Speed::Standard).is_none());
        assert!(price("<synthetic>", &Speed::Standard).is_none());
    }

    #[test]
    fn every_published_model_id_prices() {
        // The API ids on the models overview page at the reading above.
        for id in [
            "claude-fable-5-2", "claude-mythos-5-2", "claude-fable-5-1", "claude-mythos-5-1",
            "claude-fable-5", "claude-mythos-5", "claude-opus-5-6", "claude-opus-5-5",
            "claude-opus-5", "claude-opus-4-8", "claude-opus-4-7", "claude-opus-4-6",
            "claude-opus-4-5", "claude-opus-4-1", "claude-opus-4", "claude-sonnet-5-6",
            "claude-sonnet-5-5", "claude-sonnet-5", "claude-sonnet-4-6", "claude-sonnet-4-5",
            "claude-sonnet-4", "claude-haiku-5-5", "claude-haiku-4-5",
        ] {
            assert!(price(id, &Speed::Standard).is_some(), "{id} unpriced");
        }
    }

    /// Cache reads have no common ratio to the input price, so each row's read
    /// price is checked against the published dollar figure.
    #[test]
    fn cache_reads_are_the_published_price_of_each_model() {
        let published = [
            ("claude-fable-5-2", 0.20), ("claude-mythos-5-2", 0.20),
            ("claude-fable-5-1", 0.25), ("claude-mythos-5-1", 0.25),
            ("claude-fable-5", 1.0), ("claude-mythos-5", 1.0),
            ("claude-opus-5-6", 0.20), ("claude-opus-5-5", 0.20),
            ("claude-opus-5", 0.50), ("claude-opus-4-8", 0.50), ("claude-opus-4-7", 0.50),
            ("claude-opus-4-6", 0.50), ("claude-opus-4-5", 0.50),
            ("claude-opus-4-1", 1.50), ("claude-opus-4", 1.50),
            ("claude-sonnet-5-6", 0.10), ("claude-sonnet-5-5", 0.10), ("claude-sonnet-5", 0.20),
            ("claude-sonnet-4-6", 0.30), ("claude-sonnet-4-5", 0.30), ("claude-sonnet-4", 0.30),
            ("claude-haiku-5-5", 0.01), ("claude-haiku-4-5", 0.10), ("claude-3-5-haiku", 0.08),
        ];
        assert_eq!(published.len(), ROWS.len(), "a row has no published read price here");
        for (id, read) in published {
            assert_eq!(price(id, &Speed::Standard).unwrap().read, read, "{id}");
        }
    }

    #[test]
    fn rows_are_internally_consistent_with_the_documented_multipliers() {
        for row in ROWS {
            let s = row.standard;
            assert!((s.write_5m - s.input * 1.25).abs() < 1e-9, "{} 5m write", row.id);
            assert!((s.write_1h - s.input * 2.0).abs() < 1e-9, "{} 1h write", row.id);
            if let Some(f) = row.fast {
                assert!((f.input / s.input - f.output / s.output).abs() < 1e-9, "{} fast", row.id);
                assert!((f.write_5m - f.input * 1.25).abs() < 1e-9, "{} fast 5m write", row.id);
                assert!((f.write_1h - f.input * 2.0).abs() < 1e-9, "{} fast 1h write", row.id);
                assert!((f.read / f.input - s.read / s.input).abs() < 1e-9, "{} fast read", row.id);
            }
        }
    }

    #[test]
    fn fast_mode_prices_only_where_documented() {
        assert_eq!(price("claude-opus-5-5", &Speed::Fast).unwrap().output, 40.0);
        assert!(price("claude-sonnet-5-5", &Speed::Fast).is_none());
        assert!(price("claude-opus-5-5", &Speed::Other("turbo".into())).is_none());
    }

    #[test]
    fn dollars_per_category() {
        let tokens = Tokens { input: 1_000_000, output: 1_000_000, write_5m: 0, write_1h: 1_000_000, read: 1_000_000 };
        let d = price("claude-opus-5-5", &Speed::Standard).unwrap().dollars(&tokens);
        assert_eq!(d, Dollars { input: 4.0, output: 20.0, write_5m: 0.0, write_1h: 8.0, read: 0.2 });
        assert!((d.total() - 32.2).abs() < 1e-9);
    }

    fn billed(input: u64, write_1h: u64, read: u64) -> Billed {
        Billed {
            tokens: Tokens { input, output: 0, write_5m: 0, write_1h, read },
            speed: Speed::Standard,
        }
    }

    #[test]
    fn haiku_5_5_standard_rates_up_to_100k_context() {
        // $0.10 in, $0.50 out, 1h write $0.20, read $0.01 per MTok.
        let at = cost("claude-haiku-5-5", &billed(100_000, 0, 0)).unwrap();
        assert!((at.input - 0.01).abs() < 1e-9, "{at:?}");
        let mixed = cost("claude-haiku-5-5", &billed(0, 50_000, 50_000)).unwrap();
        assert!((mixed.write_1h - 0.01).abs() < 1e-9, "{mixed:?}");
        assert!((mixed.read - 0.0005).abs() < 1e-9, "{mixed:?}");
    }

    #[test]
    fn haiku_5_5_long_context_tier_bills_every_category_higher() {
        // One token over the threshold: input at $0.50 per MTok.
        let over = cost("claude-haiku-5-5", &billed(100_001, 0, 0)).unwrap();
        assert!((over.input - 0.0500005).abs() < 1e-9, "{over:?}");
        // Cache reads count toward the threshold: 200k reads alone are over it.
        let cached = cost("claude-haiku-5-5", &billed(0, 0, 200_000)).unwrap();
        assert!((cached.read - 0.01).abs() < 1e-9, "{cached:?}");
    }

    /// Every model id in the last 30 days of local transcripts must price, or
    /// this fails the build. Without it a new id costs $0 and is hidden in the
    /// totals. Skips when no transcript was modified in that window.
    #[test]
    fn every_model_in_last_30_days_prices() {
        use std::collections::BTreeSet;
        let dirs = crate::parse::config_dirs();
        let cutoff_sys = std::time::SystemTime::now() - std::time::Duration::from_secs(30 * 24 * 3600);
        let files: Vec<_> = crate::parse::discover(&dirs)
            .into_iter()
            .filter(|(_, p)| {
                std::fs::metadata(p)
                    .and_then(|m| m.modified())
                    .map(|t| t >= cutoff_sys)
                    .unwrap_or(false)
            })
            .collect();
        if files.is_empty() {
            eprintln!("skipped: no transcripts modified in the last 30 days under {dirs:?}");
            return;
        }
        let cutoff_ts = chrono::Utc::now() - chrono::Duration::days(30);
        let mut unpriced: BTreeSet<String> = BTreeSet::new();
        for r in crate::parse::parse_all(&files) {
            if r.ts >= cutoff_ts && price(&r.model, &Speed::Standard).is_none() {
                unpriced.insert(r.model.clone());
            }
        }
        assert!(unpriced.is_empty(), "models with no price row: {unpriced:?}");
    }
}
