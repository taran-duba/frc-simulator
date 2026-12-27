//! HTTP for Onshape: one host, HTTPS only, the keys in one header and nowhere else. The one
//! exception is a read that Onshape itself passes on to another onshape.com server: that server
//! gets a signature, never the secret key. Every failure becomes a plain sentence behind a stable code; nothing a server says is trusted to be
//! small, quick or free of the keys it was sent.
use super::{host, Keys};
use anyhow::{bail, ensure, Result};
use base64::Engine;
use serde::de::DeserializeOwned;
use std::{
    cell::Cell,
    fs::File,
    io::{Read, Write},
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    time::{Duration, Instant},
};
use ureq::{
    http::{header::AUTHORIZATION, HeaderValue, Response},
    tls::{RootCerts, TlsConfig},
    Agent, Body, SendBody,
};

/// The API revision whose published description this module was written against.
const API: &str = "/api/v17";
const AGENT: &str = "FieldlabFRC";
/// Largest JSON answer, bytes after decompression. A 5,000-part assembly definition is about 20 MB.
const JSON_LIMIT: u64 = 256 << 20;
/// Longest total wait for a rate limit inside one call, s. Longer waits go back to the user.
const BUSY_LIMIT: u64 = 90;
/// Longest silence in the middle of an answer.
const STALL: Duration = Duration::from_secs(60);
/// How often a wait looks at the cancel flag.
const TICK: Duration = Duration::from_millis(50);

/// A failed call. `status` is the HTTP status, 0 when no answer arrived.
#[derive(Debug)]
pub struct Failure {
    pub status: u16,
    code: &'static str,
    text: String,
}
impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {}", self.code, self.text)
    }
}
impl std::error::Error for Failure {}
/// HTTP status behind an error, when it came from a call.
pub fn status(e: &anyhow::Error) -> Option<u16> {
    e.downcast_ref::<Failure>().map(|f| f.status)
}

pub fn stop(cancel: &AtomicBool) -> Result<()> {
    ensure!(!cancel.load(Ordering::Relaxed), "E_STOP cancelled");
    Ok(())
}
/// Sleeps, but wakes for `cancel`.
pub fn pause(time: Duration, cancel: &AtomicBool) -> Result<()> {
    let start = Instant::now();
    loop {
        stop(cancel)?;
        let left = time.saturating_sub(start.elapsed());
        if left.is_zero() {
            return Ok(());
        }
        std::thread::sleep(left.min(TICK));
    }
}
/// Percent-encodes one path segment or query value.
pub fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(b as char)
        } else {
            out.push_str(&format!("%{b:02X}"))
        }
    }
    out
}

/// What a call sends.
enum Send<'a> {
    Nothing,
    Json(String),
    Form {
        boundary: &'a str,
        length: u64,
        body: &'a mut dyn Read,
    },
}

/// A connection to one Onshape host with one pair of keys. It counts the calls it makes, because
/// Onshape plans allow a fixed number a year.
pub struct Client {
    agent: Agent,
    base: String,
    auth: HeaderValue,
    keys: Keys,
    /// Anything that must never leave in a message: both keys and the header made from them.
    private: Vec<String>,
    calls: Cell<u32>,
    /// First wait between two looks at a translation, and before a retry.
    pub(super) pace: Duration,
}
// The keys are private and the rest is no use in a log.
impl std::fmt::Debug for Client {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Client({})", self.base)
    }
}
impl Client {
    /// `name` is `cad.onshape.com` or an enterprise host such as `team.onshape.com`.
    pub fn new(keys: &Keys, name: &str) -> Result<Self> {
        let base = format!("https://{}", host(name)?);
        Self::open(keys, base, true, Duration::from_secs(2))
    }
    /// A client for a mock server in tests. It takes a port, not an address, so it can only ever
    /// reach this computer. Nothing in the app or CLI calls it.
    #[doc(hidden)]
    pub fn loopback(keys: &Keys, port: u16) -> Result<Self> {
        let base = format!("http://127.0.0.1:{port}");
        Self::open(keys, base, false, Duration::from_millis(5))
    }
    fn open(keys: &Keys, base: String, secure: bool, pace: Duration) -> Result<Self> {
        let (access, secret) = (keys.access.trim(), keys.secret.trim());
        ensure!(
            [access, secret]
                .iter()
                .all(|k| !k.is_empty() && k.bytes().all(|b| b.is_ascii_graphic() && b != b':')),
            "E_ONSHAPE_KEYS enter both Onshape keys, the access key and the secret key, exactly as Onshape showed them"
        );
        let pair = base64::engine::general_purpose::STANDARD.encode(format!("{access}:{secret}"));
        let mut auth = HeaderValue::from_str(&format!("Basic {pair}"))
            .map_err(|_| anyhow::anyhow!("E_ONSHAPE_KEYS the Onshape keys could not be used"))?;
        auth.set_sensitive(true);
        // ring, because the desktop shell already builds it; rustls would rather have aws-lc,
        // which needs CMake or NASM on some machines.
        #[allow(deprecated)]
        let crypto = rustls::crypto::ring::default_provider();
        // The computer's own trust store, so a school network that inspects traffic works the way
        // it does in the browser.
        let tls = TlsConfig::builder()
            .root_certs(RootCerts::PlatformVerifier)
            .unversioned_rustls_crypto_provider(Arc::new(crypto))
            .build();
        let mut config = Agent::config_builder()
            .tls_config(tls)
            .https_only(secure)
            .http_status_as_error(false)
            // Followed by hand in `call`: the library would go to any host.
            .max_redirects(0)
            .user_agent(AGENT)
            .timeout_resolve(Some(Duration::from_secs(15)))
            .timeout_connect(Some(Duration::from_secs(20)))
            // Onshape may rebuild a large assembly before the first byte.
            .timeout_recv_response(Some(Duration::from_secs(300)))
            // Ends the thread of an answer that was given up on.
            .timeout_per_read(Some(Duration::from_secs(300)))
            .timeout_per_write(Some(Duration::from_secs(60)));
        if !secure {
            config = config.proxy(None);
        }
        Ok(Self {
            agent: config.build().new_agent(),
            base,
            auth,
            keys: Keys {
                access: access.into(),
                secret: secret.into(),
            },
            // Without its padding, which an echo may have dropped or encoded.
            private: vec![
                pair.trim_end_matches('=').into(),
                access.into(),
                secret.into(),
            ],
            calls: Cell::new(0),
            pace,
        })
    }
    /// Calls that count against the yearly limit so far: Onshape counts answers in the 200s and
    /// 300s, not failures.
    pub fn calls(&self) -> u32 {
        self.calls.get()
    }

    /// `path` starts at the API root and is already encoded; `query` is not.
    pub(super) fn get<T: DeserializeOwned>(
        &self,
        path: &str,
        query: &[(&str, &str)],
        cancel: &AtomicBool,
    ) -> Result<T> {
        let answer = self.call("GET", path, query, &mut Send::Nothing, cancel)?;
        self.json(answer, cancel)
    }
    pub(super) fn post<T: DeserializeOwned>(
        &self,
        path: &str,
        body: &serde_json::Value,
        cancel: &AtomicBool,
    ) -> Result<T> {
        let mut body = Send::Json(body.to_string());
        let answer = self.call("POST", path, &[], &mut body, cancel)?;
        // Something was made, and only this answer says what: read it even after a cancel. The
        // next call stops.
        self.json(answer, &AtomicBool::new(false))
    }
    pub(super) fn delete(
        &self,
        path: &str,
        query: &[(&str, &str)],
        cancel: &AtomicBool,
    ) -> Result<()> {
        self.call("DELETE", path, query, &mut Send::Nothing, cancel)
            .map(|_| ())
    }
    /// Sends form fields and one file, streamed from disk.
    pub(super) fn upload<T: DeserializeOwned>(
        &self,
        path: &str,
        fields: &[(&str, &str)],
        name: &str,
        file: &Path,
        cancel: &AtomicBool,
    ) -> Result<T> {
        let unreadable = |e| anyhow::anyhow!("E_ONSHAPE_PACK {name} could not be read: {e}");
        let source = File::open(file).map_err(unreadable)?;
        let size = source.metadata().map_err(unreadable)?.len();
        let boundary = boundary();
        let mut head = String::new();
        for (key, value) in fields {
            head.push_str(&format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"{key}\"\r\n\r\n{value}\r\n"
            ));
        }
        head.push_str(&format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{name}\"\r\nContent-Type: application/zip\r\n\r\n"
        ));
        let tail = format!("\r\n--{boundary}--\r\n");
        let mut body = Watched {
            inner: head
                .as_bytes()
                .chain(source.take(size))
                .chain(tail.as_bytes()),
            cancel,
        };
        let mut send = Send::Form {
            boundary: &boundary,
            length: head.len() as u64 + size + tail.len() as u64,
            body: &mut body,
        };
        let answer = self.call("POST", path, &[], &mut send, cancel)?;
        self.json(answer, cancel)
    }
    /// Streams an answer into `out`, at most `limit` bytes.
    pub(super) fn download(
        &self,
        path: &str,
        out: &mut dyn Write,
        limit: u64,
        cancel: &AtomicBool,
    ) -> Result<u64> {
        let answer = self.call("GET", path, &[], &mut Send::Nothing, cancel)?;
        self.copy(answer.into_body(), out, limit, cancel)
    }

    fn json<T: DeserializeOwned>(&self, answer: Response<Body>, cancel: &AtomicBool) -> Result<T> {
        let mut bytes = vec![];
        self.copy(answer.into_body(), &mut bytes, JSON_LIMIT, cancel)?;
        // The parser's message can quote the answer, so it is left out.
        serde_json::from_slice(&bytes).map_err(|_| {
            self.fail(200, "E_ONSHAPE_REPLY", "Onshape sent an answer this version cannot read. Onshape may have changed; look for an update")
        })
    }
    fn copy(
        &self,
        body: Body,
        out: &mut dyn Write,
        limit: u64,
        cancel: &AtomicBool,
    ) -> Result<u64> {
        let broken = || {
            self.fail(
                0,
                "E_ONSHAPE_NETWORK",
                "the connection to Onshape broke off. Check the network and try again",
            )
        };
        // Read on its own thread, so a stalled connection cannot hold up a cancel. The channel
        // holds a few chunks, and closing it ends the thread.
        let (tx, rx) = mpsc::sync_channel(4);
        let mut from = body.into_reader();
        std::thread::spawn(move || loop {
            let mut chunk = vec![0; 1 << 16];
            let read = from.read(&mut chunk);
            let last = !matches!(read, Ok(n) if n > 0);
            chunk.truncate(*read.as_ref().unwrap_or(&0));
            if tx.send(read.map(|_| chunk)).is_err() || last {
                return;
            }
        });
        let (mut total, mut heard) = (0, Instant::now());
        loop {
            stop(cancel)?;
            let chunk = match rx.recv_timeout(TICK) {
                Ok(Ok(chunk)) if chunk.is_empty() => return Ok(total),
                Ok(Ok(chunk)) => chunk,
                Err(mpsc::RecvTimeoutError::Timeout) if heard.elapsed() < STALL => continue,
                _ => return Err(broken()),
            };
            heard = Instant::now();
            total += chunk.len() as u64;
            ensure!(
                total <= limit,
                "E_ONSHAPE_SIZE Onshape sent more than {} MB, the most this app takes in one answer",
                limit >> 20
            );
            out.write_all(&chunk)
                .map_err(|e| anyhow::anyhow!("E_WRITE the download could not be saved: {e}"))?;
        }
    }

    /// One call: waits out short rate limits, retries reads after a broken connection, follows
    /// redirects within Onshape only.
    fn call(
        &self,
        method: &'static str,
        path: &str,
        query: &[(&str, &str)],
        send: &mut Send,
        cancel: &AtomicBool,
    ) -> Result<Response<Body>> {
        let mut url = format!("{}{API}{path}", self.base);
        for (i, (key, value)) in query.iter().enumerate() {
            url.push(if i == 0 { '?' } else { '&' });
            url.push_str(&format!("{key}={}", encode(value)));
        }
        let (mut retries, mut waited, mut busy, mut hops) = (0, 0, 0, 0);
        loop {
            stop(cancel)?;
            let start = Instant::now();
            let answer = match self.once(method, &url, send, cancel) {
                Ok(a) => a,
                // A read or a delete can be repeated safely; another write may already have
                // happened. One that ran into the long timeout would only do so again.
                Err(e)
                    if matches!(method, "GET" | "DELETE")
                        && retries < 2
                        && status(&e) == Some(0)
                        && start.elapsed() < Duration::from_secs(60) =>
                {
                    retries += 1;
                    pause(self.pace * retries, cancel)?;
                    continue;
                }
                Err(e) => return Err(e),
            };
            let code = answer.status().as_u16();
            if (200..400).contains(&code) {
                self.calls.set(self.calls.get() + 1);
            }
            // After a write the caller has to know what came of it, cancelled or not.
            if code >= 400 && !matches!(send, Send::Json(_)) {
                stop(cancel)?;
            }
            match code {
                200..=299 => return Ok(answer),
                300..=399 => {
                    let to = answer
                        .headers()
                        .get("location")
                        .and_then(|h| h.to_str().ok());
                    hops += 1;
                    url = match to.and_then(|to| self.follow(&url, to)) {
                        Some(next) if method == "GET" && hops <= 5 => next,
                        _ => {
                            return Err(self.fail(
                                code,
                                "E_ONSHAPE_REDIRECT",
                                "Onshape pointed to a server that is not one of its own, or kept passing the request on. Nothing was sent there. If your team uses an enterprise address, use links from that address",
                            ))
                        }
                    };
                }
                // The upload body is spent, so it cannot be sent twice.
                429 | 503 if !matches!(send, Send::Form { .. }) => {
                    let after = retry_after(&answer);
                    let wait = after.unwrap_or(5 << busy.min(8)).max(1);
                    if wait.saturating_add(waited) > BUSY_LIMIT {
                        return Err(self.refused(code, after, answer, cancel));
                    }
                    waited += wait;
                    busy += 1;
                    pause(Duration::from_secs(wait), cancel)?;
                }
                _ => return Err(self.refused(code, retry_after(&answer), answer, cancel)),
            }
        }
    }
    fn once(
        &self,
        method: &'static str,
        url: &str,
        send: &mut Send,
        cancel: &AtomicBool,
    ) -> Result<Response<Body>> {
        let headers = self.headers(method, url);
        let result = match send {
            // Waiting for a big assembly can take minutes, so a read waits on its own thread and
            // a cancelled one is left to time out. Writes are never abandoned: the caller has to
            // know what was created.
            Send::Nothing if method == "GET" => {
                let (agent, url) = (self.agent.clone(), url.to_owned());
                let (tx, rx) = mpsc::channel();
                std::thread::spawn(move || {
                    let mut request = agent.get(&url).header("accept", ACCEPT);
                    for (name, value) in headers {
                        request = request.header(name, value);
                    }
                    let _ = tx.send(request.call());
                });
                loop {
                    match rx.recv_timeout(TICK) {
                        Ok(r) => break r,
                        Err(mpsc::RecvTimeoutError::Timeout) => stop(cancel)?,
                        Err(_) => break Err(ureq::Error::ConnectionFailed),
                    }
                }
            }
            Send::Nothing => self
                .agent
                .delete(url)
                .header(AUTHORIZATION, self.auth.clone())
                .header("accept", ACCEPT)
                .call(),
            Send::Json(text) => self
                .agent
                .post(url)
                .header(AUTHORIZATION, self.auth.clone())
                .header("accept", ACCEPT)
                .header("content-type", "application/json;charset=UTF-8; qs=0.09")
                .send(text.as_str()),
            Send::Form {
                boundary,
                length,
                body,
            } => self
                .agent
                .post(url)
                .header(AUTHORIZATION, self.auth.clone())
                .header("accept", ACCEPT)
                .header(
                    "content-type",
                    format!("multipart/form-data; boundary={boundary}"),
                )
                .header("content-length", length.to_string())
                .send(SendBody::from_reader(body)),
        };
        result.map_err(|e| {
            // After a write the caller has to know that it may have happened.
            if !matches!(send, Send::Json(_)) {
                if let Err(e) = stop(cancel) {
                    return e;
                }
            }
            // Only the kind of failure: a transport message can quote addresses and proxies.
            self.fail(
                0,
                "E_ONSHAPE_NETWORK",
                match e {
                    ureq::Error::Timeout(_) => "Onshape took too long to answer. Try again in a few minutes",
                    ureq::Error::HostNotFound => "the Onshape address was not found. Check the network and the link",
                    ureq::Error::Tls(_) | ureq::Error::Rustls(_) => "a secure connection to Onshape could not be made. A network filter or a wrong computer clock can cause this",
                    _ => "Onshape could not be reached. Check the network and try again",
                },
            )
        })
    }

    /// Whether `url` is on the server the user entered.
    fn home(&self, url: &str) -> bool {
        // The slash keeps `cad.onshape.com.example` and `cad.onshape.com@example` out.
        url.strip_prefix(&self.base)
            .is_some_and(|rest| rest.starts_with('/'))
    }
    /// Where a redirect from `from` goes, if that is an Onshape server over HTTPS. Onshape's API
    /// guide says a 307 may name another of its servers.
    fn follow(&self, from: &str, to: &str) -> Option<String> {
        let to = to.split('#').next()?;
        if to.starts_with('/') && !to.starts_with("//") {
            let path = from.find("://")? + 3;
            let end = from[path..].find('/')? + path;
            return Some(format!("{}{to}", &from[..end]));
        }
        if self.home(to) {
            return Some(to.to_owned());
        }
        let rest = match to.strip_prefix("https://") {
            Some(rest) => rest,
            // A second mock server on this computer, in tests.
            None if self.base.starts_with("http://127.0.0.1:") => {
                let port = to.strip_prefix("http://127.0.0.1:")?.split('/').next()?;
                return port.parse::<u16>().ok().map(|_| to.to_owned());
            }
            None => return None,
        };
        let end = rest.find(['/', '?'])?;
        let (server, path) = rest.split_at(end);
        // Takes letters, digits, dots and dashes only, so no other port and no user name.
        let server = host(server.strip_suffix(":443").unwrap_or(server)).ok()?;
        path.starts_with('/')
            .then(|| format!("https://{server}{path}"))
    }
    /// What proves who is asking. The server the user entered gets the keys. Any other gets the
    /// request signature that Onshape documents for redirects, which holds the access key but
    /// not the secret and is good for this one address for a few minutes.
    fn headers(&self, method: &str, url: &str) -> Vec<(&'static str, HeaderValue)> {
        if self.home(url) {
            return vec![("authorization", self.auth.clone())];
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |t| t.as_secs());
        let (date, nonce) = (http_date(now), boundary());
        let signed = signature(method, url, &nonce, &date, &self.keys);
        [
            ("authorization", signed),
            ("date", date),
            ("on-nonce", nonce),
            ("content-type", SIGNED_TYPE.into()),
        ]
        .into_iter()
        .filter_map(|(name, text)| {
            let mut value = HeaderValue::from_str(&text).ok()?;
            value.set_sensitive(name == "authorization");
            Some((name, value))
        })
        .collect()
    }
    fn refused(
        &self,
        code: u16,
        after: Option<u64>,
        answer: Response<Body>,
        cancel: &AtomicBool,
    ) -> anyhow::Error {
        let (name, mut text) = match code {
            401 => ("E_ONSHAPE_KEYS", "Onshape did not accept the keys. Check both keys, and that they were made on this Onshape address: keys from cad.onshape.com do not work on an enterprise address, or the other way round".into()),
            402 => ("E_ONSHAPE_QUOTA", "this Onshape account has used all its API calls for the year. Onshape shows the count under My Account, Developer. Until then, export a STEP file from Onshape and import that".into()),
            403 => ("E_ONSHAPE_ACCESS", "Onshape refused. Either the keys lack the permission this needs (read, plus write and delete for Pack and Go), or this account cannot open the document".into()),
            404 => ("E_ONSHAPE_MISSING", "Onshape could not find that document or tab. Check the link, and that the account the keys belong to can open it".into()),
            429 | 503 => ("E_ONSHAPE_BUSY", format!("Onshape is limiting how often it can be asked. Try again {}", match after {
                Some(s) if s > 90 => format!("in {} minutes", s.div_ceil(60)),
                Some(s) => format!("in {s} seconds"),
                None => "in a few minutes".into(),
            })),
            500..=599 => ("E_ONSHAPE_SERVER", format!("Onshape had a problem of its own (status {code}). Try again in a few minutes")),
            _ => ("E_ONSHAPE_REPLY", format!("Onshape turned the request down (status {code})")),
        };
        if let Some(said) = self.said(answer, cancel) {
            text.push_str(&format!(". Onshape said: {said}"));
        }
        self.fail(code, name, &text)
    }
    /// The message in an error answer, on one line and without the keys.
    fn said(&self, answer: Response<Body>, cancel: &AtomicBool) -> Option<String> {
        #[derive(serde::Deserialize)]
        struct Said {
            message: String,
        }
        let mut bytes = vec![];
        self.copy(answer.into_body(), &mut bytes, 1 << 16, cancel)
            .ok()?;
        let said: Said = serde_json::from_slice(&bytes).ok()?;
        // Keys go before the cut, so half a key cannot survive it.
        let line = self.clean(&said.message);
        let line: String = line
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .filter(|c| !c.is_control())
            .take(200)
            .collect();
        (!line.is_empty()).then_some(line)
    }
    pub(super) fn clean(&self, text: &str) -> String {
        self.private
            .iter()
            .fold(text.to_owned(), |t, key| t.replace(key.as_str(), "(key)"))
    }
    pub(super) fn fail(&self, status: u16, code: &'static str, text: &str) -> anyhow::Error {
        Failure {
            status,
            code,
            text: self.clean(text),
        }
        .into()
    }
    pub(super) fn host(&self) -> &str {
        self.base.split_once("://").map_or("", |(_, h)| h)
    }
}

const ACCEPT: &str = "application/json, application/octet-stream";
/// Onshape signs over the content type even when nothing is sent.
const SIGNED_TYPE: &str = "application/json";

/// The Authorization value from "Request signature" in Onshape's API key guide, read on December
/// 27, 2026: https://onshape-public.github.io/docs/auth/apikeys/
fn signature(method: &str, url: &str, nonce: &str, date: &str, keys: &Keys) -> String {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let path = &rest[rest.find('/').unwrap_or(rest.len())..];
    let (path, query) = path.split_once('?').unwrap_or((path, ""));
    let text = format!("{method}\n{nonce}\n{date}\n{SIGNED_TYPE}\n{path}\n{query}\n");
    let key = ring::hmac::Key::new(ring::hmac::HMAC_SHA256, keys.secret.as_bytes());
    let tag = ring::hmac::sign(&key, text.to_lowercase().as_bytes());
    let tag = base64::engine::general_purpose::STANDARD.encode(tag);
    format!("On {}:HmacSHA256:{tag}", keys.access)
}
/// The date form HTTP headers use, from seconds since 1970.
fn http_date(now: u64) -> String {
    const DAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let leap = |y: u64| y.is_multiple_of(4) && (!y.is_multiple_of(100) || y.is_multiple_of(400));
    let (days, time) = (now / 86400, now % 86400);
    let (mut left, mut year, mut month) = (days, 1970, 0);
    while left >= 365 + u64::from(leap(year)) {
        left -= 365 + u64::from(leap(year));
        year += 1;
    }
    let lengths = [
        31,
        28 + u64::from(leap(year)),
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    while left >= lengths[month] {
        left -= lengths[month];
        month += 1;
    }
    format!(
        "{}, {:02} {} {year} {:02}:{:02}:{:02} GMT",
        DAYS[(days % 7) as usize],
        left + 1,
        MONTHS[month],
        time / 3600,
        time / 60 % 60,
        time % 60
    )
}

fn retry_after(answer: &Response<Body>) -> Option<u64> {
    let value = answer.headers().get("retry-after")?.to_str().ok()?;
    value.trim().parse().ok()
}
/// Random, so no file can contain it by accident or design.
fn boundary() -> String {
    use std::hash::{BuildHasher, Hasher};
    let part = || {
        std::collections::hash_map::RandomState::new()
            .build_hasher()
            .finish()
    };
    format!("fieldlab{:016x}{:016x}", part(), part())
}
/// Ends an upload when the user cancels.
struct Watched<'a, R> {
    inner: R,
    cancel: &'a AtomicBool,
}
impl<R: Read> Read for Watched<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.cancel.load(Ordering::Relaxed) {
            return Err(std::io::Error::other("cancelled"));
        }
        self.inner.read(buf)
    }
}

/// Reads the head of a file to make sure it is a STEP file, not a zip or an error page.
pub(super) fn is_step(path: &Path) -> Result<()> {
    let mut head = [0; 64];
    let n = File::open(path)
        .and_then(|mut f| f.read(&mut head))
        .map_err(|e| anyhow::anyhow!("E_WRITE the downloaded file could not be read back: {e}"))?;
    if !head[..n].windows(12).any(|w| w == b"ISO-10303-21") {
        bail!("E_ONSHAPE_REPLY Onshape sent something other than a STEP file. Try the import again, or export a STEP file from Onshape and import that")
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    /// Answers one request with `body`, then closes.
    fn answer(body: &'static str) -> Client {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = server.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (mut s, _) = server.accept().unwrap();
            let _ = s.read(&mut [0; 4096]);
            let _ = write!(
                s,
                "HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
        });
        let keys = Keys {
            access: "access".into(),
            secret: "secret".into(),
        };
        Client::loopback(&keys, port).unwrap()
    }
    #[test]
    fn a_download_stops_at_its_limit() {
        let go = AtomicBool::new(false);
        let mut out = vec![];
        let n = answer("0123456789").download("/x", &mut out, 10, &go);
        assert_eq!((n.unwrap(), out.len()), (10, 10));
        let e = answer("0123456789")
            .download("/x", &mut vec![], 9, &go)
            .unwrap_err();
        assert!(e.to_string().starts_with("E_ONSHAPE_SIZE "), "{e}");
    }
    #[test]
    fn redirects_stay_inside_onshape() {
        let keys = Keys {
            access: "a".into(),
            secret: "s".into(),
        };
        let c = Client::new(&keys, "cad.onshape.com").unwrap();
        let here = "https://cad.onshape.com/api/v17/x?y=1";
        for bad in [
            "http://cad.onshape.com/api",
            "http://127.0.0.1:80/api",
            "https://cad.onshape.com.example.org/api",
            "https://cad.onshape.com@example.org/api",
            "https://example.org@cad.onshape.com/api",
            "https://cad.onshape.com:8443/api",
            "https://example.org/api",
            "https://example.org#.onshape.com/api",
            "https://example.org?.onshape.com/api",
            "https://example.org\\.onshape.com/api",
            "https://onshape.com/api",
            "https://notonshape.com/api",
            "https://.onshape.com/api",
            "https://team.onshape.com",
            "https://team.onshape.com?x=/",
            "https://bucket.s3.amazonaws.com/onshape.com/file",
            "ftp://cad.onshape.com/api",
            "//example.org/api",
            "api",
            "",
        ] {
            assert_eq!(c.follow(here, bad), None, "{bad}");
        }
        for (to, full) in [
            ("/api/x?y=1", "https://cad.onshape.com/api/x?y=1"),
            ("https://cad.onshape.com/z#w", "https://cad.onshape.com/z"),
            (
                "https://Files.Onshape.com:443/z",
                "https://files.onshape.com/z",
            ),
        ] {
            assert_eq!(c.follow(here, to).as_deref(), Some(full));
        }
        // A bare path stays on the server that sent it.
        assert_eq!(
            c.follow("https://files.onshape.com/a/b", "/c").as_deref(),
            Some("https://files.onshape.com/c")
        );
    }
    #[test]
    fn only_the_entered_server_gets_the_secret() {
        let keys = Keys {
            access: "AccessKey123".into(),
            secret: "SecretKey456".into(),
        };
        let c = Client::new(&keys, "team.onshape.com").unwrap();
        let sent = |url: &str| -> Vec<(&str, String)> {
            let all = c.headers("GET", url);
            assert!(all.iter().any(|(_, v)| v.is_sensitive()));
            let text = |v: HeaderValue| v.to_str().unwrap().to_owned();
            all.into_iter().map(|(n, v)| (n, text(v))).collect()
        };
        assert!(sent("https://team.onshape.com/a")[0]
            .1
            .starts_with("Basic "));
        for other in [
            "https://cad.onshape.com/a",
            "https://team.onshape.com.example.org/a",
        ] {
            let headers = sent(other);
            assert_eq!(headers.len(), 4);
            assert!(headers[0].1.starts_with("On AccessKey123:HmacSHA256:"));
            let all = format!("{headers:?}");
            assert!(!c.private[..1].iter().any(|k| all.contains(k)), "{all}");
            assert!(!all.contains("SecretKey456"), "{all}");
        }
    }
    #[test]
    fn signatures_follow_the_published_recipe() {
        let keys = Keys {
            access: "AccessKey123".into(),
            secret: "SecretKey456".into(),
        };
        let sign = |url| {
            signature(
                "GET",
                url,
                "Nonce0123456789abcdefghij",
                "Mon, 11 Apr 2016 20:08:56 GMT",
                &keys,
            )
        };
        // Made with the createSignature function printed in Onshape's guide, run in Node.
        assert_eq!(
            sign("https://files.onshape.com/api/Documents/d/1?A=1&b=x%2Fy"),
            "On AccessKey123:HmacSHA256:57YY8V4BJfHd1C+UuizLQIOmcst4no+m5VbIA+2zses="
        );
        assert_eq!(
            sign("https://files.onshape.com/api/documents"),
            "On AccessKey123:HmacSHA256:4Y2R11+qoUZ6Cg70f1g+7yctp/EzxZp4rqZYxUA+mfw="
        );
    }
    #[test]
    fn dates_are_written_the_http_way() {
        for (now, text) in [
            (0, "Thu, 01 Jan 1970 00:00:00 GMT"),
            (951_782_400, "Tue, 29 Feb 2000 00:00:00 GMT"),
            (1_460_405_336, "Mon, 11 Apr 2016 20:08:56 GMT"),
            (1_798_761_599, "Thu, 31 Dec 2026 23:59:59 GMT"),
            (4_107_542_400, "Mon, 01 Mar 2100 00:00:00 GMT"),
        ] {
            assert_eq!(http_date(now), text);
        }
    }
    #[test]
    fn a_real_client_refuses_plain_http() {
        let keys = Keys {
            access: "a".into(),
            secret: "s".into(),
        };
        let mut c = Client::new(&keys, "cad.onshape.com").unwrap();
        assert_eq!(c.base, "https://cad.onshape.com");
        c.base = "http://127.0.0.1:9".into();
        c.pace = Duration::ZERO;
        let e = c
            .get::<serde_json::Value>("/x", &[], &AtomicBool::new(false))
            .unwrap_err();
        assert_eq!(status(&e), Some(0));
    }
}
