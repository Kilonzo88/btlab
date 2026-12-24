//! Bar-level backtest engine and metrics.
//!
//! Fills: a target set on bar i is executed at the open of bar i+1, moved
//! against you by `slip`, and charged `fee` on entry and on exit.
use crate::data::Candle;

#[derive(Clone, Copy)]
pub struct Costs {
    /// Fee per side as a fraction (0.001 = 0.1%).
    pub fee: f64,
    /// Slippage per side as a fraction.
    pub slip: f64,
}

pub struct Trade {
    pub bars: usize,
    /// Return before fees and slippage.
    pub gross: f64,
    /// Return after fees and slippage.
    pub net: f64,
}

pub struct Report {
    pub trades: Vec<Trade>,
    pub total_return: f64,
    pub max_drawdown: f64,
    pub buy_hold: f64,
    pub exposure: f64,
}

pub fn run(c: &[Candle], targets: &[i8], costs: Costs, allow_short: bool) -> Report {
    let n = c.len();
    let mut trades = Vec::new();
    let (mut pos, mut entry_raw, mut entry_fill, mut entry_i) = (0i8, 0.0, 0.0, 0usize);
    let (mut eq, mut peak, mut max_dd, mut in_mkt) = (1.0_f64, 1.0_f64, 0.0_f64, 0usize);

    let mut close_pos = |pos: i8, px: f64, entry_raw: f64, entry_fill: f64, bars: usize, eq: &mut f64| {
        let d = pos as f64;
        let exit_fill = px * (1.0 - d * costs.slip);
        let gross = d * (px / entry_raw - 1.0);
        let net = d * (exit_fill / entry_fill - 1.0) - 2.0 * costs.fee;
        *eq *= 1.0 + net;
        trades.push(Trade { bars, gross, net });
    };

    for i in 0..n {
        if i > 0 {
            let mut want = targets[i - 1];
            if !allow_short && want < 0 {
                want = 0;
            }
            if want != pos {
                let o = c[i].open;
                if pos != 0 {
                    close_pos(pos, o, entry_raw, entry_fill, i - entry_i, &mut eq);
                }
                if want != 0 {
                    entry_raw = o;
                    entry_fill = o * (1.0 + want as f64 * costs.slip);
                    entry_i = i;
                }
                pos = want;
            }
        }
        // Mark to market at the close so drawdown includes open positions.
        let mtm = if pos != 0 {
            in_mkt += 1;
            eq * (1.0 + pos as f64 * (c[i].close / entry_fill - 1.0) - costs.fee)
        } else {
            eq
        };
        peak = peak.max(mtm);
        max_dd = max_dd.max(1.0 - mtm / peak);
    }
    if pos != 0 && n > 0 {
        close_pos(pos, c[n - 1].close, entry_raw, entry_fill, n - 1 - entry_i, &mut eq);
    }

    Report {
        trades,
        total_return: eq - 1.0,
        max_drawdown: max_dd,
        buy_hold: if n > 1 { c[n - 1].close / c[0].open - 1.0 } else { 0.0 },
        exposure: if n > 0 { in_mkt as f64 / n as f64 } else { 0.0 },
    }
}

impl Report {
    pub fn n(&self) -> usize {
        self.trades.len()
    }
    fn mean(&self, f: impl Fn(&Trade) -> f64) -> f64 {
        if self.trades.is_empty() { 0.0 } else { self.trades.iter().map(f).sum::<f64>() / self.n() as f64 }
    }
    /// Average net return per trade, in basis points (1 bp = 0.01%).
    pub fn net_bps(&self) -> f64 {
        self.mean(|t| t.net) * 1e4
    }
    pub fn gross_bps(&self) -> f64 {
        self.mean(|t| t.gross) * 1e4
    }
    pub fn win_rate(&self) -> f64 {
        self.mean(|t| if t.net > 0.0 { 1.0 } else { 0.0 })
    }
    pub fn profit_factor(&self) -> f64 {
        let win: f64 = self.trades.iter().filter(|t| t.net > 0.0).map(|t| t.net).sum();
        let loss: f64 = self.trades.iter().filter(|t| t.net < 0.0).map(|t| -t.net).sum();
        if loss == 0.0 { f64::INFINITY } else { win / loss }
    }

    pub fn print(&self, label: &str) {
        println!("  {label}");
        println!("    trades            {:>10}", self.n());
        println!("    win rate          {:>9.1}%", self.win_rate() * 100.0);
        println!("    avg trade, gross  {:>8.1} bp   (before fees and slippage)", self.gross_bps());
        println!("    avg trade, net    {:>8.1} bp   (what you keep)", self.net_bps());
        println!("    profit factor     {:>10.2}", self.profit_factor());
        println!("    avg bars held     {:>10.1}", self.mean(|t| t.bars as f64));
        println!("    time in market    {:>9.1}%", self.exposure * 100.0);
        println!("    total return      {:>9.1}%", self.total_return * 100.0);
        println!("    max drawdown      {:>9.1}%", self.max_drawdown * 100.0);
        println!("    buy and hold      {:>9.1}%", self.buy_hold * 100.0);
    }
}
