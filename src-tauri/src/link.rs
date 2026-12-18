//! Receives VINs and diagnosis reports from the phone and the tablet, over the local network.
//! Every message and answer is encrypted (AES-256-GCM) with a key that the devices get only from
//! the QR code on this screen, so nobody else on the network can read or send anything.
//!
//! A message is a 12-byte nonce, then the encrypted: length of the JSON (4 bytes, big endian),
//! the JSON, and the pages one after the other. The answer is a nonce and encrypted JSON, tied
//! to the nonce of its message.

use std::io::Read;
use std::net::{IpAddr, UdpSocket};

use aes_gcm::aead::{Aead, Payload};
use aes_gcm::{Aes256Gcm, KeyInit, Nonce};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::{Deserialize, Serialize};
use tiny_http::{Method, Request, Response, Server};

pub const PORT: u16 = 47815;
const PATH: &str = "/asistent-itp/1";
const REQUEST: &[u8] = b"asistent-itp-1";
/// What a device broadcasts when the PC's address has changed, and the answer.
const WHERE: &[u8] = b"asistent-itp?";
const HERE: &[u8] = b"asistent-itp!";
const MAX_BODY: usize = 40 * 1024 * 1024;
const NONCE: usize = 12;

pub type Key = [u8; 32];

#[derive(Debug, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Message {
    /// Only checks the connection.
    Hello,
    /// Read from a photo and confirmed by the inspector.
    Vin { vin: String },
    /// `pages` are the sizes of the pictures that follow.
    Scan { id: String, vin: Option<String>, pages: Vec<usize> },
}

#[derive(Serialize)]
struct Answer {
    ok: bool,
    error: Option<String>,
}

pub fn new_key() -> Result<Key, String> {
    let mut key = Key::default();
    getrandom::fill(&mut key).map_err(|e| e.to_string())?;
    Ok(key)
}

pub fn key_text(key: &Key) -> String {
    URL_SAFE_NO_PAD.encode(key)
}

pub fn read_key(text: &str) -> Option<Key> {
    URL_SAFE_NO_PAD.decode(text).ok()?.try_into().ok()
}

/// This PC's address on the local network. Nothing is sent to find it.
pub fn address() -> Option<IpAddr> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("192.0.2.1:9").ok()?;
    socket.local_addr().ok().map(|a| a.ip()).filter(|ip| !ip.is_loopback() && !ip.is_unspecified())
}

/// The QR code, one text per row: # is dark.
pub fn pairing_code(key: &Key, address: IpAddr) -> Result<Vec<String>, String> {
    let text = format!("asistent-itp:1:{address}:{PORT}:{}", key_text(key));
    let code = qrcode::QrCode::new(text).map_err(|e| e.to_string())?;
    let dark = code.to_colors().into_iter().map(|c| if c == qrcode::Color::Dark { '#' } else { ' ' });
    Ok(dark.collect::<Vec<char>>().chunks(code.width()).map(|row| row.iter().collect()).collect())
}

/// Tells the paired devices where the PC is. Says nothing else, to anybody.
pub fn answer_searches() -> std::io::Result<()> {
    let socket = UdpSocket::bind(("0.0.0.0", PORT))?;
    let mut buffer = [0; 64];
    loop {
        // On Windows an earlier answer that did not arrive shows up here as an error.
        if let Ok((length, from)) = socket.recv_from(&mut buffer)
            && &buffer[..length] == WHERE
        {
            let _ = socket.send_to(HERE, from);
        }
    }
}

/// Answers one request. A request with another key gets no explanation.
pub fn answer(mut request: Request, key: &Key, take: impl FnOnce(Message, Vec<Vec<u8>>) -> Result<(), String>) {
    let length = request.body_length().unwrap_or(usize::MAX);
    if request.method() != &Method::Post || request.url() != PATH || length > MAX_BODY {
        let _ = request.respond(Response::empty(404));
        return;
    }
    let mut body = Vec::new();
    if request.as_reader().take(MAX_BODY as u64).read_to_end(&mut body).is_err() {
        return;
    }
    let Some((message, pages)) = open(key, &body) else {
        let _ = request.respond(Response::empty(403));
        return;
    };
    let result = take(message, pages);
    let answer = Answer { ok: result.is_ok(), error: result.err() };
    let _ = match seal(key, &body[..NONCE], &serde_json::to_vec(&answer).unwrap_or_default()) {
        Some(data) => request.respond(Response::from_data(data)),
        None => request.respond(Response::empty(500)),
    };
}

pub fn listen(port: u16) -> Result<Server, String> {
    Server::http(("0.0.0.0", port)).map_err(|e| e.to_string())
}

fn open(key: &Key, body: &[u8]) -> Option<(Message, Vec<Vec<u8>>)> {
    let plain = unseal(key, REQUEST, body)?;
    let (length, rest) = plain.split_first_chunk::<4>()?;
    let (json, mut rest) = rest.split_at_checked(u32::from_be_bytes(*length) as usize)?;
    let message: Message = serde_json::from_slice(json).ok()?;
    let mut pages = Vec::new();
    if let Message::Scan { pages: sizes, .. } = &message {
        for size in sizes {
            let (page, after) = rest.split_at_checked(*size)?;
            pages.push(page.to_vec());
            rest = after;
        }
    }
    rest.is_empty().then_some((message, pages))
}

fn seal(key: &Key, about: &[u8], plain: &[u8]) -> Option<Vec<u8>> {
    let mut nonce = [0u8; NONCE];
    getrandom::fill(&mut nonce).ok()?;
    let data = Aes256Gcm::new_from_slice(key)
        .ok()?
        .encrypt(&Nonce::from(nonce), Payload { msg: plain, aad: about })
        .ok()?;
    Some([&nonce[..], &data].concat())
}

fn unseal(key: &Key, about: &[u8], data: &[u8]) -> Option<Vec<u8>> {
    let (nonce, data) = data.split_first_chunk::<NONCE>()?;
    Aes256Gcm::new_from_slice(key).ok()?.decrypt(&Nonce::from(*nonce), Payload { msg: data, aad: about }).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::net::{SocketAddr, TcpStream};

    fn body(key: &Key, json: &str, pages: &[u8]) -> Vec<u8> {
        let plain = [&(json.len() as u32).to_be_bytes()[..], json.as_bytes(), pages].concat();
        seal(key, REQUEST, &plain).unwrap()
    }
    /// Sends like a device would. Returns the status and the body of the answer.
    fn post(to: SocketAddr, path: &str, body: &[u8]) -> (u16, Vec<u8>) {
        let mut stream = TcpStream::connect(("127.0.0.1", to.port())).unwrap();
        write!(stream, "POST {path} HTTP/1.1\r\nHost: pc\r\nConnection: close\r\nContent-Length: {}\r\n\r\n", body.len()).unwrap();
        stream.write_all(body).unwrap();
        let mut all = Vec::new();
        stream.read_to_end(&mut all).unwrap();
        let end = all.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
        let status = std::str::from_utf8(&all[9..12]).unwrap().parse().unwrap();
        (status, all[end..].to_vec())
    }

    #[test]
    fn only_a_paired_device_is_heard() {
        let (key, other) = (new_key().unwrap(), new_key().unwrap());
        let server = listen(0).unwrap();
        let to = server.server_addr().to_ip().unwrap();
        let heard = std::thread::spawn(move || {
            let mut heard = Vec::new();
            for _ in 0..5 {
                answer(server.recv().unwrap(), &key, |message, pages| {
                    let refused = message == Message::Hello;
                    heard.push((message, pages));
                    if refused { Err("Nu acum.".into()) } else { Ok(()) }
                });
            }
            heard
        });
        let reply = |sent: &[u8], got: &[u8]| String::from_utf8(unseal(&key, &sent[..NONCE], got).unwrap()).unwrap();

        let scan = body(&key, r#"{"kind":"scan","id":"t","vin":null,"pages":[2,3]}"#, b"aabbb");
        let (status, got) = post(to, PATH, &scan);
        assert_eq!((status, reply(&scan, &got).as_str()), (200, r#"{"ok":true,"error":null}"#));
        let hello = body(&key, r#"{"kind":"hello"}"#, b"");
        let (_, got) = post(to, PATH, &hello);
        assert_eq!(reply(&hello, &got), r#"{"ok":false,"error":"Nu acum."}"#);
        // An answer to another message is not accepted.
        assert_eq!(unseal(&key, &scan[..NONCE], &got), None);

        assert_eq!(post(to, PATH, &body(&other, r#"{"kind":"hello"}"#, b"")), (403, vec![]));
        assert_eq!(post(to, PATH, b"short"), (403, vec![]));
        assert_eq!(post(to, "/", &hello).0, 404);
        let scan = Message::Scan { id: "t".into(), vin: None, pages: vec![2, 3] };
        assert_eq!(heard.join().unwrap(), [(scan, vec![b"aa".to_vec(), b"bbb".to_vec()]), (Message::Hello, vec![])]);
    }

    #[test]
    fn sizes_that_do_not_add_up_are_refused() {
        let key = new_key().unwrap();
        for pages in ["[2]", "[9]", "[2,3,1]"] {
            let json = format!(r#"{{"kind":"scan","id":"t","vin":"x","pages":{pages}}}"#);
            assert_eq!(open(&key, &body(&key, &json, b"aabbb")), None, "{pages}");
        }
        let vin = body(&key, r#"{"kind":"vin","vin":"WVWZZZ1JZ3W000001"}"#, b"");
        assert_eq!(open(&key, &vin), Some((Message::Vin { vin: "WVWZZZ1JZ3W000001".into() }, vec![])));
    }

    #[test]
    fn the_code_holds_the_whole_key() {
        let key = new_key().unwrap();
        assert_eq!(read_key(&key_text(&key)), Some(key));
        assert_eq!(read_key("scurt"), None);
        let rows = pairing_code(&key, "192.168.1.20".parse().unwrap()).unwrap();
        assert!(rows.len() > 20 && rows.iter().all(|r| r.chars().count() == rows.len()));
    }
}
