//! Renders the public GitHub activity card for the profile README.
//!
//! Input: the JSON answer to `query.graphql`. Output: `activity-dark.svg` and
//! `activity-light.svg`. The query asks for daily contribution counts and the
//! language sizes of public, owned, non-fork repositories. It requests no
//! repository names, so none can end up in the card.

use serde::Deserialize;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;
use std::process::ExitCode;
use std::{env, fs};

#[derive(Deserialize)]
struct Root {
    data: Data,
}

#[derive(Deserialize)]
struct Data {
    user: User,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct User {
    contributions_collection: ContributionsCollection,
    repositories: Repositories,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ContributionsCollection {
    contribution_calendar: Calendar,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Calendar {
    total_contributions: u64,
    weeks: Vec<Week>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Week {
    contribution_days: Vec<Day>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Day {
    date: String,
    weekday: usize,
    contribution_count: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Repositories {
    total_count: usize,
    nodes: Vec<Repository>,
}

#[derive(Deserialize)]
struct Repository {
    languages: Languages,
}

#[derive(Deserialize)]
struct Languages {
    edges: Vec<LanguageEdge>,
}

#[derive(Deserialize)]
struct LanguageEdge {
    size: u64,
    node: LanguageNode,
}

#[derive(Deserialize)]
struct LanguageNode {
    name: String,
}

struct Theme {
    name: &'static str,
    text: &'static str,
    muted: &'static str,
    /// Calendar colours from no activity to the busiest quarter of active days.
    levels: [&'static str; 5],
    accent: &'static str,
    rest: &'static str,
}

const DARK: Theme = Theme {
    name: "dark",
    text: "#e6edf3",
    muted: "#8b949e",
    levels: ["#161b22", "#134e4a", "#0f766e", "#14b8a6", "#5eead4"],
    accent: "#2dd4bf",
    rest: "#30363d",
};

const LIGHT: Theme = Theme {
    name: "light",
    text: "#1f2328",
    muted: "#59636e",
    levels: ["#ebedf0", "#99f6e4", "#2dd4bf", "#0d9488", "#115e59"],
    accent: "#0d9488",
    rest: "#d1d9e0",
};

const CELL: usize = 13;
const STEP: usize = 16;
const TOP_LANGUAGES: usize = 5;
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

struct Share {
    name: String,
    fraction: f64,
}

struct Card {
    total: u64,
    longest_streak: u64,
    busiest_day: u64,
    /// Per week: (weekday row, shade level).
    weeks: Vec<Vec<(usize, usize)>>,
    month_labels: Vec<(usize, &'static str)>,
    shares: Vec<Share>,
    rest_fraction: f64,
}

/// Quartile boundaries of the active days. GitHub's own levels are relative
/// to the busiest day, which flattens the calendar when one day is extreme;
/// quartiles of the active days spread the four shades. A day gets a darker
/// shade only when it is strictly above a boundary, so tied boundaries never
/// push an ordinary day to the top.
fn quartiles(counts: impl IntoIterator<Item = u64>) -> [u64; 3] {
    let mut active: Vec<u64> = counts.into_iter().filter(|c| *c > 0).collect();
    active.sort_unstable();
    if active.is_empty() {
        return [0; 3];
    }
    [1, 2, 3].map(|q| active[(active.len() * q / 4).min(active.len() - 1)])
}

fn level_index(count: u64, quartiles: [u64; 3]) -> usize {
    if count == 0 {
        0
    } else {
        1 + quartiles.iter().filter(|q| count > **q).count()
    }
}

fn month_of(date: &str) -> Option<usize> {
    let month: usize = date.get(5..7)?.parse().ok()?;
    (1..=12).contains(&month).then_some(month - 1)
}

fn longest_streak(counts: impl IntoIterator<Item = u64>) -> u64 {
    let (mut best, mut run) = (0, 0);
    for count in counts {
        run = if count > 0 { run + 1 } else { 0 };
        best = best.max(run);
    }
    best
}

fn thousands(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

fn percent(fraction: f64) -> String {
    let rounded = (fraction * 100.0).round();
    if rounded < 1.0 {
        "<1%".to_string()
    } else {
        format!("{rounded:.0}%")
    }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// A month label sits above the first week that starts in that month. Labels
/// closer than three weeks to the previous one are dropped to avoid overlap.
fn month_labels(weeks: &[Week]) -> Vec<(usize, &'static str)> {
    let mut labels: Vec<(usize, &'static str)> = Vec::new();
    let mut previous = None;
    for (index, week) in weeks.iter().enumerate() {
        let Some(month) = week
            .contribution_days
            .first()
            .and_then(|d| month_of(&d.date))
        else {
            continue;
        };
        if previous != Some(month) {
            let has_room = index > 0 && index + 2 < weeks.len();
            if has_room && labels.last().is_none_or(|(at, _)| index - at >= 3) {
                labels.push((index, MONTHS[month]));
            }
            previous = Some(month);
        }
    }
    labels
}

fn language_shares(repositories: &[Repository]) -> (Vec<Share>, f64) {
    let mut sizes: BTreeMap<&str, u64> = BTreeMap::new();
    for edge in repositories.iter().flat_map(|r| &r.languages.edges) {
        *sizes.entry(edge.node.name.as_str()).or_default() += edge.size;
    }
    let total: u64 = sizes.values().sum();
    if total == 0 {
        return (Vec::new(), 0.0);
    }
    let mut ranked: Vec<(&str, u64)> = sizes.into_iter().collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    let shares: Vec<Share> = ranked
        .iter()
        .take(TOP_LANGUAGES)
        .map(|(name, size)| Share {
            name: (*name).to_string(),
            fraction: *size as f64 / total as f64,
        })
        .collect();
    let rest = 1.0 - shares.iter().map(|s| s.fraction).sum::<f64>();
    (shares, rest.max(0.0))
}

fn build(user: &User) -> Card {
    let calendar = &user.contributions_collection.contribution_calendar;
    let days = || calendar.weeks.iter().flat_map(|w| &w.contribution_days);
    let (shares, rest_fraction) = language_shares(&user.repositories.nodes);
    let quartiles = quartiles(days().map(|d| d.contribution_count));
    Card {
        total: calendar.total_contributions,
        longest_streak: longest_streak(days().map(|d| d.contribution_count)),
        busiest_day: days().map(|d| d.contribution_count).max().unwrap_or(0),
        weeks: calendar
            .weeks
            .iter()
            .map(|week| {
                week.contribution_days
                    .iter()
                    .map(|d| {
                        (
                            d.weekday.min(6),
                            level_index(d.contribution_count, quartiles),
                        )
                    })
                    .collect()
            })
            .collect(),
        month_labels: month_labels(&calendar.weeks),
        shares,
        rest_fraction,
    }
}

fn render(card: &Card, theme: &Theme) -> String {
    let width = (card.weeks.len().max(1) * STEP - (STEP - CELL)).max(600);
    let height = 300;
    let font = "-apple-system,BlinkMacSystemFont,'Segoe UI','Noto Sans',Helvetica,Arial,sans-serif";
    let stats = [
        (thousands(card.total), "contributions in the past year"),
        (
            thousands(card.longest_streak),
            "days in a row, longest streak",
        ),
        (
            thousands(card.busiest_day),
            "contributions on the busiest day",
        ),
    ];
    let description = format!(
        "{} contributions in the past year, longest streak {} days, busiest day {} contributions.",
        stats[0].0, stats[1].0, stats[2].0
    );

    let mut svg = String::new();
    let _ = write!(
        svg,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}" role="img" aria-labelledby="t d" font-family="{font}">
<title id="t">GitHub activity of viggomeesters</title>
<desc id="d">{description}</desc>
"#
    );

    let column = width as f64 / 3.0;
    for (i, (value, label)) in stats.iter().enumerate() {
        let x = (i as f64 * column).round();
        let _ = writeln!(
            svg,
            r#"<text x="{x}" y="40" font-size="40" font-weight="600" fill="{}" letter-spacing="-0.5">{value}</text>
<text x="{x}" y="64" font-size="13" fill="{}">{label}</text>"#,
            theme.text, theme.muted
        );
    }

    let grid_top = 96;
    for (index, label) in &card.month_labels {
        let _ = writeln!(
            svg,
            r#"<text x="{}" y="{}" font-size="11" fill="{}">{label}</text>"#,
            index * STEP,
            grid_top + 7 * STEP + 11,
            theme.muted
        );
    }
    for (column, week) in card.weeks.iter().enumerate() {
        for (row, level) in week {
            let _ = writeln!(
                svg,
                r#"<rect x="{}" y="{}" width="{CELL}" height="{CELL}" rx="3" fill="{}"/>"#,
                column * STEP,
                grid_top + row * STEP,
                theme.levels[*level]
            );
        }
    }

    let bar_top = 246;
    let opacities = [1.0, 0.78, 0.58, 0.42, 0.28];
    let _ = writeln!(
        svg,
        r#"<clipPath id="bar"><rect x="0" y="{bar_top}" width="{width}" height="8" rx="4"/></clipPath>
<g clip-path="url(#bar)">
<rect x="0" y="{bar_top}" width="{width}" height="8" fill="{}"/>"#,
        theme.rest
    );
    let mut x = 0.0;
    for (i, share) in card.shares.iter().enumerate() {
        let segment = share.fraction * width as f64;
        let _ = writeln!(
            svg,
            r#"<rect x="{x:.1}" y="{bar_top}" width="{:.1}" height="8" fill="{}" fill-opacity="{}"/>"#,
            (segment - 2.0).max(1.0),
            theme.accent,
            opacities[i.min(opacities.len() - 1)]
        );
        x += segment;
    }
    svg.push_str("</g>\n");

    let mut entries: Vec<(String, Option<f64>)> = card
        .shares
        .iter()
        .enumerate()
        .map(|(i, s)| {
            (
                escape(&format!("{} {}", s.name, percent(s.fraction))),
                Some(opacities[i.min(opacities.len() - 1)]),
            )
        })
        .collect();
    if card.rest_fraction >= 0.005 {
        let label = format!("Other {}", percent(card.rest_fraction));
        entries.push((escape(&label), None));
    }
    let mut x = 0.0;
    for (label, opacity) in &entries {
        let (fill, fill_opacity) = match opacity {
            Some(value) => (theme.accent, *value),
            None => (theme.rest, 1.0),
        };
        let _ = writeln!(
            svg,
            r#"<rect x="{x:.0}" y="272" width="10" height="10" rx="2" fill="{fill}" fill-opacity="{fill_opacity}"/>
<text x="{:.0}" y="281" font-size="12" fill="{}">{label}</text>"#,
            x + 16.0,
            theme.muted
        );
        x += 16.0 + label.chars().count() as f64 * 6.9 + 22.0;
    }

    svg.push_str("</svg>\n");
    svg
}

fn run(input: &Path, out_dir: &Path) -> Result<(), String> {
    let text = fs::read_to_string(input).map_err(|e| format!("read {}: {e}", input.display()))?;
    let root: Root = serde_json::from_str(&text).map_err(|e| format!("parse input: {e}"))?;
    let repositories = &root.data.user.repositories;
    if repositories.total_count > repositories.nodes.len() {
        return Err(format!(
            "{} public repositories but only {} in the input; add pagination to query.graphql",
            repositories.total_count,
            repositories.nodes.len()
        ));
    }
    let card = build(&root.data.user);
    if card.weeks.is_empty() {
        return Err("input contains no contribution weeks".to_string());
    }
    // Render both variants before writing either, so a failure cannot leave a mismatched pair.
    let rendered = [&DARK, &LIGHT].map(|theme| {
        let path = out_dir.join(format!("activity-{}.svg", theme.name));
        (path, render(&card, theme))
    });
    for (path, svg) in &rendered {
        fs::write(path, svg).map_err(|e| format!("write {}: {e}", path.display()))?;
        println!("wrote {}", path.display());
    }
    println!(
        "{} contributions, longest streak {}, busiest day {}",
        card.total, card.longest_streak, card.busiest_day
    );
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();
    let [_, input, out_dir] = args.as_slice() else {
        eprintln!("usage: activity-card <data.json> <output-directory>");
        return ExitCode::from(2);
    };
    match run(Path::new(input), Path::new(out_dir)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("activity-card: {message}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{"data":{"user":{
      "contributionsCollection":{"contributionCalendar":{"totalContributions":1234,"weeks":[
        {"contributionDays":[
          {"date":"2026-01-25","weekday":0,"contributionCount":0},
          {"date":"2026-01-26","weekday":1,"contributionCount":3},
          {"date":"2026-01-27","weekday":2,"contributionCount":9}]},
        {"contributionDays":[
          {"date":"2026-02-01","weekday":0,"contributionCount":2},
          {"date":"2026-02-02","weekday":1,"contributionCount":0}]}]}},
      "repositories":{"totalCount":2,"nodes":[
        {"languages":{"edges":[{"size":900,"node":{"name":"Rust"}},{"size":50,"node":{"name":"C++"}}]}},
        {"languages":{"edges":[{"size":50,"node":{"name":"A&B"}}]}}]}}}}"#;

    fn sample() -> Card {
        let root: Root = serde_json::from_str(SAMPLE).expect("sample parses");
        build(&root.data.user)
    }

    #[test]
    fn streak_counts_consecutive_active_days() {
        assert_eq!(longest_streak([0, 1, 2, 0, 5, 5, 5, 0]), 3);
        assert_eq!(longest_streak([0, 0]), 0);
        assert_eq!(longest_streak([]), 0);
    }

    #[test]
    fn levels_follow_quartiles_of_active_days() {
        let q = quartiles([0, 1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(q, [3, 5, 7]);
        let levels: Vec<usize> = [0, 1, 3, 4, 6, 7, 800].map(|c| level_index(c, q)).into();
        assert_eq!(levels, [0, 1, 1, 2, 3, 3, 4]);
        let tied = quartiles([1, 1, 1, 1, 1, 1, 9]);
        assert_eq!(level_index(1, tied), 1, "an ordinary day stays light");
        assert_eq!(level_index(9, tied), 4);
    }

    #[test]
    fn numbers_are_grouped_by_thousands() {
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(862), "862");
        assert_eq!(thousands(20588), "20,588");
        assert_eq!(thousands(1234567), "1,234,567");
    }

    #[test]
    fn card_summarises_the_sample() {
        let card = sample();
        assert_eq!(card.total, 1234);
        assert_eq!(card.longest_streak, 3);
        assert_eq!(card.busiest_day, 9);
        assert_eq!(card.shares[0].name, "Rust");
        assert!((card.shares[0].fraction - 0.9).abs() < 1e-9);
        assert_eq!(card.shares[1].name, "A&B", "ties sort by name");
    }

    #[test]
    fn output_is_escaped_and_free_of_bad_numbers() {
        let card = sample();
        for theme in [&DARK, &LIGHT] {
            let svg = render(&card, theme);
            assert!(svg.starts_with("<svg ") && svg.trim_end().ends_with("</svg>"));
            assert!(svg.contains("A&amp;B 5%"));
            assert!(!svg.contains("A&B"));
            assert!(!svg.contains("NaN") && !svg.contains("inf"));
            assert_eq!(svg.matches("<rect").count(), 5 + 2 + 3 + 3);
        }
    }

    #[test]
    fn tiny_shares_stay_valid_xml() {
        let mut card = sample();
        card.shares[1].fraction = 0.001;
        let svg = render(&card, &DARK);
        assert!(svg.contains("A&amp;B &lt;1%"));
        assert!(!svg.contains("<1%"));
    }

    #[test]
    fn short_first_week_keeps_its_weekdays() {
        let root: Root = serde_json::from_str(SAMPLE).expect("sample parses");
        let mut user = root.data.user;
        user.contributions_collection.contribution_calendar.weeks[0]
            .contribution_days
            .remove(0);
        let rows: Vec<usize> = build(&user).weeks[0].iter().map(|(row, _)| *row).collect();
        assert_eq!(rows, [1, 2]);
    }

    #[test]
    fn month_labels_need_room() {
        let card = sample();
        assert!(
            card.month_labels.is_empty(),
            "no label in the last two columns"
        );
    }
}
