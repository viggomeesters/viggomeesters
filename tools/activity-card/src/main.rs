//! Renders the public GitHub activity card for the profile README.
//!
//! Input: the JSON answer to `query.graphql`. Output: `activity.svg`, an
//! animated card in the toy-block style of viggomeesters.com: the name in
//! letter blocks, odometer numbers and a dump truck that tips out the year. The query asks
//! for daily contribution counts and the language sizes of public, owned,
//! non-fork repositories. It requests no repository names, so none can end up
//! in the card.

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

/// Palette of viggomeesters.com: each block has a face and a darker bottom edge.
const BLOCKS: [(&str, &str); 6] = [
    ("#fbd54d", "#d6b030"), // yellow
    ("#b4a1e5", "#9480c9"), // purple
    ("#9dca9a", "#7cab79"), // green
    ("#f89877", "#d87755"), // orange
    ("#a0cfe5", "#7db0c8"), // blue
    ("#efb4c9", "#d093aa"), // pink
];
const PAPER: &str = "#f7f6ee";
const INK: &str = "#242621";
const SOFT_INK: &str = "#51534c";
const REST: (&str, &str) = ("#dddbd0", "#c4c2b6");

const PAD: usize = 28;
const BLOCK: usize = 13;
const STEP: usize = 15;
/// Tallest tower, in blocks.
const MAX_BLOCKS: usize = 7;
const TOP_LANGUAGES: usize = 5;
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

struct Share {
    name: String,
    fraction: f64,
}

struct Tower {
    blocks: usize,
    month: usize,
}

struct Card {
    total: u64,
    longest_streak: u64,
    busiest_day: u64,
    towers: Vec<Tower>,
    /// Column of the busiest week, which gets the flag.
    flag: Option<usize>,
    month_labels: Vec<(usize, &'static str)>,
    shares: Vec<Share>,
    rest_fraction: f64,
}

/// Boundaries that split the active values into `parts` equal groups. GitHub's
/// own levels are relative to the busiest day, which flattens the picture when
/// one day is extreme; boundaries of the active values spread the heights.
fn boundaries(values: impl IntoIterator<Item = u64>, parts: usize) -> Vec<u64> {
    let mut active: Vec<u64> = values.into_iter().filter(|v| *v > 0).collect();
    active.sort_unstable();
    if active.is_empty() {
        return Vec::new();
    }
    (1..parts)
        .map(|k| active[(active.len() * k / parts).min(active.len() - 1)])
        .collect()
}

/// Height of a value: 0 for nothing, otherwise 1 plus the number of boundaries
/// it is strictly above, so tied boundaries never lift an ordinary value.
fn height(value: u64, boundaries: &[u64]) -> usize {
    if value == 0 {
        0
    } else {
        1 + boundaries.iter().filter(|b| value > **b).count()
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

/// A month label sits under the first week that starts in that month. Labels
/// closer than three weeks to the previous one, in the first column or in the
/// last column are dropped to avoid overlap and clipping.
fn month_labels(months: &[usize]) -> Vec<(usize, &'static str)> {
    let mut labels: Vec<(usize, &'static str)> = Vec::new();
    let mut previous = None;
    for (index, month) in months.iter().enumerate() {
        if previous != Some(*month) {
            let has_room = index > 0 && index + 1 < months.len();
            if has_room && labels.last().is_none_or(|(at, _)| index - at >= 3) {
                labels.push((index, MONTHS[*month]));
            }
            previous = Some(*month);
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
    let week_totals: Vec<u64> = calendar
        .weeks
        .iter()
        .map(|w| {
            w.contribution_days
                .iter()
                .map(|d| d.contribution_count)
                .sum()
        })
        .collect();
    let bounds = boundaries(week_totals.iter().copied(), MAX_BLOCKS);
    let mut month = 0;
    let towers: Vec<Tower> = calendar
        .weeks
        .iter()
        .zip(&week_totals)
        .map(|(week, total)| {
            // A week without a readable date keeps the month of the week before it.
            month = week
                .contribution_days
                .first()
                .and_then(|d| month_of(&d.date))
                .unwrap_or(month);
            Tower {
                blocks: height(*total, &bounds),
                month,
            }
        })
        .collect();
    let months: Vec<usize> = towers.iter().map(|t| t.month).collect();
    let (shares, rest_fraction) = language_shares(&user.repositories.nodes);
    Card {
        total: calendar.total_contributions,
        longest_streak: longest_streak(days().map(|d| d.contribution_count)),
        busiest_day: days().map(|d| d.contribution_count).max().unwrap_or(0),
        towers,
        flag: week_totals
            .iter()
            .enumerate()
            .filter(|(_, total)| **total > 0)
            .max_by_key(|(index, total)| (**total, std::cmp::Reverse(*index)))
            .map(|(index, _)| index),
        month_labels: month_labels(&months),
        shares,
        rest_fraction,
    }
}

/// Segment widths that fill `usable` exactly: small shares get a visible
/// minimum and the larger ones give up that room in proportion.
fn bar_widths(fractions: impl IntoIterator<Item = f64>, usable: f64) -> Vec<f64> {
    const MIN: f64 = 6.0;
    let raw: Vec<f64> = fractions.into_iter().map(|f| f * usable).collect();
    let lifted: f64 = raw.iter().filter(|w| **w < MIN).map(|w| MIN - w).sum();
    let large: f64 = raw.iter().filter(|w| **w >= MIN).sum();
    let scale = if large > 0.0 {
        ((large - lifted) / large).max(0.0)
    } else {
        1.0
    };
    raw.iter()
        .map(|w| if *w < MIN { MIN } else { w * scale })
        .collect()
}

/// One toy block: a darker rounded base with the face a few pixels shorter.
fn block(svg: &mut String, x: f64, y: f64, w: f64, h: f64, r: f64, colours: (&str, &str)) {
    let _ = writeln!(
        svg,
        r#"<rect x="{x:.1}" y="{y:.1}" width="{w:.1}" height="{h:.1}" rx="{r}" fill="{}"/><rect x="{x:.1}" y="{y:.1}" width="{w:.1}" height="{:.1}" rx="{r}" fill="{}"/>"#,
        colours.1,
        h - (h / 6.0).clamp(2.0, 5.0),
        colours.0
    );
}

/// Length of one animation loop, the moment the truck starts and how long it drives.
const LOOP: f64 = 18.0;
const TRUCK_START: f64 = 1.3;
const TRUCK_DRIVE: f64 = 5.0;
/// Where the truck's tailgate starts, far enough left that the whole truck is off the card.
const TRUCK_FROM: f64 = -116.0;
/// Height above the ground at which blocks leave the tipped bed.
const LIP: i64 = 28;

const NAME: [&str; 2] = ["VIGGO", "MEESTERS"];
const LETTER: f64 = 44.0;
const TILE_TOP: usize = PAD + 44 + 16;
const GROUND: usize = TILE_TOP + 82 + 32 + MAX_BLOCKS * BLOCK;
const HEIGHT: usize = GROUND + 93;

const STYLE: &str = r#"<style>
.b{transform-box:fill-box;transform-origin:center;animation:drop 18s ease-out infinite backwards}
.t{animation:pop 18s ease-out infinite backwards}
.w{transform-box:view-box;animation:sway 18s ease-in-out infinite backwards}
.s{transform-box:fill-box;transform-origin:center;animation:toss 18s ease-out infinite backwards}
.c{animation:drive 18s linear infinite}
.k{animation:tip .35s ease-in-out infinite alternate}
.r{animation:roll 18s cubic-bezier(.15,.6,.3,1) infinite}
@keyframes drop{0%{opacity:0;transform:translateY(var(--d)) rotate(var(--r));animation-timing-function:cubic-bezier(.5,0,1,.6)}.3%{opacity:1}2.2%{transform:translateY(0) rotate(0deg)}2.8%{transform:translateY(-3px) rotate(0deg)}3.4%,88%{opacity:1;transform:translateY(0) rotate(0deg)}92%,100%{opacity:0;transform:translateY(8px) rotate(0deg)}}
@keyframes pop{0%{transform:translateY(6px)}3%{transform:translateY(-3px)}5%,100%{transform:translateY(0)}}
@keyframes sway{0%,6%,100%{transform:rotate(0deg)}1.5%{transform:rotate(2.5deg)}3%{transform:rotate(-1.8deg)}4.5%{transform:rotate(1deg)}}
@keyframes toss{0%{opacity:0;transform:translate(8px,var(--d)) rotate(var(--r))}.3%{opacity:1}1.2%{transform:translate(3px,calc(var(--d) * .35 - 12px)) rotate(calc(var(--r) * .4))}2.4%{transform:translate(0px,0px) rotate(0deg)}2.9%{transform:translate(0px,-3px) rotate(0deg)}3.4%,88%{opacity:1;transform:translate(0px,0px) rotate(0deg)}92%,100%{opacity:0;transform:translate(0px,8px) rotate(0deg)}}
@keyframes tip{0%{transform:rotate(-20deg)}100%{transform:rotate(-24deg)}}
@keyframes drive{0%,P0%{transform:translateX(X0px)}P1%,100%{transform:translateX(X1px)}}
@keyframes roll{0%,P0%{transform:translateY(var(--h))}P1%,100%{transform:translateY(0)}}
</style>
"#;

/// A small tilt for a falling block, the same on every run: -20 to 20 degrees.
fn tilt(a: usize, b: usize) -> i64 {
    ((a * 37 + b * 53) % 41) as i64 - 20
}

/// The moment the truck's tailgate passes `x`.
fn tail_time(x: f64, truck_to: f64) -> f64 {
    TRUCK_START + (x - TRUCK_FROM) / (truck_to - TRUCK_FROM) * TRUCK_DRIVE
}

/// One number as an odometer: every digit is a strip that rolls down to its
/// final value. The final digit is the strip's resting position, so the right
/// number shows whenever the animation does not run.
fn odometer(svg: &mut String, value: &str, x: f64, baseline: f64, clip: usize) {
    const LINE: usize = 40;
    let _ = writeln!(svg, r#"<g clip-path="url(#n{clip})">"#);
    let mut cx = x;
    let mut position = 0;
    for ch in value.chars() {
        let Some(digit) = ch.to_digit(10) else {
            let _ = writeln!(
                svg,
                r#"<text x="{:.1}" y="{baseline}" text-anchor="middle">{}</text>"#,
                cx + 4.5,
                escape(&ch.to_string())
            );
            cx += 9.0;
            continue;
        };
        // The leading digit rolls up from zero once; the others make one extra turn.
        let steps = digit as usize + if position == 0 { 0 } else { 10 };
        let _ = write!(
            svg,
            r#"<g class="r" style="--h:-{}px"><text x="{:.1}" text-anchor="middle">"#,
            steps * LINE,
            cx + 10.5
        );
        for step in 0..=steps {
            let shown = (digit as usize + 10 * steps - step) % 10;
            let _ = write!(
                svg,
                r#"<tspan x="{:.1}" y="{:.0}">{shown}</tspan>"#,
                cx + 10.5,
                baseline + (step * LINE) as f64
            );
        }
        svg.push_str("</text></g>\n");
        cx += 21.0;
        position += 1;
    }
    svg.push_str("</g>\n");
}

/// The dump truck, drawn with the rear of its bed at x = 0 and the ground at
/// y = 0, driving right. The bed is tipped up and shakes while it unloads; its
/// load is the same blocks the skyline is made of.
fn truck(svg: &mut String) {
    let load: String = [
        (6, -35, 1),
        (18, -36, 2),
        (30, -35, 5),
        (42, -36, 4),
        (54, -35, 0),
        (12, -46, 3),
        (25, -47, 0),
        (38, -46, 1),
        (50, -45, 2),
    ]
    .iter()
    .map(|(x, y, colour)| {
        format!(
            r#"<rect x="{x}" y="{y}" width="11" height="11" rx="2.5" fill="{}" stroke-width="1"/>"#,
            BLOCKS[*colour].0
        )
    })
    .collect();
    let (yellow, orange, blue) = (BLOCKS[0].0, BLOCKS[3].0, BLOCKS[4].0);
    let _ = writeln!(
        svg,
        r#"<g transform="translate(0 {GROUND})"><g class="c" transform="translate(-500 0)" stroke="{INK}" stroke-width="1.5" stroke-linejoin="round" stroke-linecap="round">
<path d="M44 -18 L38 -36" stroke-width="4"/>
<g transform="translate(0 -22)"><g class="k" transform="rotate(-20)">
{load}
<rect x="0" y="-25" width="70" height="25" rx="2" fill="{yellow}"/>
<path d="M70 -25 h8 M12 -25 v25 M35 -25 v25 M58 -25 v25" fill="none" stroke-width="1"/>
<path d="M0 -25 L-11 -6" fill="none" stroke-width="2.5"/>
</g></g>
<rect x="-2" y="-22" width="100" height="7" rx="2" fill="{INK}"/>
<rect x="72" y="-54" width="30" height="34" rx="7" fill="{orange}"/>
<rect x="83" y="-48" width="14" height="13" rx="2.5" fill="{blue}" stroke-width="1"/>
<circle cx="15" cy="-9" r="9" fill="{INK}"/><circle cx="80" cy="-9" r="9" fill="{INK}"/>
<circle cx="15" cy="-9" r="3" fill="{PAPER}" stroke="none"/><circle cx="80" cy="-9" r="3" fill="{PAPER}" stroke="none"/>
</g></g>"#
    );
}

fn render(card: &Card) -> String {
    let columns = card.towers.len().max(1);
    let inner = (columns * STEP - (STEP - BLOCK)).max(700);
    let width = inner + 2 * PAD;
    let truck_to = width as f64 + 20.0;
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
        "{} contributions in the past year, longest streak {} days, busiest day {} contributions. Each tower of blocks is one week.",
        stats[0].0, stats[1].0, stats[2].0
    );
    let style = STYLE
        .replace("P0", &format!("{:.2}", TRUCK_START / LOOP * 100.0))
        .replace(
            "P1",
            &format!("{:.2}", (TRUCK_START + TRUCK_DRIVE) / LOOP * 100.0),
        )
        .replace("X0", &format!("{TRUCK_FROM:.0}"))
        .replace("X1", &format!("{truck_to:.0}"));

    let mut svg = String::new();
    let _ = write!(
        svg,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{HEIGHT}" viewBox="0 0 {width} {HEIGHT}" role="img" aria-labelledby="t d" font-family="'Arial Black','Helvetica Neue',Helvetica,Arial,sans-serif">
<title id="t">GitHub activity of viggomeesters</title>
<desc id="d">{description}</desc>
{style}<rect width="{width}" height="{HEIGHT}" rx="18" fill="{PAPER}"/>
"#
    );

    // The name in letter blocks, as on the site.
    let mut x = PAD as f64;
    let mut index = 0;
    for word in NAME {
        for letter in word.chars() {
            let _ = write!(
                svg,
                r#"<g class="b n" style="animation-delay:{:.2}s;--d:-90px;--r:{}deg">"#,
                0.1 + index as f64 * 0.07,
                tilt(index, 3)
            );
            block(
                &mut svg,
                x,
                PAD as f64,
                LETTER,
                LETTER,
                8.0,
                BLOCKS[index % BLOCKS.len()],
            );
            let _ = writeln!(
                svg,
                r#"<text x="{:.1}" y="{}" font-size="26" font-weight="900" text-anchor="middle" fill="{INK}">{letter}</text></g>"#,
                x + LETTER / 2.0,
                PAD + 29
            );
            x += LETTER + 5.0;
            index += 1;
        }
        x += 17.0;
    }

    // Stat tiles with odometer numbers.
    let gap = 12.0;
    let tile = (inner as f64 - 2.0 * gap) / 3.0;
    for (i, (value, label)) in stats.iter().enumerate() {
        let x = PAD as f64 + i as f64 * (tile + gap);
        let _ = writeln!(
            svg,
            r#"<clipPath id="n{i}"><rect x="{x:.1}" y="{}" width="{tile:.1}" height="38"/></clipPath>
<g class="t" style="animation-delay:{:.2}s">"#,
            TILE_TOP + 11,
            i as f64 * 0.12
        );
        block(&mut svg, x, TILE_TOP as f64, tile, 82.0, 12.0, BLOCKS[i]);
        let _ = writeln!(svg, r#"<g font-size="34" font-weight="900" fill="{INK}">"#);
        odometer(&mut svg, value, x + 14.0, (TILE_TOP + 41) as f64, i);
        let _ = writeln!(
            svg,
            r#"</g>
<text x="{:.1}" y="{}" font-size="12" font-weight="400" font-family="'Helvetica Neue',Helvetica,Arial,sans-serif" fill="{INK}">{label}</text>
</g>"#,
            x + 17.0,
            TILE_TOP + 62
        );
    }

    // Skyline: the dump truck tips out one tower per week, one colour per month.
    // Blocks leave the bed at the height of its lip and arc into their place.
    for (column, tower) in card.towers.iter().enumerate() {
        if tower.blocks == 0 {
            continue;
        }
        let x = (PAD + column * STEP) as f64;
        let centre = x + BLOCK as f64 / 2.0;
        let arrival = tail_time(centre, truck_to);
        let _ = writeln!(
            svg,
            r#"<g class="w" style="transform-origin:{centre:.1}px {GROUND}px;animation-delay:{:.2}s">"#,
            arrival + 0.4 + tower.blocks as f64 * 0.05
        );
        for level in 0..tower.blocks {
            let top = GROUND - (level + 1) * BLOCK;
            let _ = write!(
                svg,
                r#"<g class="s" style="animation-delay:{:.2}s;--d:{}px;--r:{}deg">"#,
                arrival + level as f64 * 0.05,
                ((level + 1) * BLOCK) as i64 - LIP,
                tilt(column, level)
            );
            block(
                &mut svg,
                x,
                top as f64,
                BLOCK as f64,
                BLOCK as f64 - 1.0,
                3.0,
                BLOCKS[tower.month % BLOCKS.len()],
            );
            svg.push_str("</g>\n");
        }
        if card.flag == Some(column) {
            let top = (GROUND - tower.blocks * BLOCK) as f64;
            let _ = writeln!(
                svg,
                r#"<g class="b f" style="animation-delay:{:.2}s;--d:-14px;--r:-25deg"><path d="M{centre:.1} {top:.0} v-15" stroke="{INK}" stroke-width="1.5" stroke-linecap="round"/><path d="M{:.1} {:.0} l10 3.5 l-10 3.5 z" fill="{}" stroke="{INK}" stroke-width="1" stroke-linejoin="round"/></g>"#,
                arrival + 0.5 + tower.blocks as f64 * 0.05,
                centre + 0.75,
                top - 15.0,
                BLOCKS[3].0
            );
        }
        svg.push_str("</g>\n");
    }
    let _ = writeln!(
        svg,
        r#"<rect x="{PAD}" y="{GROUND}" width="{inner}" height="2" fill="{INK}"/>"#
    );
    truck(&mut svg);
    for (index, label) in &card.month_labels {
        let _ = writeln!(
            svg,
            r#"<text x="{}" y="{}" font-size="11" font-weight="400" font-family="ui-monospace,SFMono-Regular,Menlo,Consolas,monospace" fill="{SOFT_INK}">{label}</text>"#,
            PAD + index * STEP,
            GROUND + 17
        );
    }

    // Language bar: one block per language, sized by its share.
    let bar_top = (GROUND + 34) as f64;
    let mut segments: Vec<(String, f64, (&str, &str))> = card
        .shares
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let label = format!("{} {}", s.name, percent(s.fraction));
            (escape(&label), s.fraction, BLOCKS[i % BLOCKS.len()])
        })
        .collect();
    if card.rest_fraction >= 0.005 {
        let label = format!("Other {}", percent(card.rest_fraction));
        segments.push((escape(&label), card.rest_fraction, REST));
    }
    let shown: f64 = segments.iter().map(|s| s.1).sum();
    let spacing = 3.0;
    let usable = inner as f64 - spacing * segments.len().saturating_sub(1) as f64;
    let widths = bar_widths(
        segments.iter().map(|s| s.1 / shown.max(f64::EPSILON)),
        usable,
    );
    let mut x = PAD as f64;
    for ((_, _, colours), w) in segments.iter().zip(&widths) {
        block(&mut svg, x, bar_top, *w, 16.0, 4.0, *colours);
        x += w + spacing;
    }
    let mut x = PAD as f64;
    for (label, _, colours) in &segments {
        let _ = writeln!(
            svg,
            r#"<rect x="{x:.0}" y="{:.0}" width="10" height="10" rx="2" fill="{}"/>
<text x="{:.0}" y="{:.0}" font-size="12" font-weight="400" font-family="'Helvetica Neue',Helvetica,Arial,sans-serif" fill="{INK}">{label}</text>"#,
            bar_top + 28.0,
            colours.0,
            x + 16.0,
            bar_top + 37.0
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
    if card.towers.is_empty() {
        return Err("input contains no contribution weeks".to_string());
    }
    let path = out_dir.join("activity.svg");
    fs::write(&path, render(&card)).map_err(|e| format!("write {}: {e}", path.display()))?;
    println!("wrote {}", path.display());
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
          {"date":"2026-01-25","contributionCount":0},
          {"date":"2026-01-26","contributionCount":3},
          {"date":"2026-01-27","contributionCount":9}]},
        {"contributionDays":[
          {"date":"2026-02-01","contributionCount":2},
          {"date":"2026-02-02","contributionCount":0}]},
        {"contributionDays":[
          {"date":"2026-02-08","contributionCount":0}]}]}},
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
    fn heights_follow_boundaries_of_active_values() {
        let bounds = boundaries([0, 1, 2, 3, 4, 5, 6, 7, 8], 4);
        assert_eq!(bounds, [3, 5, 7]);
        let heights: Vec<usize> = [0, 1, 3, 4, 6, 7, 800].map(|v| height(v, &bounds)).into();
        assert_eq!(heights, [0, 1, 1, 2, 3, 3, 4]);
        let tied = boundaries([1, 1, 1, 1, 1, 1, 9], 4);
        assert_eq!(height(1, &tied), 1, "an ordinary value stays low");
        assert_eq!(height(9, &tied), 4);
        assert_eq!(height(5, &boundaries([], 7)), 1);
    }

    #[test]
    fn towers_never_exceed_the_maximum() {
        let bounds = boundaries(1..=500, MAX_BLOCKS);
        assert_eq!(bounds.len(), MAX_BLOCKS - 1);
        assert_eq!(height(u64::MAX, &bounds), MAX_BLOCKS);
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
        let towers: Vec<(usize, usize)> = card.towers.iter().map(|t| (t.blocks, t.month)).collect();
        assert_eq!(towers, [(4, 0), (1, 1), (0, 1)], "weeks of 12, 2 and 0");
        assert_eq!(card.shares[0].name, "Rust");
        assert!((card.shares[0].fraction - 0.9).abs() < 1e-9);
        assert_eq!(card.shares[1].name, "A&B", "ties sort by name");
    }

    #[test]
    fn output_is_escaped_and_free_of_bad_numbers() {
        let svg = render(&sample());
        assert!(svg.starts_with("<svg ") && svg.trim_end().ends_with("</svg>"));
        assert!(svg.contains("A&amp;B 5%"));
        assert!(!svg.contains("A&B"));
        assert!(!svg.contains("NaN") && !svg.contains("inf\""));
        assert_eq!(
            svg.matches(r#"<g class="s""#).count(),
            5,
            "one group per block"
        );
        assert!(svg.contains("@keyframes drop"));
        assert!(
            svg.contains(r#"class="c" transform="translate(-500 0)""#),
            "truck parked out of view"
        );
        assert!(
            svg.contains("--d:-15px") && svg.contains("--d:24px"),
            "blocks start at the lip"
        );
        assert!(
            !svg.contains("P0%") && !svg.contains("X1px"),
            "placeholders are filled"
        );
        assert_eq!(
            svg.matches(r#"class="b n""#).count(),
            13,
            "one block per letter"
        );
        assert_eq!(svg.matches(r#"class="b f""#).count(), 1, "one flag");
        assert!(
            !svg.contains("prefers-reduced-motion"),
            "plays for everyone"
        );
    }

    #[test]
    fn flag_marks_the_busiest_week() {
        assert_eq!(sample().flag, Some(0));
        let mut card = sample();
        card.flag = None;
        assert!(!render(&card).contains(r#"class="b f""#));
    }

    #[test]
    fn odometer_rests_on_the_real_number() {
        let mut svg = String::new();
        odometer(&mut svg, "20,604", 0.0, 100.0, 0);
        let resting: String = svg
            .split("<tspan")
            .skip(1)
            .filter(|t| {
                t.split('>')
                    .next()
                    .is_some_and(|attrs| attrs.contains(r#"y="100""#))
            })
            .filter_map(|t| t.split('>').nth(1)?.chars().next())
            .collect();
        assert_eq!(
            resting, "20604",
            "the first digit of every strip is the final one"
        );
        assert!(svg.contains(">,</text>"));
        assert!(svg.contains("--h:-80px"), "leading 2 rolls two steps");
        assert!(svg.contains("--h:-400px"), "a later 0 makes a full turn");
    }

    #[test]
    fn truck_reaches_columns_in_order() {
        let (early, late) = (tail_time(30.0, 900.0), tail_time(800.0, 900.0));
        assert!(TRUCK_START < early && early < late && late < TRUCK_START + TRUCK_DRIVE);
    }

    #[test]
    fn bar_segments_fill_the_width_exactly() {
        let widths = bar_widths([0.84, 0.10, 0.03, 0.02, 0.005, 0.005], 780.0);
        assert!((widths.iter().sum::<f64>() - 780.0).abs() < 1e-6);
        assert!(widths.iter().all(|w| *w >= 6.0));
    }

    #[test]
    fn tiny_shares_stay_valid_xml() {
        let mut card = sample();
        card.shares[1].fraction = 0.001;
        let svg = render(&card);
        assert!(svg.contains("A&amp;B &lt;1%"));
        assert!(!svg.contains("<1%"));
    }

    #[test]
    fn month_labels_need_room() {
        assert!(month_labels(&[0, 1]).is_empty(), "no label at the end");
        assert_eq!(
            month_labels(&[0, 1, 1, 1, 2, 2, 2, 2]),
            [(1, "Feb"), (4, "Mar")]
        );
        assert_eq!(
            month_labels(&[0, 1, 2, 2, 2, 2, 2]),
            [(1, "Feb")],
            "too close is dropped"
        );
    }
}
