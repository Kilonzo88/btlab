//! Strategies turn candles into a target position per bar.
//!
//! THE ONE RULE: `targets()[i]` may only use candles[0..=i]. The engine trades
//! at the OPEN of bar i+1, so a decision made on bar i's close is realistic.
//! Peeking at i+1 or later is lookahead and makes any result worthless.
use crate::data::Candle;
use crate::indicators::{rsi, sma};

pub trait Strategy {
    fn name(&self) -> String;
    /// +1 = long, 0 = flat, -1 = short, for each bar.
    fn targets(&self, candles: &[Candle]) -> Vec<i8>;
}

fn closes(c: &[Candle]) -> Vec<f64> {
    c.iter().map(|c| c.close).collect()
}

/// Long while fast SMA > slow SMA, short while below.
pub struct SmaCross {
    pub fast: usize,
    pub slow: usize,
}
impl Strategy for SmaCross {
    fn name(&self) -> String {
        format!("sma:{}:{}", self.fast, self.slow)
    }
    fn targets(&self, c: &[Candle]) -> Vec<i8> {
        let x = closes(c);
        let (f, s) = (sma(&x, self.fast), sma(&x, self.slow));
        (0..c.len())
            .map(|i| if s[i].is_nan() { 0 } else if f[i] > s[i] { 1 } else { -1 })
            .collect()
    }
}

/// Mean reversion: go long when RSI drops below `buy`, exit when it rises above `exit`.
pub struct RsiRevert {
    pub period: usize,
    pub buy: f64,
    pub exit: f64,
}
impl Strategy for RsiRevert {
    fn name(&self) -> String {
        format!("rsi:{}:{}:{}", self.period, self.buy, self.exit)
    }
    fn targets(&self, c: &[Candle]) -> Vec<i8> {
        let r = rsi(&closes(c), self.period);
        let mut pos = 0i8;
        r.iter()
            .map(|&v| {
                if !v.is_nan() {
                    if pos == 0 && v < self.buy {
                        pos = 1;
                    } else if pos == 1 && v > self.exit {
                        pos = 0;
                    }
                }
                pos
            })
            .collect()
    }
}

/// Bullish engulfing -> long for `hold` bars; bearish engulfing -> short for `hold` bars.
pub struct Engulfing {
    pub hold: usize,
}
impl Strategy for Engulfing {
    fn name(&self) -> String {
        format!("engulf:{}", self.hold)
    }
    fn targets(&self, c: &[Candle]) -> Vec<i8> {
        let mut out = vec![0i8; c.len()];
        let (mut pos, mut left) = (0i8, 0usize);
        for i in 1..c.len() {
            let (p, b) = (&c[i - 1], &c[i]);
            let bull = p.close < p.open && b.close > b.open && b.open <= p.close && b.close >= p.open;
            let bear = p.close > p.open && b.close < b.open && b.open >= p.close && b.close <= p.open;
            if bull {
                pos = 1;
                left = self.hold;
            } else if bear {
                pos = -1;
                left = self.hold;
            } else if left > 0 {
                left -= 1;
                if left == 0 {
                    pos = 0;
                }
            }
            out[i] = pos;
        }
        out
    }
}

/// Parse "sma:20:100", "rsi:14:30:55", "engulf:12".
pub fn parse(spec: &str) -> Result<Box<dyn Strategy>, String> {
    let p: Vec<&str> = spec.split(':').collect();
    let num = |i: usize| -> Result<f64, String> {
        p.get(i)
            .ok_or(format!("'{spec}': missing parameter {i}"))?
            .parse::<f64>()
            .map_err(|e| format!("'{spec}': {e}"))
    };
    match p[0] {
        "sma" => Ok(Box::new(SmaCross { fast: num(1)? as usize, slow: num(2)? as usize })),
        "rsi" => Ok(Box::new(RsiRevert { period: num(1)? as usize, buy: num(2)?, exit: num(3)? })),
        "engulf" => Ok(Box::new(Engulfing { hold: num(1)? as usize })),
        other => Err(format!("unknown strategy '{other}' (try sma:20:100, rsi:14:30:55, engulf:12)")),
    }
}
