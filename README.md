# btlab

A small lab for finding out whether a trading idea would have made money in the past, before any real money is involved.

This README has two parts. **Part 1** explains the thinking in plain language. **Part 2** is the technical reference.

---

# Part 1: The thinking

## What problem does this solve?

Trading ideas are easy to collect: moving averages, RSI, candlestick patterns. What is hard is knowing which of them actually make money. Most do not, once trading costs are counted.

btlab answers one question about an idea:

> If I had followed this rule mechanically over the last few months, after paying fees, would I have made or lost money?

Its main job is to **reject bad ideas cheaply**. An idea that fails here cost a few minutes instead of real money.

## How it works, in five steps

```
price history -> bars -> strategy decides -> simulator trades -> report
```

1. **Get price history.** It downloads past prices from Binance. This is public data; no account is needed.
2. **Cut it into bars.** Prices are grouped into time slices, for example 15 minutes each. Each slice records the opening, highest, lowest and closing price, plus the volume traded (OHLCV).
3. **Ask the strategy.** At the end of every bar, the strategy answers one question: *what do I want to hold right now?* Long (holding), flat (nothing) or short (betting on a fall).
4. **Simulate the trades.** When the answer changes, the simulator makes the trade with pretend money, charging realistic costs.
5. **Report.** It prints how the rule did.

## Three safeguards against fooling yourself

Past data makes it easy to produce results that look good and mean nothing. The lab has three guards.

**1. No peeking at the future.**
A decision made when one bar closes is carried out at the *next* bar's opening price. A rule can never trade at a price it could not have got.

**2. Tune on one part, judge on another.**
History is split in two. The first 70% is *in-sample*: the practice paper, where you may adjust settings. The last 30% is *out-of-sample*: the exam, which the rule has never seen. Only the exam result counts.

**3. The random-data test.**
The lab can generate fake prices that move purely by chance. Nothing can reliably profit from those. If a strategy "wins" on them, the cause is luck or a bug.

## Why costs get so much attention

Every buy and every sell pays a fee, and the price you get is slightly worse than the one you saw (slippage). With the default settings, one complete trade costs about **0.24%**.

That sounds small. But a strategy whose average trade earns 0.15% before costs then *loses* 0.09% per trade. The report shows both numbers side by side so you can see what costs took.

## How to read the result

Look at the **out-of-sample** block and check, in this order:

1. **avg trade, net**: profit per trade after costs. Negative means the rule loses.
2. **trades**: how many trades the result rests on. A few dozen or fewer is too little to trust.
3. **max drawdown**: the worst fall along the way. Could you live through it?

A good result means "worth testing more carefully". It never means "safe to trade".

## What this is not

- Not a trading bot. It places no orders and touches no account.
- Not a prediction. The past does not guarantee the future.
- Not the last step. Ideas that survive go on to paper trading, a testnet, and only then small real trades.

---

# Part 2: Technical reference

## Requirements

Rust (stable) with Cargo. Internet access for the `fetch` command only.

## Quick start

```
cargo build --release
./target/release/btlab fetch --symbol BTCUSDT --days 180
./target/release/btlab run   --data data/btcusdt_1m.csv --strategy sma:20:100 --tf 15
./target/release/btlab sweep --data data/btcusdt_1m.csv --tf 15
```

| Line | What it does |
|---|---|
| `cargo build --release` | Compiles the program. Needed once, and again after code changes. |
| `fetch` | Downloads 180 days of 1-minute BTC/USDT bars to `data/btcusdt_1m.csv`. |
| `run` | Tests one strategy on 15-minute bars and prints the two-block report. |
| `sweep` | Tests the moving-average strategy at many settings and prints a comparison table. |

If `api.binance.com` is unreachable, add `--base https://data-api.binance.vision` to `fetch`.

## Random-data test

```
./target/release/btlab synth
./target/release/btlab run --data data/synth_1m.csv --strategy rsi:14:30:55
```

Run every new strategy on this first.

## Strategies

| Code | Idea | The numbers |
|---|---|---|
| `sma:20:100` | Hold while the fast average is above the slow one | fast length, slow length |
| `rsi:14:30:55` | Buy when RSI drops low, sell when it recovers | RSI length, buy below, exit above |
| `engulf:12` | Trade in the direction of an engulfing candle | bars to hold |

## Options for `run` and `sweep`

| Option | Default | Meaning |
|---|---|---|
| `--data` | required | CSV file of 1-minute bars |
| `--tf` | 15 | Bar size in minutes |
| `--fee-bps` | 10 | Fee per side in basis points (10 = 0.10%). Use 7.5 if you pay Binance fees in BNB. |
| `--slip-bps` | 2 | Slippage per side in basis points |
| `--split` | 0.7 | Share of history used as in-sample |
| `--short` | off | Allow short positions. Plain spot is long-only. |

One basis point is 0.01%.

## Options for `fetch`

| Option | Default |
|---|---|
| `--symbol` | BTCUSDT |
| `--days` | 180 |
| `--interval` | 1m |
| `--out` | data/SYMBOL_1m.csv |
| `--base` | https://api.binance.com |

## Report fields

| Field | Meaning |
|---|---|
| trades | Completed trades |
| win rate | Share of trades with a net profit |
| avg trade, gross | Average return per trade before costs, in basis points |
| avg trade, net | Average return per trade after costs, in basis points |
| profit factor | Total won divided by total lost; above 1 is profitable |
| avg bars held | Typical trade length |
| time in market | Share of bars with a position open |
| total return | Account growth over the period |
| max drawdown | Largest fall from a peak, counting open positions |
| buy and hold | Return from buying at the start and doing nothing |

## How fills are simulated

- A target set at bar `i`'s close is executed at bar `i+1`'s open.
- Entry price is moved against you by the slippage; so is the exit price.
- The fee is charged on entry and on exit.
- A switch from long to short closes and reopens at the same open.
- A position still open at the end is closed at the last close.
- Each trade uses the whole account.

## Code layout

| File | Contents |
|---|---|
| `src/data.rs` | `Candle`, CSV load/save, resampling, Binance download, random walk |
| `src/indicators.rs` | SMA, RSI |
| `src/strategy.rs` | `Strategy` trait, three examples, `parse()` |
| `src/backtest.rs` | Simulator, `Trade`, `Report` |
| `src/main.rs` | Command line |

Data flows one way: `CSV -> resample -> Strategy::targets -> backtest::run -> Report`.

## Adding a strategy

1. Add a struct in `src/strategy.rs` and implement `Strategy`.
2. Add a line for it in `parse()`.
3. `targets()[i]` must use only `candles[0..=i]`. Reading later bars is lookahead and invalidates the result. The compiler will not catch it.

## CSV format

```
ts,open,high,low,close,volume
```

`ts` is the bar's opening time in milliseconds since the Unix epoch (UTC). Any market can be tested by supplying 1-minute bars in this layout.

## Known limits

- Bar-level only: no order book, no partial fills, no stop orders inside a bar.
- One market, one position at a time, full size each trade.
- No funding or borrowing costs on shorts.
- Slippage is an assumption, not a measurement.
- No automated tests yet for the trade arithmetic.
- The Binance download has not been run against the live service by its author.
