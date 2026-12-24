//! Indicators. Each returns a Vec aligned with the input; NaN until warmed up.

pub fn sma(x: &[f64], n: usize) -> Vec<f64> {
    let mut out = vec![f64::NAN; x.len()];
    let mut sum = 0.0;
    for i in 0..x.len() {
        sum += x[i];
        if i >= n {
            sum -= x[i - n];
        }
        if i + 1 >= n {
            out[i] = sum / n as f64;
        }
    }
    out
}

/// Wilder's RSI.
pub fn rsi(x: &[f64], n: usize) -> Vec<f64> {
    let mut out = vec![f64::NAN; x.len()];
    let (mut up, mut dn) = (0.0, 0.0);
    for i in 1..x.len() {
        let d = x[i] - x[i - 1];
        let (g, l) = (d.max(0.0), (-d).max(0.0));
        if i <= n {
            up += g / n as f64;
            dn += l / n as f64;
        } else {
            up = (up * (n as f64 - 1.0) + g) / n as f64;
            dn = (dn * (n as f64 - 1.0) + l) / n as f64;
        }
        if i >= n {
            out[i] = if dn == 0.0 { 100.0 } else { 100.0 - 100.0 / (1.0 + up / dn) };
        }
    }
    out
}
