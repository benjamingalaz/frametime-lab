use frametime_lab::{analyze, parse, sparkline, svg, Report};
use std::process::ExitCode;

const HELP: &str = "frametime-lab: find the stutter your FPS average hides

Usage: frametime-lab <log.csv> [second.csv] [options]

With two logs, it compares them.

Options:
  --app <name.exe>    keep one program from a log that recorded several
  --column <name>     frame-time column, in milliseconds (default: automatic)
  --target <fps>      frame rate you are aiming for (default: 60)
  --svg <file.svg>    save a graph of the first log
  -h, --help          show this help
  -V, --version       show the version";

struct Args {
    files: Vec<String>,
    app: Option<String>,
    column: Option<String>,
    target: f64,
    svg: Option<String>,
}

fn args() -> Result<Args, String> {
    let mut a = Args { files: vec![], app: None, column: None, target: 60.0, svg: None };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        let mut value = || it.next().ok_or(format!("{arg} needs a value"));
        match arg.as_str() {
            "-h" | "--help" => {
                println!("{HELP}");
                std::process::exit(0)
            }
            "-V" | "--version" => {
                println!("frametime-lab {}", env!("CARGO_PKG_VERSION"));
                std::process::exit(0)
            }
            "--app" => a.app = Some(value()?),
            "--column" => a.column = Some(value()?),
            "--svg" => a.svg = Some(value()?),
            "--target" => {
                a.target = value()?.parse().ok().filter(|t: &f64| *t > 0.0 && t.is_finite()).ok_or("--target must be a number above 0")?
            }
            s if s.starts_with('-') => return Err(format!("unknown option {s}")),
            _ => a.files.push(arg),
        }
    }
    match a.files.len() {
        1 | 2 => Ok(a),
        0 => Err("which log? Try --help".into()),
        _ => Err("two logs at most".into()),
    }
}

fn print(name: &str, frames: &[f64], r: &Report, budget: f64, top: f64) {
    println!("\n{name}  ({} frames, {:.1} s)", r.frames, r.seconds);
    println!("  {}", sparkline(frames, 60, top));
    println!("  average    {:>7.1} FPS", r.avg_fps);
    println!("  1% low     {:>7.1} FPS", r.low_1);
    println!("  0.1% low   {:>7.1} FPS", r.low_01);
    println!("  median     {:>7.1} ms", r.median_ms);
    println!("  p99        {:>7.1} ms", r.p99_ms);
    // Half a millisecond of tolerance: a capped game hovers around its budget.
    let over = frames.iter().filter(|f| **f > budget + 0.5).count();
    println!("  over budget{:>7.1} %   (budget {budget:.1} ms)", 100.0 * over as f64 / frames.len() as f64);
    println!("  stutters   {:>7}", r.stutters.len());
    let mut worst = r.stutters.clone();
    worst.sort_by(|a, b| b.ms.total_cmp(&a.ms));
    for s in worst.iter().take(3) {
        println!("    at {:>6.1} s: {:.1} ms, when {:.1} ms was normal", s.at, s.ms, s.normal);
    }
}

fn run() -> Result<(), String> {
    let a = args()?;
    let mut logs = vec![];
    for f in &a.files {
        let bytes = std::fs::read(f).map_err(|e| format!("{f}: {e}"))?;
        let frames = parse(&String::from_utf8_lossy(&bytes), a.column.as_deref(), a.app.as_deref()).map_err(|e| format!("{f}: {e}"))?;
        let report = analyze(&frames);
        logs.push((f, frames, report));
    }
    let budget = 1000.0 / a.target;
    // One scale for both logs, so the graphs can be compared by eye.
    let top = logs.iter().flat_map(|l| l.1.iter().copied()).fold(budget * 2.0, f64::max);
    for (name, frames, r) in &logs {
        print(name, frames, r, budget, top);
    }
    if let [(_, _, x), (_, _, y)] = &logs[..] {
        println!("\nsecond against first");
        let diff = |a: f64, b: f64| if (b - a).abs() < 0.05 { 0.0 } else { b - a };
        println!("  average    {:>+7.1} FPS", diff(x.avg_fps, y.avg_fps));
        println!("  1% low     {:>+7.1} FPS", diff(x.low_1, y.low_1));
        println!("  stutters   {:>+7}", y.stutters.len() as i64 - x.stutters.len() as i64);
    }
    if let Some(path) = &a.svg {
        std::fs::write(path, svg(&logs[0].1, &logs[0].2, a.target)).map_err(|e| format!("{path}: {e}"))?;
        println!("\ngraph saved to {path}");
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("frametime-lab: {e}");
            ExitCode::FAILURE
        }
    }
}
