//! Explicit, short-lived, read-only supplier checks. A file cannot opt the
//! user in to polling. A result is just a suggestion until the user applies it.
use super::offer;
use home_model::{
    Result,
    estimate::{Exchange, Source},
    storage,
};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::net::{IpAddr, SocketAddr};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime};

const LIMIT: usize = 2 * 1024 * 1024;
const INTERVAL: Duration = Duration::from_secs(300);
const PRIVATE: &str = "Use a public HTTPS product or price link.";
const FAILED: &str = "Could not read the supplier price. Check the link or enter a price.";
const LARGE: &str = "Page too large. Use a smaller price feed.";
const TIMEOUT: &str = "Price check timed out. Try again.";

#[derive(Clone, Debug)]
pub(super) struct Quote {
    pub offer: offer::Offer,
    pub checked: String,
}

impl Quote {
    pub fn euros(&self, exchange: &Exchange) -> Result<f64> {
        let factor = exchange
            .rate(&self.offer.currency)
            .ok_or("Set this currency’s exchange rate in Overview first.")?;
        let amount = self.offer.price / factor;
        if !(0.0..=1e9).contains(&amount) {
            return Err("Check the supplier price and exchange rate.".into());
        }
        Ok(amount)
    }
}

fn public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => {
            let [a, b, c, _] = v.octets();
            !(a == 0
                || a >= 224
                || v.is_private()
                || v.is_loopback()
                || v.is_link_local()
                || v.is_documentation()
                || (a == 100 && (64..=127).contains(&b))
                || (a == 198 && (b == 18 || b == 19))
                || (a == 192 && b == 0 && c == 0)
                || (a == 192 && b == 88 && c == 99))
        }
        IpAddr::V6(v) => {
            let [a, b, ..] = v.segments();
            // Global unicast only. Exclude translation, documentation and
            // tunnelling prefixes, including IPv4-mapped addresses.
            (0x2000..=0x3fff).contains(&a)
                && a != 0x2002
                && !(a == 0x2001 && (b < 0x200 || b == 0xdb8))
                && !(a == 0x3fff && b < 0x1000)
        }
    }
}

// Even a cited URL is untrusted. A caller may use a cited price if the
// retailer returned no readable data, never after a redirect, conflicting
// price, failed connection, private address or missing page.
enum Page {
    Product(offer::Reading),
    Unreadable(&'static str),
}

async fn read_page(address: &str, local_port: Option<u16>) -> Result<Page> {
    let url = Source::parse_url(address)?;
    let host = url.host_str().ok_or(PRIVATE)?;
    let port = url.port_or_known_default().ok_or(PRIVATE)?;
    // An explicitly configured loopback feed also permits deterministic
    // offline tests. A project can never grant access to this port.
    let local = host == "127.0.0.1" && Some(port) == local_port && port != 0;
    if !local && (url.scheme() != "https" || port != 443) {
        return Err(PRIVATE.into());
    }
    let addresses: Vec<SocketAddr> = if let Ok(ip) = host.trim_matches(['[', ']']).parse::<IpAddr>()
    {
        vec![SocketAddr::new(ip, port)]
    } else {
        tokio::net::lookup_host((host, port))
            .await
            .map_err(|_| FAILED)?
            .collect()
    };
    if addresses.is_empty() || (!local && !addresses.iter().all(|a| public(a.ip()))) {
        return Err(PRIVATE.into());
    }
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .resolve_to_addrs(host, &addresses)
        .connect_timeout(Duration::from_secs(6))
        .timeout(Duration::from_secs(12))
        .user_agent(concat!("Open-Home-3D/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|_| FAILED)?;
    let mut res = client
        .get(url)
        .header(
            reqwest::header::ACCEPT,
            "application/json, application/ld+json, text/html",
        )
        .send()
        .await
        .map_err(|e| if e.is_timeout() { TIMEOUT } else { FAILED })?;
    if res.status().is_redirection() {
        return Err("Redirect blocked. Enter the final product link.".into());
    }
    if res.status().as_u16() == 403 {
        return Ok(Page::Unreadable(FAILED));
    }
    if !res.status().is_success() {
        return Err(FAILED.into());
    }
    if res.content_length().is_some_and(|n| n > LIMIT as u64) {
        return Ok(Page::Unreadable(LARGE));
    }
    let mut raw = Vec::new();
    while let Some(block) = res.chunk().await.map_err(|_| FAILED)? {
        if raw.len() + block.len() > LIMIT {
            return Ok(Page::Unreadable(LARGE));
        }
        raw.extend_from_slice(&block);
    }
    offer::read(&raw).map(Page::Product)
}

fn confirmed(offer: offer::Offer) -> Quote {
    Quote {
        offer,
        checked: storage::utc_timestamp(SystemTime::now()).unwrap_or_default(),
    }
}

async fn get(address: &str, local_port: Option<u16>) -> Result<Quote> {
    match read_page(address, local_port).await? {
        Page::Product(p) => Ok(confirmed(p.price.ok_or(offer::MISSING)?)),
        Page::Unreadable(e) => Err(e.into()),
    }
}

pub(super) async fn corroborate(
    address: &str,
    cited: offer::Offer,
    local_port: Option<u16>,
) -> Option<Quote> {
    match tokio::time::timeout(Duration::from_secs(15), read_page(address, local_port))
        .await
        .ok()?
        .ok()?
    {
        Page::Product(p) if !p.eligible => return None,
        Page::Product(offer::Reading {
            price: Some(price), ..
        }) => {
            return (price == cited).then(|| confirmed(price));
        }
        Page::Product(_) | Page::Unreadable(_) => {}
    }
    // A web-only result must never acquire a supplier check timestamp.
    Some(Quote {
        offer: cited,
        checked: String::new(),
    })
}

pub(super) fn local_port() -> Option<u16> {
    std::env::var("OH3D_LOCAL_PRICE_PORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .filter(|p| *p != 0)
}

fn fetch(address: &str, cancelled: &AtomicBool) -> Result<Quote> {
    let port = local_port();
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| FAILED)?;
    let result = rt.block_on(async {
        tokio::select! {
            result=get(address,port)=>result,
            _=tokio::time::sleep(Duration::from_secs(15))=> Err(TIMEOUT.into()),
            _=async {while !cancelled.load(Ordering::Relaxed) {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }}=>Err("Stopped.".into()),
        }
    });
    rt.shutdown_timeout(Duration::from_millis(100));
    result
}

#[derive(Default)]
pub(super) struct Prices {
    pub results: BTreeMap<String, Result<Quote>>,
    queue: VecDeque<String>,
    workers: Vec<(String, JoinHandle<Result<Quote>>)>,
    cancelled: Arc<AtomicBool>,
    // Only the precise set the user chose can be refreshed again.
    watch: BTreeSet<String>,
    next: Option<Instant>,
    browser: Option<(String, JoinHandle<bool>)>,
    pub browser_error: Option<String>,
}

impl Drop for Prices {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }
}

impl Prices {
    /// Only a click on "Open link" can launch the desktop browser. Always
    /// pass one parsed HTTP(S) URL directly, never a command or shell text.
    pub fn open_product(&mut self, link: &str) {
        let Ok(url) = Source::parse_url(link) else {
            return;
        };
        self.browser_error = None;
        match std::thread::Builder::new()
            .name("product-link".into())
            .spawn(move || {
                use std::process::{Command, Stdio};
                Command::new("xdg-open")
                    .arg(url.as_str())
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()
                    .is_ok_and(|s| s.success())
            }) {
            Ok(task) => self.browser = Some((link.into(), task)),
            Err(_) => self.browser_error = Some(link.into()),
        }
    }

    pub fn running(&self) -> bool {
        !self.workers.is_empty() || !self.queue.is_empty()
    }
    pub fn watching(&self) -> bool {
        !self.watch.is_empty()
    }
    pub fn pending(&self, link: &str) -> bool {
        self.queue.iter().any(|q| q == link) || self.workers.iter().any(|(q, _)| q == link)
    }
    pub fn stop(&mut self) {
        self.queue.clear();
        self.watch.clear();
        self.next = None;
        self.cancelled.store(true, Ordering::Relaxed);
        self.workers.clear();
        self.cancelled = Arc::default();
    }
    pub fn start(&mut self, links: BTreeSet<String>, repeat: bool) {
        if self.running() {
            return;
        }
        self.watch = if repeat {
            links.clone()
        } else {
            BTreeSet::new()
        };
        self.next = None;
        for link in links {
            self.results.remove(&link);
            self.queue.push_back(link);
        }
    }
    pub fn poll(&mut self, eligible: &BTreeSet<String>) {
        if self
            .browser
            .as_ref()
            .is_some_and(|(_, job)| job.is_finished())
            && let Some((link, job)) = self.browser.take()
            && !job.join().unwrap_or(false)
        {
            self.browser_error = Some(link);
        }
        self.watch.retain(|url| eligible.contains(url));
        self.queue.retain(|url| eligible.contains(url));
        self.results.retain(|url, _| eligible.contains(url));
        if self.watch.is_empty() {
            self.next = None;
        }
        if self.next.is_some_and(|due| due <= Instant::now()) {
            self.start(self.watch.clone(), true);
        }
        for i in (0..self.workers.len()).rev() {
            if self.workers[i].1.is_finished() {
                let (url, handle) = self.workers.swap_remove(i);
                if eligible.contains(&url) {
                    self.results
                        .insert(url, handle.join().unwrap_or_else(|_| Err(FAILED.into())));
                }
            }
        }
        while self.workers.len() < 3
            && let Some(url) = self.queue.pop_front()
        {
            let link = url.clone();
            let cancel = self.cancelled.clone();
            match std::thread::Builder::new()
                .name("supplier-price".into())
                .spawn(move || fetch(&link, &cancel))
            {
                Ok(task) => self.workers.push((url, task)),
                Err(_) => {
                    self.results.insert(url, Err(FAILED.into()));
                }
            }
        }
        if !self.running() && self.watching() && self.next.is_none() {
            self.next = Some(Instant::now() + INTERVAL);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{Read, Write},
        net::TcpListener,
    };
    #[test]
    fn refresh_only_rechecks_the_chosen_available_links_and_can_be_stopped() {
        let mut prices = Prices::default();
        let first = "https://127.0.0.1/first".to_string();
        let second = "https://127.0.0.1/second".to_string();
        let other = "https://127.0.0.1/later".to_string();
        let links = BTreeSet::from([first.clone(), second.clone()]);
        // These private addresses fail before any connection. The test only
        // exercises the queue, timer, error results and cancellation.
        prices.start(links, true);
        assert!(prices.pending(&first) && prices.pending(&second));
        let current = BTreeSet::from([first.clone(), other.clone()]);
        for _ in 0..200 {
            prices.poll(&current);
            if !prices.running() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(prices.results.len(), 1);
        assert!(prices.results[&first].is_err());
        assert!(prices.next.is_some() && prices.watching());
        prices.next = Some(Instant::now());
        prices.poll(&current);
        assert!(prices.pending(&first) && !prices.pending(&other));
        prices.stop();
        assert!(!prices.watching() && !prices.running() && prices.next.is_none());
        prices.poll(&current);
        assert!(prices.results.is_empty());
        prices.start(current, true);
        prices.poll(&BTreeSet::new());
        assert!(!prices.watching() && !prices.running());
    }
    #[test]
    fn rejects_internal_and_local_targets_without_explicit_configuration() {
        for ip in [
            "127.0.0.1",
            "0.0.0.0",
            "10.0.0.1",
            "169.254.169.254",
            "172.16.0.3",
            "192.168.9.9",
            "100.64.0.1",
            "::1",
            "fc00::1",
            "::ffff:127.0.0.1",
            "fe80::a",
            "2001:db8::1",
            "2002:7f00:1::1",
        ] {
            assert!(!public(ip.parse().unwrap()), "{ip}");
        }
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        for url in [
            "https://127.0.0.1/test",
            "http://127.0.0.1:1234/test",
            "http://example.org/",
            "https://[::1]/",
            "https://10.12.45.12/",
        ] {
            assert!(rt.block_on(get(url, None)).is_err());
        }
    }

    fn serve<T>(reply: &'static str, request: impl FnOnce(&str, u16) -> T) -> T {
        let socket = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = socket.local_addr().unwrap().port();
        let worker = std::thread::spawn(move || {
            let (mut client, _) = socket.accept().unwrap();
            let mut raw = [0; 4096];
            let n = client.read(&mut raw).unwrap();
            let message = String::from_utf8_lossy(&raw[..n]).to_ascii_lowercase();
            assert!(message.starts_with("get /price/one http/1.1"));
            assert!(!message.contains("authorization") && !message.contains("cookie"));
            client.write_all(reply.as_bytes()).unwrap();
        });
        let result = request(&format!("http://127.0.0.1:{port}/price/one"), port);
        worker.join().unwrap();
        result
    }

    fn local(reply: &'static str) -> Result<Quote> {
        serve(reply, |url, port| {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(get(url, Some(port)))
        })
    }

    #[test]
    fn cited_prices_distinguish_unreadable_pages_from_conflicts_and_missing_products() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let cited = offer::Offer {
            price: 90.,
            currency: "EUR".into(),
        };
        let check = |reply| {
            serve(reply, |url, port| {
                rt.block_on(corroborate(url, cited.clone(), Some(port)))
            })
        };
        let confirmed = check(
            "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n{\"price\":90,\"currency\":\"EUR\"}",
        )
        .unwrap();
        assert!(confirmed.checked.ends_with('Z'));
        for reply in [
            "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n<html>No data</html>",
            "HTTP/1.1 403 Forbidden\r\nConnection: close\r\n\r\n",
            "HTTP/1.1 200 OK\r\nContent-Length: 3000000\r\n\r\n",
        ] {
            let web_only = check(reply).unwrap();
            assert!(web_only.checked.is_empty());
            assert_eq!(web_only.offer, cited);
        }
        for reply in [
            "HTTP/1.1 404 Not Found\r\nConnection: close\r\n\r\n",
            "HTTP/1.1 302 Found\r\nLocation: https://example.com/\r\n\r\n",
            "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n{\"price\":90,\"currency\":\"USD\"}",
            "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n{\"price\":88,\"currency\":\"EUR\"}",
            "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n{\"price\":90,\"currency\":\"EUR\",\"availability\":\"SoldOut\"}",
            "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n{\"offers\":{\"lowPrice\":80,\"highPrice\":110}}",
            "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n[{\"price\":90,\"currency\":\"EUR\"},{\"price\":91,\"currency\":\"EUR\"}]",
        ] {
            assert!(check(reply).is_none());
        }
    }

    #[test]
    fn explicit_feed_reads_a_quote_and_blocks_redirects_and_oversized_responses() {
        let q = local(
            "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n{\"price\":50,\"currency\":\"USD\"}",
        )
        .unwrap();
        let mut money = Exchange::default();
        assert!(q.euros(&money).is_err());
        money.select("USD", 1.25).unwrap();
        assert_eq!(q.euros(&money).unwrap(), 40.);
        assert!(q.checked.ends_with('Z'));
        assert!(local("HTTP/1.1 302 Found\r\nLocation: https://example.com/\r\n\r\n").is_err());
        assert_eq!(
            local("HTTP/1.1 200 OK\r\nContent-Length: 3000000\r\n\r\n").unwrap_err(),
            LARGE
        );
    }
}
