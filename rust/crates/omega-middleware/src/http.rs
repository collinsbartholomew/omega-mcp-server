//! Minimal HTTP stand-in so the ported middleware can express a handler
//! chain without pulling in an HTTP server crate. The Go `net/http`
//! surface used here is small: `Handler`, `ResponseWriter`, `Request`,
//! status codes and a case-insensitive header map.

use std::fmt;
use std::net::IpAddr;
use std::str::FromStr;

/// HTTP status codes used by the ported middleware.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusCode {
    OK = 200,
    BadRequest = 400,
    Unauthorized = 401,
    Forbidden = 403,
    NotFound = 404,
    TooManyRequests = 429,
    InternalServerError = 500,
    NotImplemented = 501,
    BadGateway = 502,
    ServiceUnavailable = 503,
    GatewayTimeout = 504,
    NoContent = 204,
}

impl StatusCode {
    pub fn as_u16(self) -> u16 {
        self as u16
    }
}

impl fmt::Display for StatusCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.as_u16())
    }
}

/// A small header map. Lookup is case-insensitive, mirroring
/// `http.Header.Get`. Multiple values for a name are kept; `get` returns
/// the most recently set one.
#[derive(Clone, Debug, Default)]
pub struct HeaderMap(Vec<(String, String)>);

impl HeaderMap {
    pub fn new() -> Self {
        Self(Vec::new())
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        let n = name.to_ascii_lowercase();
        self.0
            .iter()
            .rev()
            .find(|(k, _)| k.to_ascii_lowercase() == n)
            .map(|(_, v)| v.as_str())
    }

    pub fn set(&mut self, name: &str, value: &str) {
        let n = name.to_ascii_lowercase();
        if let Some(pos) = self.0.iter().position(|(k, _)| k.to_ascii_lowercase() == n) {
            self.0[pos].1 = value.to_string();
        } else {
            self.0.push((name.to_string(), value.to_string()));
        }
    }

    pub fn add(&mut self, name: &str, value: &str) {
        self.0.push((name.to_string(), value.to_string()));
    }

    pub fn iter(&self) -> impl Iterator<Item = (&String, &String)> {
        self.0.iter().map(|(k, v)| (k, v))
    }
}

/// Query-string parameters.
#[derive(Clone, Debug, Default)]
pub struct Query(Vec<(String, String)>);

impl Query {
    pub fn new(pairs: Vec<(String, String)>) -> Self {
        Self(pairs)
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }
}

/// An incoming request.
#[derive(Clone, Debug, Default)]
pub struct Request {
    pub method: String,
    pub path: String,
    pub query: Query,
    pub header: HeaderMap,
    pub remote_addr: String,
    pub user_agent: String,
}

impl Request {
    pub fn uri_path(&self) -> &str {
        &self.path
    }
}

/// A response writer capturing status, headers and body.
pub trait ResponseWriter {
    fn header(&mut self) -> &mut HeaderMap;
    fn write_header(&mut self, code: StatusCode);
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize>;
    fn status_code(&self) -> Option<StatusCode>;
}

/// A handler: the unit of the middleware chain.
pub trait Handler {
    fn serve(&self, req: &Request, res: &mut dyn ResponseWriter);
}

impl<F> Handler for F
where
    F: Fn(&Request, &mut dyn ResponseWriter),
{
    fn serve(&self, req: &Request, res: &mut dyn ResponseWriter) {
        self(req, res)
    }
}

/// An in-memory response recorder for tests and for wrapping inner handlers.
#[derive(Clone, Debug, Default)]
pub struct Recorder {
    pub status_code: Option<StatusCode>,
    pub header: HeaderMap,
    pub body: Vec<u8>,
    wrote_header: bool,
}

impl Recorder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn code(&self) -> u16 {
        self.status_code.map(StatusCode::as_u16).unwrap_or(200)
    }

    pub fn body_string(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

impl ResponseWriter for Recorder {
    fn header(&mut self) -> &mut HeaderMap {
        &mut self.header
    }

    fn write_header(&mut self, code: StatusCode) {
        if self.wrote_header {
            return;
        }
        self.wrote_header = true;
        self.status_code = Some(code);
    }

    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if !self.wrote_header {
            self.write_header(StatusCode::OK);
        }
        self.body.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn status_code(&self) -> Option<StatusCode> {
        self.status_code
    }
}

// ---------------------------------------------------------------------------
// Trusted-proxy / client IP logic (net.ParseCIDR + net.Contains in Go).
//
// std has no stable `IpNet::contains`, so a small CIDR matcher is implemented
// here. The defaults mirror the Go code: loopback only, plus anything listed
// in `OMEGA_TRUSTED_PROXIES`.
// ---------------------------------------------------------------------------

/// A single CIDR network (`A.B.C.D/len` or an IPv6 address/prefix).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cidr {
    network: IpAddr,
    prefix: u8,
}

impl Cidr {
    fn mask_for(prefix: u8, is_v6: bool) -> u128 {
        let bits: u32 = if is_v6 { 128 } else { 32 };
        if prefix == 0 {
            return 0;
        }
        ((u128::MAX).checked_shl(bits - prefix as u32)).unwrap_or(0)
    }

    pub fn contains(&self, ip: IpAddr) -> bool {
        match (self.network, ip) {
            (IpAddr::V4(a), IpAddr::V4(b)) => {
                let mask = Self::mask_for(self.prefix, false);
                (u32::from(a) & mask as u32) == (u32::from(b) & mask as u32)
            }
            (IpAddr::V6(a), IpAddr::V6(b)) => {
                let mask = Self::mask_for(self.prefix, true);
                (u128::from(a) & mask) == (u128::from(b) & mask)
            }
            _ => false,
        }
    }
}

impl FromStr for Cidr {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let parts: Vec<&str> = s.splitn(2, '/').collect();
        let network = IpAddr::from_str(parts[0]).map_err(|e| e.to_string())?;
        let prefix: u8 = if parts.len() == 2 {
            parts[1]
                .parse()
                .map_err(|e| format!("invalid prefix: {e}"))?
        } else {
            match network {
                IpAddr::V4(_) => 32,
                IpAddr::V6(_) => 128,
            }
        };
        let max = if network.is_ipv4() { 32 } else { 128 };
        if prefix > max {
            return Err(format!("prefix {prefix} > {max} for {network}"));
        }
        Ok(Self { network, prefix })
    }
}

/// Default trusted proxies: IPv4 loopback `/8` and IPv6 loopback `/128`.
fn default_trusted_proxies() -> Vec<Cidr> {
    let mut nets = Vec::new();
    if let Ok(c) = "127.0.0.0/8".parse::<Cidr>() {
        nets.push(c);
    }
    if let Ok(c) = "::1/128".parse::<Cidr>() {
        nets.push(c);
    }
    nets
}

/// The trusted proxies, honoring `OMEGA_TRUSTED_PROXIES` (comma-separated
/// CIDRs). Mirror of the Go package-level `trustedProxies`.
pub fn trusted_proxies() -> Vec<Cidr> {
    let mut nets = default_trusted_proxies();
    if let Ok(env) = std::env::var("OMEGA_TRUSTED_PROXIES")
        && !env.is_empty()
    {
        for cidr in env.split(',') {
            let cidr = cidr.trim();
            if cidr.is_empty() {
                continue;
            }
            if let Ok(c) = cidr.parse::<Cidr>() {
                nets.push(c);
            }
        }
    }
    nets
}

pub fn is_trusted_proxy(ip: &str) -> bool {
    let parsed = IpAddr::from_str(ip);
    let Ok(ip) = parsed else {
        return false;
    };
    trusted_proxies().iter().any(|n| n.contains(ip))
}

/// Split `host:port` into host, mirroring `net.SplitHostPort`.
pub fn split_host_port(addr: &str) -> (&str, Option<&str>) {
    match addr.rfind(':') {
        Some(i) if i > 0 => (&addr[..i], Some(&addr[i + 1..])),
        _ => (addr, None),
    }
}

/// The client IP for a request, honouring forwarding headers only from
/// trusted proxies (loopback by default). Mirrors the Go `clientIP`.
pub fn client_ip(req: &Request) -> String {
    let (host, _) = split_host_port(&req.remote_addr);
    let host = if host.is_empty() {
        &req.remote_addr
    } else {
        host
    };

    if is_trusted_proxy(host) {
        if let Some(xff) = req.header.get("X-Forwarded-For")
            && let Some(first) = xff.split(',').next()
        {
            return first.trim().to_string();
        }
        if let Some(xri) = req.header.get("X-Real-IP") {
            return xri.trim().to_string();
        }
    }
    host.to_string()
}

#[cfg(test)]
mod tests {
    use std::net::{Ipv4Addr, Ipv6Addr};

    use super::*;

    #[test]
    fn header_get_case_insensitive() {
        let mut h = HeaderMap::new();
        h.set("X-Custom-Key", "value1");
        assert_eq!(h.get("x-custom-key"), Some("value1"));
        assert_eq!(h.get("X-CUSTOM-KEY"), Some("value1"));
        h.set("X-Custom-Key", "value2");
        assert_eq!(h.get("x-custom-key"), Some("value2"));
    }

    #[test]
    fn cidr_contains_loopback() {
        let v4: Cidr = "127.0.0.0/8".parse().unwrap();
        assert!(v4.contains(IpAddr::V4(Ipv4Addr::new(127, 0, 0, 1))));
        assert!(!v4.contains(IpAddr::V4(Ipv4Addr::new(128, 0, 0, 1))));
        let v6: Cidr = "::1/128".parse().unwrap();
        assert!(v6.contains(IpAddr::V6(Ipv6Addr::new(0, 0, 0, 0, 0, 0, 0, 1))));
    }

    #[test]
    fn client_ip_trusted_proxy_uses_xff() {
        let req = Request {
            remote_addr: "127.0.0.1:54321".to_string(),
            user_agent: "test".to_string(),
            ..Default::default()
        };
        let mut r2 = req.clone();
        r2.header.set("X-Forwarded-For", "203.0.113.5, 10.0.0.1");
        assert_eq!(client_ip(&r2), "203.0.113.5");
        let mut r3 = req.clone();
        r3.header.set("X-Real-IP", "203.0.113.7");
        assert_eq!(client_ip(&r3), "203.0.113.7");
        // Not trusted: remote addr is returned as-is.
        let mut r4 = req.clone();
        r4.remote_addr = "203.0.113.9:54321".to_string();
        r4.header.set("X-Forwarded-For", "10.0.0.1");
        assert_eq!(client_ip(&r4), "203.0.113.9");
    }

    #[test]
    fn recorder_defaults_to_200() {
        let mut rec = Recorder::new();
        rec.write(b"hi").unwrap();
        assert_eq!(rec.code(), 200);
        assert_eq!(rec.body_string(), "hi");
    }
}
