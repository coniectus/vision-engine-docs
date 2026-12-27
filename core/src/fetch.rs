//! The only way out to the network: a fixed list of hosts, a small pause between requests.
use crate::api::ApiError;
use reqwest::{blocking::Client, Url};
use sha2::{Digest, Sha256};
use std::{
    io::Read,
    sync::{
        atomic::{AtomicU8, Ordering},
        Mutex,
    },
    time::{Duration, Instant},
};

const ALLOWED_HOSTS: &[&str] = &[
    "raw.githubusercontent.com",
    "codeload.github.com",
    "api.github.com",
    "github.com",
    "create.roblox.com",
    "setup.rbxcdn.com",
    "setup-rbxcdn.github.io",
];
/// Pages show their files from here. Only `get_sound` may read them.
const MEDIA_HOST: &str = "prod.docsiteassets.roblox.com";
/// Translation models come from here. Only `get_model` may read them.
const MODEL_HOST: &str = "firefox-settings-attachments.cdn.mozilla.net";
pub const SOUND_LIMIT: usize = 20 << 20;
pub const MODEL_LIMIT: usize = 64 << 20;
const TIME: Duration = Duration::from_secs(45);
/// A slow connection needs a while for the largest model.
const MODEL_TIME: Duration = Duration::from_secs(900);
const PAUSE: Duration = Duration::from_millis(300);

pub fn sha256_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

pub fn ensure_host_allowed(url: &str) -> Result<(), ApiError> {
    ensure_host(url, ALLOWED_HOSTS)
}
fn ensure_host(url: &str, hosts: &[&str]) -> Result<(), ApiError> {
    let allowed = Url::parse(url).is_ok_and(|u| {
        u.scheme() == "https"
            && u.port().is_none()
            && u.username().is_empty()
            && u.password().is_none()
            && u.host_str().is_some_and(|h| hosts.contains(&h))
    });
    if allowed {
        return Ok(());
    }
    Err(ApiError::new(
        "source",
        "This address is not one of the documentation sources, so it was not opened.",
    ))
}

pub trait Network: Send + Sync {
    /// The whole body of one address. A `stop` value of 2 ends the transfer.
    fn get(&self, url: &str, stop: &AtomicU8) -> Result<Vec<u8>, ApiError>;
    /// The bytes of one sound of the documentation, up to `SOUND_LIMIT`.
    fn get_sound(&self, url: &str, stop: &AtomicU8) -> Result<Vec<u8>, ApiError> {
        self.get(url, stop)
    }
    /// One file of a translation model, up to `MODEL_LIMIT`.
    /// `seen` hears how many bytes are here.
    fn get_model(
        &self,
        url: &str,
        stop: &AtomicU8,
        seen: &mut dyn FnMut(u64),
    ) -> Result<Vec<u8>, ApiError> {
        let data = self.get(url, stop)?;
        seen(data.len() as u64);
        Ok(data)
    }
    /// Several addresses in order, for a source that allows two requests at once.
    fn get_pair(&self, urls: &[String], stop: &AtomicU8) -> Vec<Result<Vec<u8>, ApiError>> {
        urls.iter().map(|url| self.get(url, stop)).collect()
    }
}

#[derive(Default)]
pub struct Http {
    client: Mutex<Option<Client>>,
    next: Mutex<Option<Instant>>,
}

pub(crate) fn offline() -> ApiError {
    ApiError::new(
        "offline",
        "The source could not be reached, try again when you are online.",
    )
}

fn status_error(status: u16, retry: Option<&str>) -> ApiError {
    let text = match status {
        403 | 429 => "The source asks for a pause, try again later.".to_owned(),
        404 => "The page does not exist at the source.".to_owned(),
        _ => format!("The source answered with error {status}, try again later."),
    };
    let mut error = ApiError::new(status.to_string(), text);
    if let Some(seconds) = retry.and_then(|s| s.trim().parse::<u64>().ok()) {
        error.hint = Some(format!("It can be asked again in {seconds} seconds."))
    }
    error
}

impl Http {
    fn client(&self) -> Result<Client, ApiError> {
        let mut slot = self.client.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(client) = slot.as_ref() {
            return Ok(client.clone());
        }
        let client = Client::builder()
            .user_agent("vw-docs/0.1 (Vision Engine Docs)")
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(8))
            .timeout(TIME)
            .build()
            .map_err(|_| offline())?;
        Ok(slot.insert(client).clone())
    }
    /// Waits for the next free moment, so requests start at least one pause apart.
    fn wait(&self, stop: &AtomicU8) -> Result<(), ApiError> {
        let at = {
            let mut next = self.next.lock().unwrap_or_else(|e| e.into_inner());
            let at = next.map_or_else(Instant::now, |t| t.max(Instant::now()));
            *next = Some(at + PAUSE);
            at
        };
        while Instant::now() < at {
            stopped(stop)?;
            std::thread::sleep(Duration::from_millis(20))
        }
        Ok(())
    }
}
fn stopped(stop: &AtomicU8) -> Result<(), ApiError> {
    if stop.load(Ordering::Acquire) == 2 {
        return Err(crate::update::cancelled());
    }
    Ok(())
}

impl Http {
    fn fetch(&self, url: &str, stop: &AtomicU8) -> Result<Vec<u8>, ApiError> {
        let cap = if url.contains("/tar.gz/") {
            256 << 20
        } else {
            24 << 20
        };
        self.fetch_up_to(url, stop, cap)
    }
    fn fetch_up_to(&self, url: &str, stop: &AtomicU8, cap: usize) -> Result<Vec<u8>, ApiError> {
        self.read_up_to(url, stop, cap, TIME, &mut |_| {})
    }
    fn read_up_to(
        &self,
        url: &str,
        stop: &AtomicU8,
        cap: usize,
        time: Duration,
        seen: &mut dyn FnMut(u64),
    ) -> Result<Vec<u8>, ApiError> {
        let client = self.client()?;
        self.wait(stop)?;
        // Large pages answer 502 to clients that do not accept compression.
        let mut response = client
            .get(url)
            .timeout(time)
            .header("accept-encoding", "gzip")
            .send()
            .map_err(|_| offline())?;
        let status = response.status().as_u16();
        if status != 200 {
            let retry = response
                .headers()
                .get("retry-after")
                .and_then(|v| v.to_str().ok());
            return Err(status_error(status, retry));
        }
        let too_large = || {
            ApiError::new(
                "size",
                "The download is much larger than expected, so it was not used.",
            )
        };
        // The length is the rest of the body, so it has to be read before the body is.
        let expected = response.content_length();
        if expected.is_some_and(|length| length > cap as u64) {
            return Err(too_large());
        }
        let mut data = Vec::new();
        let mut chunk = vec![0u8; 65536];
        loop {
            stopped(stop)?;
            let n = response.read(&mut chunk).map_err(|_| offline())?;
            if n == 0 {
                break;
            }
            if data.len() + n > cap {
                return Err(too_large());
            }
            data.extend_from_slice(&chunk[..n]);
            seen(data.len() as u64);
        }
        if expected.is_some_and(|length| length != data.len() as u64) {
            return Err(offline());
        }
        if response
            .headers()
            .get("content-encoding")
            .is_some_and(|v| v == "gzip")
        {
            let mut plain = Vec::new();
            flate2::read::MultiGzDecoder::new(data.as_slice())
                .take(cap as u64)
                .read_to_end(&mut plain)
                .map_err(|_| offline())?;
            return Ok(plain);
        }
        Ok(data)
    }
}

impl Network for Http {
    fn get(&self, url: &str, stop: &AtomicU8) -> Result<Vec<u8>, ApiError> {
        ensure_host_allowed(url)?;
        self.fetch(url, stop)
    }
    fn get_sound(&self, url: &str, stop: &AtomicU8) -> Result<Vec<u8>, ApiError> {
        ensure_host(url, &[MEDIA_HOST])?;
        self.fetch_up_to(url, stop, SOUND_LIMIT)
    }
    fn get_model(
        &self,
        url: &str,
        stop: &AtomicU8,
        seen: &mut dyn FnMut(u64),
    ) -> Result<Vec<u8>, ApiError> {
        ensure_host(url, &[MODEL_HOST])?;
        self.read_up_to(url, stop, MODEL_LIMIT, MODEL_TIME, seen)
    }
    fn get_pair(&self, urls: &[String], stop: &AtomicU8) -> Vec<Result<Vec<u8>, ApiError>> {
        std::thread::scope(|scope| {
            let jobs: Vec<_> = urls
                .iter()
                .map(|url| scope.spawn(move || self.get(url, stop)))
                .collect();
            jobs.into_iter()
                .map(|job| job.join().unwrap_or_else(|_| Err(offline())))
                .collect()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_hosts_over_https() {
        assert!(ensure_host_allowed("https://create.roblox.com/docs/release-notes").is_ok());
        for bad in [
            "http://create.roblox.com/docs",
            "https://create.roblox.com.example.org/",
            "https://example.org/create.roblox.com",
            "https://user@create.roblox.com/",
            "https://create.roblox.com:8443/",
            "file:///etc/hosts",
        ] {
            assert!(ensure_host_allowed(bad).is_err(), "{bad}");
        }
    }
    /// Answers once per connection on a local port.
    fn server(answers: &'static [&'static str]) -> String {
        use std::io::Write;
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for answer in answers {
                let (mut socket, _) = listener.accept().unwrap();
                let _ = socket.read(&mut [0u8; 2048]);
                let _ = socket.write_all(answer.as_bytes());
            }
        });
        address
    }
    #[test]
    fn sounds_come_from_one_host_and_have_a_limit() {
        let http = Http::default();
        let go = AtomicU8::new(1);
        for bad in [
            "https://create.roblox.com/a.mp3",
            "http://prod.docsiteassets.roblox.com/assets/a.mp3",
        ] {
            assert_eq!(
                http.get_sound(bad, &go).unwrap_err().code,
                "source",
                "{bad}"
            );
        }
        assert!(ensure_host_allowed("https://prod.docsiteassets.roblox.com/assets/a.mp3").is_err());
        let url = server(&[
            "HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello",
            "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\nhello",
            "HTTP/1.1 200 OK\r\nContent-Length: 4\r\nConnection: close\r\n\r\nhell",
        ]);
        // Announced and not announced.
        assert_eq!(http.fetch_up_to(&url, &go, 4).unwrap_err().code, "size");
        assert_eq!(http.fetch_up_to(&url, &go, 4).unwrap_err().code, "size");
        assert_eq!(http.fetch_up_to(&url, &go, 4).unwrap(), b"hell");
    }
    #[test]
    fn a_complete_body_passes_and_a_cut_one_fails() {
        let url = server(&[
            "HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello",
            "HTTP/1.1 200 OK\r\nContent-Length: 50\r\nConnection: close\r\n\r\nhello",
            "HTTP/1.1 429 Slow\r\nRetry-After: 30\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        ]);
        let http = Http::default();
        let go = AtomicU8::new(1);
        assert_eq!(http.fetch(&url, &go).unwrap(), b"hello");
        assert_eq!(http.fetch(&url, &go).unwrap_err().code, "offline");
        let slow = http.fetch(&url, &go).unwrap_err();
        assert_eq!(slow.code, "429");
        assert!(slow.hint.unwrap().contains("30 seconds"));
    }
}
