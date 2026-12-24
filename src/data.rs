//! Candles: load/save CSV, resample, download from Binance, synthetic random walk.
use std::fs;
use std::io::{BufRead, BufReader, BufWriter, Write}; //Can't it be optimized for perfomrance by using mmap or something like that?
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub type Res<T> = Result<T, Box<dyn std::error::Error>>;

#[derive(Clone, Copy, Debug)]
pub struct Candle {
    /// Bar open time, milliseconds since Unix epoch (UTC).
    pub ts: i64, //timestamp in milliseconds since Unix epoch (UTC)
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    pub volume: f64,
}

pub fn save_csv(path: &str, candles: &[Candle]) -> Res<()> {
    if let Some(dir) = std::path::Path::new(path).parent() {
        if !dir.as_os_str().is_empty() {
            fs::create_dir_all(dir)?;
        } //purpose of std::path::Path::new(path).parent() is to get the parent directory of the specified path. This is useful when you want to create any necessary directories before saving a file to that path. If the parent directory does not exist, the code will create it using fs::create_dir_all(dir)?.
    }
    let mut w = BufWriter::new(fs::File::create(path)?);
    writeln!(w, "ts,open,high,low,close,volume")?; // write CSV header
    for c in candles {
        writeln!(w, "{},{},{},{},{},{}", c.ts, c.open, c.high, c.low, c.close, c.volume)?;
    }
    Ok(()) //perhaps we can rewrite for performance?
}

pub fn load_csv(path: &str) -> Res<Vec<Candle>> {
    let r = BufReader::new(fs::File::open(path)?);
    let mut out = Vec::new();
    for (n, line) in r.lines().enumerate() {
        let line = line?;
        if n == 0 || line.trim().is_empty() {
            continue;
        }
        let f: Vec<&str> = line.split(',').collect();
        if f.len() < 6 {
            return Err(format!("{path}: line {} has {} fields, expected 6", n + 1, f.len()).into());
        }
        out.push(Candle {
            ts: f[0].parse()?,
            open: f[1].parse()?,
            high: f[2].parse()?,
            low: f[3].parse()?,
            close: f[4].parse()?,
            volume: f[5].parse()?,
        });
    }
    Ok(out)
}

/// Aggregate 1-minute candles into `minutes`-minute candles.
pub fn resample(candles: &[Candle], minutes: i64) -> Vec<Candle> {
    if minutes <= 1 {
        return candles.to_vec();
    }
    let step = minutes * 60_000;
    // Reserve roughly one output candle per `minutes` input candles.
    let mut out: Vec<Candle> = Vec::with_capacity(candles.len() / minutes as usize + 1);
    for c in candles {
        let bucket = c.ts - c.ts.rem_euclid(step);
        match out.last_mut() {
            Some(b) if b.ts == bucket => {
                b.high = b.high.max(c.high);
                b.low = b.low.min(c.low);
                b.close = c.close;
                b.volume += c.volume;
            }
            _ => out.push(Candle { ts: bucket, ..*c }),
        }
    }
    out
}

/// Download spot klines from Binance's public REST API (no API key needed.
//Why not gRPC?
//verify 
pub fn fetch_binance(base: &str, symbol: &str, interval: &str, days: i64) -> Res<Vec<Candle>> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis() as i64;
    let mut start = now - days * 86_400_000;
    let mut out: Vec<Candle> = Vec::new();
    loop {
        let url = format!(
            "{base}/api/v3/klines?symbol={symbol}&interval={interval}&startTime={start}&limit=1000"
        );
        let rows: serde_json::Value = ureq::get(&url).call()?.into_json()?;
        let rows = rows.as_array().ok_or("unexpected response (not an array)")?;
        if rows.is_empty() {
            break;
        }
        let num = |v: &serde_json::Value| -> Res<f64> {
            Ok(v.as_str().ok_or("expected string number")?.parse()?)
        };
        for r in rows {
            let close_time = r[6].as_i64().ok_or("bad closeTime")?;
            if close_time > now {
                continue; // bar still forming
            }
            out.push(Candle {
                ts: r[0].as_i64().ok_or("bad openTime")?,
                open: num(&r[1])?,
                high: num(&r[2])?,
                low: num(&r[3])?,
                close: num(&r[4])?,
                volume: num(&r[5])?,
            });
        }
        let last = rows.last().unwrap()[0].as_i64().ok_or("bad openTime")?;
        eprint!("\r  {} bars, up to {}", out.len(), fmt_ts(last));
        if rows.len() < 1000 {
            break;
        }
        start = last + 1;
        std::thread::sleep(Duration::from_millis(120)); // stay well under rate limits
    }
    eprintln!();
    Ok(out)
}

/// Driftless geometric random walk. No strategy can have an edge on this, so any
/// "profit" a strategy shows here is a bug or luck. Use it as a null test.
pub fn synth(bars: usize, seed: u64) -> Vec<Candle> {
    let mut s = seed.max(1);
    let mut uni = move || {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        ((s >> 11) as f64 + 0.5) / (1u64 << 53) as f64
    };
    let mut gauss = move || {
        let (u1, u2) = (uni(), uni());
        (-2.0 * u1.ln()).sqrt() * (2.0 * std::f64::consts::PI * u2).cos()
    };
    let vol = 0.0007; // per-minute, roughly 2.7% per day
    let mut px = 50_000.0_f64;
    let mut out = Vec::with_capacity(bars);
    for i in 0..bars {
        let open = px;
        let close = open * (vol * gauss()).exp();
        let high = open.max(close) * (1.0 + 0.3 * vol * gauss().abs());
        let low = open.min(close) * (1.0 - 0.3 * vol * gauss().abs());
        out.push(Candle { ts: 1_700_000_040_000 + i as i64 * 60_000, open, high, low, close, volume: 1.0 });
        px = close;
    }
    out
}

/// Milliseconds since epoch -> "YYYY-MM-DD HH:MM" (UTC).
pub fn fmt_ts(ms: i64) -> String {
    let secs = ms.div_euclid(1000);
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02}", rem / 3600, (rem % 3600) / 60)
}
