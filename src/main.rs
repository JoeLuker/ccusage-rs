//! ccusage-rs — Claude Code usage & cost reports from local JSONL
//! transcripts. A from-scratch Rust sibling of the TypeScript `ccusage`
//! (github.com/ccusage/ccusage): same data source and report shapes,
//! static offline pricing, plus exact 5m/1h cache-write tiering.

use ccusage_rs::{parse, pricing};

use chrono::{DateTime, Datelike, Local, NaiveDate, Utc};
use clap::{Parser, Subcommand};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Parser)]
#[command(name = "ccusage-rs", version, about = "Claude Code usage & cost reports from local transcripts")]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
    /// Report only days on/after this date (YYYYMMDD or YYYY-MM-DD)
    #[arg(long, global = true)]
    since: Option<String>,
    /// Report only days on/before this date (YYYYMMDD or YYYY-MM-DD)
    #[arg(long, global = true)]
    until: Option<String>,
    /// Emit JSON instead of a table
    #[arg(long, global = true)]
    json: bool,
    /// Add per-model rows under each period
    #[arg(long, global = true)]
    breakdown: bool,
}

#[derive(Subcommand)]
enum Command {
    /// Usage aggregated per local calendar day (default)
    Daily,
    /// Usage aggregated per calendar month
    Monthly,
    /// Usage aggregated per session file
    Session,
    /// Usage aggregated per project directory, ordered by cost
    Project,
}

/// What the group key means — drives the table header and row order.
#[derive(Clone, Copy, PartialEq)]
enum KeyKind {
    Period,
    Session,
    Project,
}

#[derive(Default, Clone)]
struct Agg {
    input: u64,
    output: u64,
    cache_write: u64,
    cache_read: u64,
    cost: f64,
    unknown_model_tokens: u64,
    unpriced_models: BTreeSet<String>,
    models: BTreeMap<String, Box<Agg>>,
    last_ts: Option<DateTime<Utc>>,
}

impl Agg {
    fn add(&mut self, r: &parse::Record, cost: Option<f64>, into_models: bool) {
        let t = &r.billed.tokens;
        self.input += t.input;
        self.output += t.output;
        self.cache_write += t.write_5m + t.write_1h;
        self.cache_read += t.read;
        match cost {
            Some(c) => self.cost += c,
            None => {
                self.unknown_model_tokens += t.total();
                self.unpriced_models.insert(r.model.clone());
            }
        }
        if self.last_ts.is_none_or(|t| r.ts > t) {
            self.last_ts = Some(r.ts);
        }
        if into_models {
            self.models
                .entry(short_model(&r.model))
                .or_default()
                .add(r, cost, false);
        }
    }
    fn total_tokens(&self) -> u64 {
        self.input + self.output + self.cache_write + self.cache_read
    }
}

fn short_model(m: &str) -> String {
    m.strip_prefix("claude-").unwrap_or(m).to_string()
}

fn parse_date(s: &str) -> Option<NaiveDate> {
    let clean: String = s.chars().filter(char::is_ascii_digit).collect();
    if clean.len() != 8 {
        return None;
    }
    NaiveDate::from_ymd_opt(
        clean[0..4].parse().ok()?,
        clean[4..6].parse().ok()?,
        clean[6..8].parse().ok()?,
    )
}

fn main() {
    let cli = Cli::parse();
    let since = cli.since.as_deref().map(|s| parse_date(s).unwrap_or_else(|| die(&format!("invalid --since: {s}"))));
    let until = cli.until.as_deref().map(|s| parse_date(s).unwrap_or_else(|| die(&format!("invalid --until: {s}"))));

    let dirs = parse::config_dirs();
    if dirs.is_empty() {
        die("no Claude config dir found (set CLAUDE_CONFIG_DIR or create ~/.claude)");
    }
    let files = parse::discover(&dirs);
    let records = parse::parse_all(&files);

    let mut groups: BTreeMap<String, Agg> = BTreeMap::new();
    for r in &records {
        let local_date = r.ts.with_timezone(&Local).date_naive();
        if since.is_some_and(|s| local_date < s) || until.is_some_and(|u| local_date > u) {
            continue;
        }
        let key = match cli.command.as_ref().unwrap_or(&Command::Daily) {
            Command::Daily => local_date.format("%Y-%m-%d").to_string(),
            Command::Monthly => format!("{:04}-{:02}", local_date.year(), local_date.month()),
            Command::Session => format!("{}/{}", r.project, r.session),
            Command::Project => r.project.clone(),
        };
        // Cost mode "auto": trust a recorded costUSD when present, else
        // calculate from tokens x the static price table.
        let cost = r.cost_usd.or_else(|| pricing::cost(&r.model, &r.billed).map(|d| d.total()));
        groups.entry(key).or_default().add(r, cost, true);
    }

    if cli.json {
        print_json(&groups);
    } else {
        let kind = match cli.command.as_ref().unwrap_or(&Command::Daily) {
            Command::Session => KeyKind::Session,
            Command::Project => KeyKind::Project,
            _ => KeyKind::Period,
        };
        print_table(&groups, cli.breakdown, kind);
    }
}

fn die(msg: &str) -> ! {
    eprintln!("ccusage-rs: {msg}");
    std::process::exit(1)
}

fn print_json(groups: &BTreeMap<String, Agg>) {
    let arr: Vec<serde_json::Value> = groups
        .iter()
        .map(|(k, a)| {
            serde_json::json!({
                "period": k,
                "input_tokens": a.input,
                "output_tokens": a.output,
                "cache_creation_tokens": a.cache_write,
                "cache_read_tokens": a.cache_read,
                "total_tokens": a.total_tokens(),
                "cost_usd": (a.cost * 100.0).round() / 100.0,
                "unpriced_tokens": a.unknown_model_tokens,
                "models": a.models.iter().map(|(m, ma)| {
                    serde_json::json!({
                        "model": m,
                        "input_tokens": ma.input,
                        "output_tokens": ma.output,
                        "cache_creation_tokens": ma.cache_write,
                        "cache_read_tokens": ma.cache_read,
                        "cost_usd": (ma.cost * 100.0).round() / 100.0,
                        "unpriced_tokens": ma.unknown_model_tokens,
                    })
                }).collect::<Vec<_>>(),
            })
        })
        .collect();
    println!("{}", serde_json::to_string_pretty(&arr).unwrap());
}

fn commas(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn print_table(groups: &BTreeMap<String, Agg>, breakdown: bool, kind: KeyKind) {
    // Session reports get wide keys; order those by recency instead of
    // name. Project reports answer "where does the spend go", so order by
    // cost, biggest first.
    let mut rows: Vec<(&String, &Agg)> = groups.iter().collect();
    match kind {
        KeyKind::Session => rows.sort_by_key(|(_, a)| a.last_ts),
        KeyKind::Project => rows.sort_by(|(ka, a), (kb, b)| {
            b.cost
                .partial_cmp(&a.cost)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| ka.cmp(kb))
        }),
        KeyKind::Period => {}
    }
    let key_header = match kind {
        KeyKind::Session => "Session",
        KeyKind::Project => "Project",
        KeyKind::Period => "Period",
    };
    // Breakdown rows render as "  └ <model>" (4 display cells + name),
    // so the key column must fit those too or the row overflows and
    // shifts every later column.
    let breakdown_w = if breakdown {
        rows.iter()
            .flat_map(|(_, a)| a.models.keys())
            .map(|m| m.chars().count() + 4)
            .max()
            .unwrap_or(0)
    } else {
        0
    };
    let key_w = rows
        .iter()
        .map(|(k, _)| k.chars().count())
        .chain([key_header.len(), breakdown_w])
        .max()
        .unwrap_or(8)
        .min(52);

    println!(
        "{:<key_w$}  {:>13} {:>13} {:>15} {:>17} {:>15} {:>11}",
        key_header, "Input", "Output", "Cache Create", "Cache Read", "Total", "Cost (USD)"
    );
    let width = key_w + 2 + 13 + 1 + 13 + 1 + 15 + 1 + 17 + 1 + 15 + 1 + 11;
    println!("{}", "-".repeat(width));

    let mut total = Agg::default();
    for (key, a) in &rows {
        let mut key = (*key).clone();
        if key.len() > key_w {
            key.truncate(key_w - 1);
            key.push('…');
        }
        println!(
            "{:<key_w$}  {:>13} {:>13} {:>15} {:>17} {:>15} {:>11}",
            key,
            commas(a.input),
            commas(a.output),
            commas(a.cache_write),
            commas(a.cache_read),
            commas(a.total_tokens()),
            format!("${:.2}", a.cost),
        );
        if breakdown {
            for (m, ma) in &a.models {
                println!(
                    "{:<key_w$}  {:>13} {:>13} {:>15} {:>17} {:>15} {:>11}",
                    format!("  └ {m}"),
                    commas(ma.input),
                    commas(ma.output),
                    commas(ma.cache_write),
                    commas(ma.cache_read),
                    commas(ma.total_tokens()),
                    format!("${:.2}", ma.cost),
                );
            }
        }
        total.input += a.input;
        total.output += a.output;
        total.cache_write += a.cache_write;
        total.cache_read += a.cache_read;
        total.cost += a.cost;
        total.unknown_model_tokens += a.unknown_model_tokens;
        total.unpriced_models.extend(a.unpriced_models.iter().cloned());
    }
    println!("{}", "-".repeat(width));
    println!(
        "{:<key_w$}  {:>13} {:>13} {:>15} {:>17} {:>15} {:>11}",
        "Total",
        commas(total.input),
        commas(total.output),
        commas(total.cache_write),
        commas(total.cache_read),
        commas(total.total_tokens()),
        format!("${:.2}", total.cost),
    );
    if let Some(note) = unpriced_note(&total) {
        eprintln!("{note}");
    }
}

/// Names what the cost column leaves out, so a missing price is never read as
/// usage that cost nothing.
fn unpriced_note(total: &Agg) -> Option<String> {
    if total.unpriced_models.is_empty() {
        return None;
    }
    let models: Vec<&str> = total.unpriced_models.iter().map(String::as_str).collect();
    Some(format!(
        "note: {} tokens were counted but not priced, so the cost above leaves them out; \
         no price for: {}",
        commas(total.unknown_model_tokens),
        models.join(", ")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commas_format() {
        assert_eq!(commas(0), "0");
        assert_eq!(commas(999), "999");
        assert_eq!(commas(1000), "1,000");
        assert_eq!(commas(120962900), "120,962,900");
    }

    #[test]
    fn a_model_without_a_row_is_named_and_not_priced_at_zero() {
        use ccusage_rs::usage::{Billed, Speed, Tokens};
        let tokens = Tokens { input: 1_000, output: 500, write_5m: 0, write_1h: 0, read: 0 };
        let record = parse::Record {
            ts: Utc::now(),
            model: "claude-unlisted-1".into(),
            project: "p".into(),
            session: "s".into(),
            billed: Billed { tokens, speed: Speed::Standard },
            cost_usd: None,
        };
        let cost = pricing::cost(&record.model, &record.billed).map(|d| d.total());
        assert_eq!(cost, None, "no cost, which is not a cost of 0");
        let mut total = Agg::default();
        total.add(&record, cost, true);
        assert_eq!(total.unknown_model_tokens, 1_500);
        assert_eq!(total.models["unlisted-1"].unknown_model_tokens, 1_500);
        let note = unpriced_note(&total).unwrap();
        assert!(note.contains("claude-unlisted-1") && note.contains("1,500"), "{note}");
    }

    #[test]
    fn date_parsing_both_forms() {
        assert_eq!(parse_date("20260822"), NaiveDate::from_ymd_opt(2026, 8, 22));
        assert_eq!(parse_date("2026-08-22"), NaiveDate::from_ymd_opt(2026, 8, 22));
        assert_eq!(parse_date("nope"), None);
    }
}
