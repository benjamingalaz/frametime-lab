//! Frame-time analysis. Everything here works on a plain list of milliseconds,
//! so it can be tested without a game, a GPU or a log file.

/// Frames on each side used to decide what "normal" was around a given frame.
const WINDOW: usize = 30;
/// A stutter takes at least this many times the local median...
const RATIO: f64 = 2.0;
/// ...and at least this many extra milliseconds, so 2 ms vs 1 ms does not count.
const MIN_EXTRA_MS: f64 = 8.0;

/// Frame-time columns, in order of preference.
const COLUMNS: [&str; 3] = ["FrameTime", "MsBetweenPresents", "MsBetweenAppStart"];

#[derive(Debug, Clone, PartialEq)]
pub struct Stutter {
    /// Seconds since the start of the log.
    pub at: f64,
    pub ms: f64,
    /// Median of the frames around it.
    pub normal: f64,
}

#[derive(Debug, Clone)]
pub struct Report {
    pub frames: usize,
    pub seconds: f64,
    pub avg_fps: f64,
    pub median_ms: f64,
    pub p99_ms: f64,
    /// FPS of the average frame among the slowest 1%.
    pub low_1: f64,
    /// FPS of the average frame among the slowest 0.1%.
    pub low_01: f64,
    pub stutters: Vec<Stutter>,
}

/// Splits one CSV line, honouring double quotes.
fn split(line: &str) -> Vec<String> {
    let (mut out, mut cell, mut quoted) = (Vec::new(), String::new(), false);
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                cell.push('"');
                chars.next();
            }
            '"' => quoted = !quoted,
            ',' if !quoted => out.push(std::mem::take(&mut cell)),
            _ => cell.push(c),
        }
    }
    out.push(cell);
    out.into_iter().map(|c| c.trim().to_string()).collect()
}

/// Reads frame times from a CSV log.
///
/// `column` overrides the automatic choice. `app` keeps only one process, for
/// logs that recorded several at once.
pub fn parse(csv: &str, column: Option<&str>, app: Option<&str>) -> Result<Vec<f64>, String> {
    let mut lines = csv.trim_start_matches('\u{feff}').lines().filter(|l| !l.trim().is_empty());
    let header = split(lines.next().ok_or("the file is empty")?);
    let find = |name: &str| header.iter().position(|h| h.eq_ignore_ascii_case(name));

    let time = match column {
        Some(name) => find(name).ok_or(format!("no column called {name}"))?,
        None => COLUMNS.iter().find_map(|c| find(c)).ok_or(format!(
            "no frame-time column found (looked for {}). Pick one with --column. This file has: {}",
            COLUMNS.join(", "),
            header.join(", ")
        ))?,
    };
    let app_col = find("Application");
    if app.is_some() && app_col.is_none() {
        return Err("--app needs an Application column, and this file has none".into());
    }

    let (mut out, mut apps) = (Vec::new(), Vec::<String>::new());
    for line in lines {
        let row = split(line);
        if let Some(name) = app_col.and_then(|i| row.get(i)) {
            if app.is_some_and(|a| !name.eq_ignore_ascii_case(a)) {
                continue;
            }
            if !apps.contains(name) {
                apps.push(name.clone());
            }
        }
        // Missing values are written as NA, and the first frame is often 0.
        if let Some(ms) = row.get(time).and_then(|v| v.parse::<f64>().ok()) {
            if ms.is_finite() && ms > 0.0 {
                out.push(ms);
            }
        }
    }
    if apps.len() > 1 {
        return Err(format!("this log mixes {} programs. Pick one with --app: {}", apps.len(), apps.join(", ")));
    }
    if out.is_empty() {
        return Err("no usable frames".into());
    }
    Ok(out)
}

fn sorted(v: &[f64]) -> Vec<f64> {
    let mut s = v.to_vec();
    s.sort_by(f64::total_cmp);
    s
}

/// Nearest-rank percentile of an already sorted list.
fn percentile(sorted: &[f64], p: f64) -> f64 {
    let rank = (p / 100.0 * sorted.len() as f64).ceil() as usize;
    sorted[rank.clamp(1, sorted.len()) - 1]
}

/// FPS of the mean frame among the slowest `share` of the log.
fn low(sorted: &[f64], share: f64) -> f64 {
    let n = ((sorted.len() as f64 * share).ceil() as usize).max(1);
    1000.0 * n as f64 / sorted[sorted.len() - n..].iter().sum::<f64>()
}

fn find_stutters(frames: &[f64]) -> Vec<Stutter> {
    let (mut out, mut clock) = (Vec::new(), 0.0);
    for (i, &ms) in frames.iter().enumerate() {
        // The median is only worth computing for frames that could qualify.
        if ms > MIN_EXTRA_MS {
            let around = &frames[i.saturating_sub(WINDOW)..(i + WINDOW + 1).min(frames.len())];
            let normal = percentile(&sorted(around), 50.0);
            if ms >= normal * RATIO && ms - normal >= MIN_EXTRA_MS {
                out.push(Stutter { at: clock / 1000.0, ms, normal });
            }
        }
        clock += ms;
    }
    out
}

/// Panics if `frames` is empty; `parse` never returns an empty list.
pub fn analyze(frames: &[f64]) -> Report {
    let s = sorted(frames);
    let total: f64 = frames.iter().sum();
    Report {
        frames: frames.len(),
        seconds: total / 1000.0,
        avg_fps: 1000.0 * frames.len() as f64 / total,
        median_ms: percentile(&s, 50.0),
        p99_ms: percentile(&s, 99.0),
        low_1: low(&s, 0.01),
        low_01: low(&s, 0.001),
        stutters: find_stutters(frames),
    }
}

/// Shrinks the log to `width` buckets, keeping the slowest frame of each one.
/// Averaging here would hide exactly what we are looking for.
pub fn peaks(frames: &[f64], width: usize) -> Vec<f64> {
    let w = width.min(frames.len());
    (0..w)
        .map(|i| frames[i * frames.len() / w..(i + 1) * frames.len() / w].iter().copied().fold(0.0, f64::max))
        .collect()
}

pub fn sparkline(frames: &[f64], width: usize, max: f64) -> String {
    const BLOCKS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
    peaks(frames, width).iter().map(|v| BLOCKS[((v / max * 8.0) as usize).min(7)]).collect()
}

/// The slowest frame of each bucket, as (seconds since the start, milliseconds).
/// Placed by time and not by frame number, because a slow frame takes up more of the run.
fn timeline(frames: &[f64], width: usize) -> Vec<(f64, f64)> {
    let w = width.min(frames.len());
    let (mut out, mut clock, mut i) = (Vec::with_capacity(w), 0.0, 0);
    for bucket in 1..=w {
        let mut worst = (0.0, 0.0);
        while i < bucket * frames.len() / w {
            if frames[i] > worst.1 {
                worst = (clock / 1000.0, frames[i]);
            }
            clock += frames[i];
            i += 1;
        }
        out.push(worst);
    }
    out
}

/// A standalone SVG graph. `target` draws the frame budget as a dashed line.
pub fn svg(frames: &[f64], report: &Report, target_fps: f64) -> String {
    let (w, h, budget) = (1200.0, 360.0, 1000.0 / target_fps);
    let p = timeline(frames, 1100);
    let top = p.iter().map(|q| q.1).fold(budget * 2.0, f64::max) * 1.08;
    let y = |ms: f64| h - 40.0 - ms / top * (h - 100.0);
    let x = |at: f64| 50.0 + at / report.seconds * 1100.0;
    let line: Vec<String> = p.iter().map(|(at, ms)| format!("{:.1} {:.1}", x(*at), y(*ms))).collect();
    let dots: String = report
        .stutters
        .iter()
        .map(|s| format!("<circle cx=\"{:.1}\" cy=\"{:.1}\" r=\"5\"/>", x(s.at), y(s.ms)))
        .collect();
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {w} {h}\" font-family=\"sans-serif\" font-size=\"18\" role=\"img\" aria-label=\"Frame-time graph\">\
<rect width=\"{w}\" height=\"{h}\" rx=\"12\" fill=\"#12323d\"/>\
<text x=\"50\" y=\"38\" fill=\"#f8f1df\">{:.1} FPS average, {:.1} FPS 1% low, {} stutters</text>\
<path d=\"M50 {b:.1}H1150\" stroke=\"#b9cfca\" stroke-dasharray=\"6 8\"/>\
<text x=\"1150\" y=\"{bt:.1}\" text-anchor=\"end\" fill=\"#b9cfca\">{budget:.1} ms</text>\
<path d=\"M{}\" fill=\"none\" stroke=\"#7fcdb8\" stroke-width=\"2\" stroke-linejoin=\"round\"/><g fill=\"#e8bd5c\">{dots}</g>\
<text x=\"50\" y=\"{t:.0}\" fill=\"#b9cfca\">0 s</text><text x=\"1150\" y=\"{t:.0}\" text-anchor=\"end\" fill=\"#b9cfca\">{:.0} s</text></svg>\n",
        report.avg_fps, report.low_1, report.stutters.len(), line.join("L"), report.seconds,
        b = y(budget), bt = y(budget) + 22.0, t = h - 12.0
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 0.01
    }

    #[test]
    fn steady_log_has_no_stutter() {
        let r = analyze(&[16.0; 1000]);
        assert!(close(r.avg_fps, 62.5) && close(r.low_1, 62.5) && close(r.p99_ms, 16.0));
        assert!(r.stutters.is_empty());
    }

    #[test]
    fn same_average_different_feel() {
        let steady = vec![20.0; 600];
        let spiky: Vec<f64> = (0..600).map(|i| if i % 60 == 59 { 138.0 } else { 18.0 }).collect();
        let (a, b) = (analyze(&steady), analyze(&spiky));
        assert!(close(a.avg_fps, b.avg_fps));
        assert_eq!(b.stutters.len(), 10);
        assert!(b.low_1 < a.low_1 / 5.0);
    }

    #[test]
    fn lows_average_the_slowest_frames() {
        let mut f = vec![10.0; 198];
        f.extend([40.0, 60.0]); // slowest 1% of 200 frames
        assert!(close(analyze(&f).low_1, 20.0));
        assert!(close(analyze(&f).low_01, 1000.0 / 60.0));
    }

    #[test]
    fn slower_scene_is_not_a_stutter() {
        let mut f = vec![10.0; 300];
        f.extend(vec![19.0; 300]);
        assert!(analyze(&f).stutters.is_empty());
    }

    #[test]
    fn stutter_knows_when_it_happened() {
        let mut f = vec![10.0; 200];
        f[100] = 90.0;
        assert_eq!(analyze(&f).stutters, vec![Stutter { at: 1.0, ms: 90.0, normal: 10.0 }]);
    }

    #[test]
    fn reads_quotes_missing_values_and_bom() {
        let csv = "\u{feff}Application,FrameTime\r\n\"my, game.exe\",16.5\r\n\"my, game.exe\",NA\r\n\"my, game.exe\",0\r\n\"my, game.exe\",17\r\n";
        assert_eq!(parse(csv, None, None).unwrap(), vec![16.5, 17.0]);
    }

    #[test]
    fn mixed_programs_need_a_choice() {
        let csv = "Application,msBetweenPresents\na.exe,10\nb.exe,20\n";
        assert!(parse(csv, None, None).unwrap_err().contains("--app"));
        assert_eq!(parse(csv, None, Some("B.EXE")).unwrap(), vec![20.0]);
    }

    #[test]
    fn unknown_layout_lists_the_columns() {
        assert!(parse("time,fps\n1,60\n", None, None).unwrap_err().contains("time, fps"));
        assert_eq!(parse("time,ms\n1,60\n", Some("ms"), None).unwrap(), vec![60.0]);
    }

    #[test]
    fn graph_marks_stutters_where_the_line_peaks() {
        let mut f = vec![10.0; 5000];
        f[1000] = 90.0;
        f[1500] = 200.0;
        let r = analyze(&f);
        let line = timeline(&f, 1100);
        assert_eq!(r.stutters.len(), 2);
        assert!(r.stutters.iter().all(|s| line.contains(&(s.at, s.ms))));
    }

    #[test]
    fn peaks_keep_the_worst_frame() {
        let mut f = vec![10.0; 1000];
        f[503] = 99.0;
        let p = peaks(&f, 10);
        assert_eq!((p.len(), p[5], p[4]), (10, 99.0, 10.0));
        assert_eq!(peaks(&[1.0, 2.0], 60).len(), 2);
    }
}
