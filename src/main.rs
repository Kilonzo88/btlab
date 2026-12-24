mod backtest;
mod data;
mod indicators;
mod strategy;

use backtest::{run, Costs};
use data::{fmt_ts, Candle, Res};
use std::collections::HashMap;
use strategy::Strategy;

const USAGE: &str = "\
btlab - a small lab for testing trading ideas against history

  btlab fetch  [--symbol BTCUSDT] [--interval 1m] [--days 180] [--out data/btcusdt_1m.csv]
  btlab synth  [--bars 260000] [--seed 7] [--out data/synth_1m.csv]
  btlab run    --data FILE --strategy SPEC [common options]
  btlab sweep  --data FILE [common options]      (grid search of sma:FAST:SLOW)

Strategies:  sma:20:100   rsi:14:30:55   engulf:12
Common options:
  --tf 15         bar size in minutes, resampled from 1m data (default 15)
  --fee-bps 10    fee per side in basis points (10 = 0.10%)
  --slip-bps 2    slippage per side in basis points
  --split 0.7     fraction of history used as in-sample; the rest is out-of-sample
  --short         allow short positions (not available on plain spot)
";

fn main() {
    if let Err(e) = real_main() {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

struct Args(HashMap<String, String>);
impl Args {
    fn parse(raw: &[String]) -> Res<Args> {
        let mut m = HashMap::new();
        let mut i = 0;
        while i < raw.len() {
            let k = raw[i].strip_prefix("--").ok_or(format!("unexpected argument '{}'", raw[i]))?;
            if i + 1 < raw.len() && !raw[i + 1].starts_with("--") {
                m.insert(k.to_string(), raw[i + 1].clone());
                i += 2;
            } else {
                m.insert(k.to_string(), "true".into());
                i += 1;
            }
        }
        Ok(Args(m))
    }
    fn str(&self, k: &str, default: &str) -> String {
        self.0.get(k).cloned().unwrap_or_else(|| default.to_string())
    }
    fn num<T: std::str::FromStr>(&self, k: &str, default: T) -> Res<T> {
        match self.0.get(k) {
            Some(v) => v.parse().map_err(|_| format!("--{k}: cannot parse '{v}'").into()),
            None => Ok(default),
        }
    }
    fn req(&self, k: &str) -> Res<String> {
        self.0.get(k).cloned().ok_or_else(|| format!("missing --{k}").into())
    }
    fn flag(&self, k: &str) -> bool {
        self.0.contains_key(k)
    }
}

struct Setup {
    candles: Vec<Candle>,
    split: usize,
    costs: Costs,
    short: bool,
}

fn setup(a: &Args) -> Res<Setup> {
    let raw = data::load_csv(&a.req("data")?)?;
    let tf: i64 = a.num("tf", 15)?;
    let candles = data::resample(&raw, tf);
    if candles.len() < 500 {
        return Err(format!("only {} bars after resampling; need more history", candles.len()).into());
    }
    let frac: f64 = a.num("split", 0.7)?;
    let split = ((candles.len() as f64) * frac) as usize;
    let costs = Costs { fee: a.num("fee-bps", 10.0)? / 1e4, slip: a.num("slip-bps", 2.0)? / 1e4 };
    println!(
        "{} bars of {}m, {} -> {}",
        candles.len(), tf, fmt_ts(candles[0].ts), fmt_ts(candles[candles.len() - 1].ts)
    );
    println!(
        "costs per side: fee {:.1} bp + slippage {:.1} bp  => a round trip costs about {:.1} bp",
        costs.fee * 1e4, costs.slip * 1e4, 2.0 * (costs.fee + costs.slip) * 1e4
    );
    println!("out-of-sample starts {}\n", fmt_ts(candles[split].ts));
    Ok(Setup { candles, split, costs, short: a.flag("short") })
}

fn eval(s: &Setup, strat: &dyn Strategy) -> (backtest::Report, backtest::Report) {
    let (is, oos) = s.candles.split_at(s.split);
    (
        run(is, &strat.targets(is), s.costs, s.short),
        run(oos, &strat.targets(oos), s.costs, s.short),
    )
}

fn real_main() -> Res<()> {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = raw.first() else {
        print!("{USAGE}");
        return Ok(());
    };
    let a = Args::parse(&raw[1..])?;
    match cmd.as_str() {
        "fetch" => {
            let symbol = a.str("symbol", "BTCUSDT");
            let out = a.str("out", &format!("data/{}_1m.csv", symbol.to_lowercase()));
            let c = data::fetch_binance(
                &a.str("base", "https://api.binance.com"),
                &symbol,
                &a.str("interval", "1m"),
                a.num("days", 180)?,
            )?;
            data::save_csv(&out, &c)?;
            println!("saved {} bars to {out}", c.len());
        }
        "synth" => {
            let out = a.str("out", "data/synth_1m.csv");
            let c = data::synth(a.num("bars", 260_000)?, a.num("seed", 7)?);
            data::save_csv(&out, &c)?;
            println!("saved {} random-walk bars to {out}", c.len());
        }
        "run" => {
            let strat = strategy::parse(&a.req("strategy")?)?;
            let s = setup(&a)?;
            let (is, oos) = eval(&s, strat.as_ref());
            println!("strategy {}{}", strat.name(), if s.short { " (long and short)" } else { " (long only)" });
            is.print("IN-SAMPLE (the part you are allowed to tune on)");
            oos.print("OUT-OF-SAMPLE (the part that counts)");
        }
        "sweep" => {
            let s = setup(&a)?;
            let mut rows = Vec::new();
            for fast in [5usize, 10, 20, 30, 50] {
                for slow in [50usize, 100, 200, 400] {
                    if fast >= slow {
                        continue;
                    }
                    let st = strategy::SmaCross { fast, slow };
                    let (is, oos) = eval(&s, &st);
                    rows.push((st.name(), is, oos));
                }
            }
            rows.sort_by(|x, y| y.1.total_return.total_cmp(&x.1.total_return));
            println!("ranked by in-sample return; check whether the ranking survives out-of-sample\n");
            println!("{:<12} | {:>7} {:>9} {:>8} | {:>7} {:>9} {:>8}", "", "IS", "IS", "IS", "OOS", "OOS", "OOS");
            println!("{:<12} | {:>7} {:>9} {:>8} | {:>7} {:>9} {:>8}", "strategy", "trades", "net bp/tr", "return%", "trades", "net bp/tr", "return%");
            for (name, is, oos) in &rows {
                println!(
                    "{:<12} | {:>7} {:>9.1} {:>8.1} | {:>7} {:>9.1} {:>8.1}",
                    name, is.n(), is.net_bps(), is.total_return * 100.0,
                    oos.n(), oos.net_bps(), oos.total_return * 100.0
                );
            }
        }
        _ => print!("{USAGE}"),
    }
    Ok(())
}
