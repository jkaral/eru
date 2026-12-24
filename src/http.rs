//! Just enough of a web server for eru's window: one thread and one request per connection, on
//! this computer only. (tiny_http, used before, could leave a request waiting forever when the
//! browser opened several connections at once, and the window stayed blank.)

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::Duration;

use anyhow::{Context, Result, bail};

const MAX_HEAD: u64 = 64 << 10;
const MAX_BODY: u64 = 1 << 20;

pub struct Request {
    pub method: String,
    pub path: String,
    pub query: String,
    pub body: String,
    headers: Vec<(String, String)>,
}

impl Request {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

pub struct Response {
    code: u16,
    headers: Vec<(&'static str, &'static str)>,
    body: Vec<u8>,
}

impl Response {
    pub fn new(code: u16, content_type: &'static str, body: impl Into<Vec<u8>>) -> Self {
        Response {
            code,
            headers: vec![
                ("Content-Type", content_type),
                ("X-Content-Type-Options", "nosniff"),
            ],
            body: body.into(),
        }
    }

    pub fn with(mut self, name: &'static str, value: &'static str) -> Self {
        self.headers.push((name, value));
        self
    }
}

/// Answer requests for as long as eru runs.
pub fn serve(listener: TcpListener, answer: impl Fn(Request) -> Response + Send + Sync) {
    std::thread::scope(|scope| {
        for stream in listener.incoming() {
            let answer = &answer;
            match stream {
                Ok(stream) => {
                    scope.spawn(move || {
                        if let Err(e) = talk(stream, answer) {
                            tracing::debug!(error = %e, "request failed");
                        }
                    });
                }
                Err(e) => {
                    tracing::warn!(error = %e, "could not accept a connection");
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
        }
    });
}

fn talk(mut stream: TcpStream, answer: impl Fn(Request) -> Response) -> Result<()> {
    // Browsers open spare connections and may never use them.
    stream.set_read_timeout(Some(Duration::from_secs(30)))?;
    stream.set_write_timeout(Some(Duration::from_secs(30)))?;
    let response = match read(&mut stream)? {
        Some(request) => answer(request),
        None => return Ok(()),
    };
    let reason = match response.code {
        200 => "OK",
        403 => "Forbidden",
        404 => "Not Found",
        _ => "Bad Request",
    };
    let mut head = format!("HTTP/1.1 {} {reason}\r\n", response.code);
    for (name, value) in &response.headers {
        head += &format!("{name}: {value}\r\n");
    }
    head += &format!(
        "Content-Length: {}\r\nConnection: close\r\n\r\n",
        response.body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(&response.body)?;
    Ok(stream.flush()?)
}

/// Read one request. `None` when the other side hung up without sending one.
fn read(stream: impl Read) -> Result<Option<Request>> {
    let mut reader = BufReader::new(stream);
    let mut head = reader.by_ref().take(MAX_HEAD);
    let mut line = String::new();
    if head.read_line(&mut line)? == 0 {
        return Ok(None);
    }
    let mut parts = line.split_whitespace();
    let method = parts.next().context("no method")?.to_string();
    let url = parts.next().context("no address")?;
    let (path, query) = url.split_once('?').unwrap_or((url, ""));
    let (path, query) = (path.to_string(), query.to_string());
    let mut headers = vec![];
    loop {
        let mut line = String::new();
        if head.read_line(&mut line)? == 0 {
            bail!("the request stopped early or is too long");
        }
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        let (name, value) = line.split_once(':').context("not a header")?;
        headers.push((name.trim().to_string(), value.trim().to_string()));
    }
    let mut request = Request {
        method,
        path,
        query,
        headers,
        body: String::new(),
    };
    let length: u64 = match request.header("Content-Length") {
        Some(n) => n.parse()?,
        None => 0,
    };
    if length > MAX_BODY {
        bail!("the request is too long");
    }
    let mut body = vec![0; length as usize];
    reader.read_exact(&mut body)?;
    request.body = String::from_utf8(body)?;
    Ok(Some(request))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_requests() {
        let r = read(&b"POST /api/x?a=1 HTTP/1.1\r\nhost: h\r\nContent-Length: 2\r\n\r\n{}!"[..])
            .unwrap()
            .unwrap();
        assert_eq!(
            (r.method.as_str(), r.path.as_str(), r.query.as_str()),
            ("POST", "/api/x", "a=1")
        );
        assert_eq!((r.header("Host"), r.body.as_str()), (Some("h"), "{}"));
        assert!(read(&b""[..]).unwrap().is_none());
        assert!(read(&b"GET / HTTP/1.1\r\nHost: h\r\n"[..]).is_err());
        assert!(read(&b"POST / HTTP/1.1\r\nContent-Length: 99999999\r\n\r\n"[..]).is_err());
    }

    /// Browsers hold idle connections open while asking for more on others.
    #[test]
    fn idle_connections_never_block_others() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            serve(listener, |r| Response::new(200, "text/plain", r.path));
        });
        let idle: Vec<_> = (0..20)
            .map(|_| TcpStream::connect(address).unwrap())
            .collect();
        let mut busy = TcpStream::connect(address).unwrap();
        busy.set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        busy.write_all(b"GET /hello HTTP/1.1\r\n\r\n").unwrap();
        let mut text = String::new();
        busy.read_to_string(&mut text).unwrap();
        assert!(text.starts_with("HTTP/1.1 200 OK\r\n") && text.ends_with("\r\n\r\n/hello"));
        drop(idle);
    }
}
