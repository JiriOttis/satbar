use crate::period::Period;
use serde_json::Value;
use std::{
    collections::HashMap,
    ffi::c_void,
    io,
    ptr::{null, null_mut},
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, SyncSender},
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use windows_sys::{
    Win32::{Networking::WinHttp::*, System::SystemInformation::GetLocalTime},
    core::w,
};

const INTERVAL: Duration = Duration::from_secs(15);

#[derive(Debug, Clone, Copy)]
pub struct Quote {
    pub last: f64,
    pub open: f64,
    pub high: f64,
    pub low: f64,
}

impl Quote {
    fn parse(body: &[u8]) -> Option<Self> {
        let data: Value = serde_json::from_slice(body).ok()?;
        let price = |key: &str| {
            let value = data[key].as_str()?.parse::<f64>().ok()?;
            (value.is_finite() && value > 0.).then_some(value)
        };
        let quote = Self {
            last: price("last")?,
            open: price("open_24")?,
            high: price("high")?,
            low: price("low")?,
        };
        (quote.low <= quote.high && quote.percent().is_finite()).then_some(quote)
    }

    pub fn percent(self) -> f64 {
        (self.last - self.open) / self.open * 100.
    }
}

pub fn usd(value: f64, cents: bool) -> String {
    let digits = if cents {
        format!("{value:.2}")
    } else {
        format!("{value:.0}")
    };
    let split = digits.find('.').unwrap_or(digits.len());
    let mut result = String::from("$");
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && i < split && (split - i).is_multiple_of(3) {
            result.push(',');
        }
        result.push(c);
    }
    result
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

#[derive(Clone, Copy, Debug)]
pub struct Candle {
    pub time: u64,
    pub open: f64,
    pub high: f64,
    pub low: f64,
}

// The API accepts an inclusive end time. Only keep rows from [start, end).
fn candles(body: &[u8], start: u64, end: u64) -> Option<Vec<Candle>> {
    let rows: Value = serde_json::from_slice(body).ok()?;
    let mut bars: Vec<_> = rows["data"]["ohlc"]
        .as_array()?
        .iter()
        .filter_map(|row| {
            let time = row["timestamp"].as_str()?.parse::<u64>().ok()?;
            let low = row["low"].as_str()?.parse::<f64>().ok()?;
            let high = row["high"].as_str()?.parse::<f64>().ok()?;
            let open = row["open"].as_str()?.parse::<f64>().ok()?;
            ((start..end).contains(&time)
                && high.is_finite()
                && low > 0.
                && low <= open
                && open <= high)
                .then_some(Candle {
                    time,
                    open,
                    high,
                    low,
                })
        })
        .collect();
    bars.sort_unstable_by_key(|b| b.time);
    bars.dedup_by_key(|b| b.time);
    (!bars.is_empty()).then_some(bars)
}

fn fetch_bars(bars: &mut Vec<Candle>, start: u64, end: u64, step: u64) -> Option<()> {
    if start >= end {
        return Some(());
    }
    let limit = (end - start).div_ceil(step) + 2;
    let path = format!(
        "/api/v2/ohlc/btcusd/?step={step}&limit={limit}&end={}",
        end - 1
    );
    let body = get(&path).ok()?;
    bars.extend(candles(&body, start, end)?);
    Some(())
}

fn history(period: Period, time: u64) -> Option<Vec<Candle>> {
    let start = time.checked_sub(period.seconds)?;
    let mut bars = Vec::new();
    let step = period.step;
    let mut from = start / step * step;
    // The price and candles arrive independently. Keep the prior minute so
    // crossing a bucket boundary doesn't blank the change before the next price.
    const OVERLAP: u64 = 120;
    if step == 60 {
        from = from.saturating_sub(OVERLAP);
    }
    if period.seconds > Period::DAY.seconds {
        // Keep minute precision at the rolling start, even on a yearly chart.
        // Cover the remainder of the first partial bucket without counting
        // earlier highs or lows from outside the chosen interval.
        let hour = start / 3600 * 3600;
        fetch_bars(&mut bars, hour.saturating_sub(OVERLAP), hour + 3600, 60)?;
        from += step;
        fetch_bars(&mut bars, hour + 3600, from, 3600)?;
    }
    fetch_bars(&mut bars, from, time + 1, step)?;
    Some(bars)
}

#[derive(Default)]
pub struct Market {
    pub quote: Option<Quote>,
    pub updated: String,
    pub offline: bool,
    pub fetching: bool,
    pub period: Period,
    histories: HashMap<Period, Option<Vec<Candle>>>,
    timestamp: u64,
}

impl Market {
    fn bars(&self) -> Option<&[Candle]> {
        let bars = self.histories.get(&self.period)?.as_deref()?;
        let start = self.timestamp.checked_sub(self.period.seconds)? / 60 * 60;
        let first = bars.partition_point(|b| b.time < start);
        let last = bars.partition_point(|b| b.time <= self.timestamp);
        let selected = &bars[first..last];
        // Never substitute another interval or extrapolate a stale chart.
        if self.period != Period::DAY && selected.first()?.time != start {
            return None;
        }
        if self.timestamp - selected.last()?.time > self.period.step * 2 {
            return None;
        }
        Some(selected)
    }

    pub fn history_error(&self) -> bool {
        self.histories.contains_key(&self.period) && self.quote.is_some() && self.bars().is_none()
    }

    pub fn summary(&self) -> Option<Quote> {
        let q = self.quote?;
        if self.period == Period::DAY {
            return Some(q);
        }
        let bars = self.bars()?;
        let mut high = q.last;
        let mut low = q.last;
        if self.period.seconds > Period::DAY.seconds {
            // Include the exchange's live extrema in the open long-range candle.
            high = high.max(q.high);
            low = low.min(q.low);
        }
        for bar in bars {
            high = high.max(bar.high);
            low = low.min(bar.low);
        }
        let result = Quote {
            last: q.last,
            open: bars.first()?.open,
            high,
            low,
        };
        result.percent().is_finite().then_some(result)
    }

    pub fn chart(&self) -> Vec<(f32, f64)> {
        let (Some(q), Some(bars)) = (self.summary(), self.bars()) else {
            return vec![];
        };
        let mut points = vec![(0., q.open)];
        for bar in bars {
            let age = self.timestamp - bar.time;
            if age > 0 && age < self.period.seconds && bar.time.is_multiple_of(self.period.step) {
                points.push((1. - age as f32 / self.period.seconds as f32, bar.open));
            }
        }
        points.push((1., q.last));
        if points.len() < 4 {
            points.clear();
        }
        points
    }

    pub fn apply(&mut self, update: Update) {
        match update {
            Update::Stats(result, timestamp, updated) => {
                self.offline = result.is_none();
                self.fetching = false;
                if let Some(q) = result {
                    self.timestamp = timestamp;
                    self.updated = updated;
                    self.quote = Some(q);
                }
            }
            Update::Chart(period, data) => {
                self.histories.insert(period, data);
            }
        }
    }

    pub fn check_stale(&mut self) -> bool {
        if self.quote.is_some() && !self.offline && now().abs_diff(self.timestamp) > 45 {
            self.offline = true;
            return true;
        }
        false
    }
}

pub enum Update {
    Stats(Option<Quote>, u64, String),
    Chart(Period, Option<Vec<Candle>>),
}

impl Update {
    pub fn stats(quote: Option<Quote>) -> Self {
        let mut t = Default::default();
        unsafe {
            GetLocalTime(&mut t);
        }
        Self::Stats(
            quote,
            now(),
            format!("{:02}:{:02}:{:02}", t.wHour, t.wMinute, t.wSecond),
        )
    }
}

pub struct Feed {
    pub refresh: SyncSender<()>,
    pub select: Sender<Period>,
    pub updates: Receiver<Update>,
}

pub fn subscribe(period: Period) -> Feed {
    let (refresh, requests) = mpsc::sync_channel(1);
    let (select, ranges) = mpsc::channel();
    let (send, updates) = mpsc::channel();
    let stats = send.clone();
    thread::spawn(move || {
        loop {
            let quote = get("/api/v2/ticker/btcusd/")
                .ok()
                .and_then(|b| Quote::parse(&b));
            if stats.send(Update::stats(quote)).is_err() {
                break;
            }
            if let Err(RecvTimeoutError::Disconnected) = requests.recv_timeout(INTERVAL) {
                break;
            }
        }
    });
    // Chart requests run independently of the live quote.
    thread::spawn(move || {
        let mut current = period;
        let mut next_fetch: HashMap<Period, u64> = HashMap::new();
        loop {
            for latest in ranges.try_iter() {
                current = latest;
            }
            let time = now();
            let due = next_fetch.entry(current).or_default();
            if time >= *due {
                let bars = history(current, time);
                let cadence = current.step.min(3600);
                *due = if bars.is_some() {
                    (time / cadence + 1) * cadence + 2
                } else {
                    time + 60
                };
                if send.send(Update::Chart(current, bars)).is_err() {
                    break;
                }
            }
            let wait = Duration::from_secs(due.saturating_sub(now()).clamp(1, 60));
            match ranges.recv_timeout(wait) {
                Ok(p) => {
                    if current == p {
                        next_fetch.remove(&p);
                    }
                    current = p;
                }
                Err(RecvTimeoutError::Timeout) => (),
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
    });
    Feed {
        refresh,
        select,
        updates,
    }
}

// Synchronous WinHTTP runs only on the worker. Handles close in reverse order.
struct Handle(*mut c_void);
impl Handle {
    fn new(raw: *mut c_void) -> io::Result<Self> {
        if raw.is_null() {
            Err(io::Error::last_os_error())
        } else {
            Ok(Self(raw))
        }
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}

fn get(path: &str) -> io::Result<Vec<u8>> {
    let path: Vec<_> = path.encode_utf16().chain([0]).collect();
    let agent: Vec<_> = concat!("Satbar/", env!("CARGO_PKG_VERSION"))
        .encode_utf16()
        .chain([0])
        .collect();
    fn check(ok: i32) -> io::Result<()> {
        if ok == 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    }
    unsafe {
        let session = Handle::new(WinHttpOpen(
            agent.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        ))?;
        check(WinHttpSetTimeouts(session.0, 4000, 4000, 4000, 5000))?;
        let server = Handle::new(WinHttpConnect(session.0, w!("www.bitstamp.net"), 443, 0))?;
        let req = Handle::new(WinHttpOpenRequest(
            server.0,
            w!("GET"),
            path.as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE | WINHTTP_FLAG_REFRESH,
        ))?;
        check(WinHttpSendRequest(req.0, null(), 0, null(), 0, 0, 0))?;
        check(WinHttpReceiveResponse(req.0, null_mut()))?;
        let mut status = 0u32;
        let mut size = size_of::<u32>() as u32;
        check(WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            (&raw mut status).cast(),
            &mut size,
            null_mut(),
        ))?;
        if status != 200 {
            return Err(io::Error::other(format!("Bitstamp HTTP {status}")));
        }
        let mut body = Vec::new();
        let mut buf = [0u8; 8192];
        loop {
            let mut read = 0;
            check(WinHttpReadData(
                req.0,
                buf.as_mut_ptr().cast(),
                buf.len() as u32,
                &mut read,
            ))?;
            if read == 0 {
                return Ok(body);
            }
            if body.len() + read as usize > 131072 {
                return Err(io::Error::other("Response too large"));
            }
            body.extend_from_slice(&buf[..read as usize]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn change_uses_the_open() {
        let mut q =
            Quote::parse(br#"{"last":"95","open":"87","open_24":"100","low":"80","high":"125"}"#)
                .unwrap();
        assert_eq!(q.percent(), -5.);
        q.last = 112.5;
        assert_eq!(q.percent(), 12.5);
        q.last = 100.;
        assert_eq!(q.percent(), 0.);
    }
    #[test]
    fn rejects_bad_quotes() {
        for s in ["0", "-1", "NaN", "inf", "oops"] {
            let json = format!(r#"{{"last":"123","open_24":"{s}","low":"100","high":"150"}}"#);
            assert!(Quote::parse(json.as_bytes()).is_none());
        }
        assert!(Quote::parse(b"{}").is_none());
    }
    #[test]
    fn formatting() {
        assert_eq!(usd(999.99, false), "$1,000");
        assert_eq!(usd(123456.7, true), "$123,456.70");
        assert_eq!(usd(1000000., false), "$1,000,000");
    }
    #[test]
    fn history_sorts_and_filters_buckets() {
        let data = br#"{"data":{"ohlc":[
            {"timestamp":"90000","low":"30","high":"32","open":"31"},
            {"timestamp":"88200","low":"26","high":"28","open":"27"},
            {"timestamp":"0","low":"12","high":"16","open":"14"},
            {"timestamp":"87300","low":"23","high":"24","open":"23"}
        ]}}"#;
        let bars = candles(data, 87000, 90000).unwrap();
        assert_eq!(
            bars.iter().map(|b| (b.time, b.open)).collect::<Vec<_>>(),
            [(87300, 23.), (88200, 27.)]
        );
    }

    #[test]
    fn rolling_window_ignores_outside_prices_and_late_responses() {
        let period = Period::ALL[0];
        let mut m = Market {
            period,
            ..Default::default()
        };
        let quote = Quote {
            last: 110.,
            open: 130.,
            low: 30.,
            high: 300.,
        };
        let update = |time| Update::Stats(Some(quote), time, String::new());
        m.apply(update(3600 + period.seconds + 25));
        m.apply(Update::Chart(Period::DAY, None));
        assert!(m.summary().is_none());
        assert!(!m.history_error());
        let bars = (0..=17)
            .map(|i| {
                let price = if i == 0 { 1. } else { 99. + i as f64 };
                Candle {
                    time: 3540 + i * 60,
                    open: price,
                    low: price - 0.5,
                    high: price + 0.5,
                }
            })
            .collect();
        m.apply(Update::Chart(period, Some(bars)));
        let summary = m.summary().unwrap();
        assert_eq!(summary.percent(), 10.);
        assert_eq!(summary.low, 99.5);
        assert_eq!(summary.high, 115.5);
        m.period = Period::ALL[1];
        assert!(m.summary().is_none() && m.chart().is_empty());
        m.apply(Update::Chart(m.period, None));
        assert!(m.history_error());
        m.period = period;
        m.apply(update(3600 + period.seconds + 75));
        assert_eq!(m.summary().unwrap().open, 101.);
        assert_eq!(m.summary().unwrap().low, 100.5);
        m.period = Period::DAY;
        assert_eq!(m.summary().unwrap().open, 130.);
    }

    #[test]
    fn long_ranges_use_start_minute_and_current_day_extrema() {
        let period = Period::ALL[7];
        let mut m = Market {
            period,
            ..Default::default()
        };
        let quote = Quote {
            last: 110.,
            open: 130.,
            low: 85.,
            high: 145.,
        };
        let start = 86400 + 123 * 60;
        m.apply(Update::Stats(
            Some(quote),
            start + period.seconds + 4,
            String::new(),
        ));
        m.apply(Update::Chart(
            period,
            Some(vec![
                Candle {
                    time: 86400,
                    open: 500.,
                    low: 1.,
                    high: 1000.,
                },
                Candle {
                    time: start,
                    open: 100.,
                    low: 99.,
                    high: 102.,
                },
                Candle {
                    time: period.seconds + 86400,
                    open: 105.,
                    low: 98.,
                    high: 112.,
                },
            ]),
        ));
        let q = m.summary().unwrap();
        assert_eq!((q.open, q.high, q.low, q.percent()), (100., 145., 85., 10.));
    }
    #[test]
    fn failure_preserves_last_good_quote() {
        let mut m = Market::default();
        m.apply(Update::stats(Some(Quote {
            last: 100.,
            open: 90.,
            low: 80.,
            high: 105.,
        })));
        m.apply(Update::stats(None));
        assert!(m.offline);
        assert_eq!(m.quote.unwrap().last, 100.);
    }

    #[test]
    fn stale_reading_recovers_on_a_new_quote() {
        let mut m = Market::default();
        let q = Quote {
            last: 50.,
            open: 49.,
            high: 52.,
            low: 48.,
        };
        m.apply(Update::Stats(Some(q), now() - 60, "12:00:00".into()));
        assert!(m.check_stale() && m.offline);
        m.apply(Update::stats(Some(q)));
        assert!(!m.check_stale() && !m.offline);
    }
    #[test]
    #[ignore = "requires a network connection"]
    fn live_feed() {
        let data = get("/api/v2/ticker/btcusd/").unwrap();
        let q = Quote::parse(&data).unwrap();
        let mut market = Market::default();
        market.apply(Update::stats(Some(q)));
        for p in Period::ALL {
            market.period = p;
            let bars = history(p, market.timestamp).unwrap_or_else(|| panic!("{} failed", p.label));
            market.apply(Update::Chart(p, Some(bars)));
            let summary = market
                .summary()
                .unwrap_or_else(|| panic!("no {} baseline", p.label));
            let points = market.chart();
            println!(
                "{} {:.3}% from {}, {} chart points",
                p.label,
                summary.percent(),
                summary.open,
                points.len()
            );
            assert!(points.len() >= (p.seconds / p.step) as usize);
            assert_eq!(points[0], (0., summary.open));
            assert_eq!(points.last(), Some(&(1., q.last)));
            assert!(points.windows(2).all(|pair| pair[0].0 < pair[1].0));
        }
    }
}
