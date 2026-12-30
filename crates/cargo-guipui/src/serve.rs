//! Gives a browser on this computer the files of a page.

use std::fs;
use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

const PORT: u16 = 8000;
/// How many ports after the first are tried, as another application may be running.
const TRIED: u16 = 50;
/// More than a browser sends to ask for a file.
const LONGEST: u64 = 64 * 1024;
const PATIENCE: Duration = Duration::from_secs(20);

fn listen(asked: Option<u16>) -> Result<TcpListener, String> {
    let on = |port: u16| TcpListener::bind((Ipv4Addr::LOCALHOST, port));
    if let Some(port) = asked {
        return on(port).map_err(|why| format!("port {port} can't be used: {why}"));
    }
    for port in PORT..PORT + TRIED {
        match on(port) {
            Err(why) if why.kind() == ErrorKind::AddrInUse => {}
            other => return other.map_err(|why| format!("port {port} can't be used: {why}")),
        }
    }
    Err(format!("ports {PORT} to {} are all taken. Choose another with --port", PORT + TRIED - 1))
}

fn kind(place: &Path) -> &'static str {
    match place.extension().and_then(|end| end.to_str()).unwrap_or_default() {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json",
        "webmanifest" => "application/manifest+json",
        "wasm" => "application/wasm",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "txt" => "text/plain; charset=utf-8",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        _ => "application/octet-stream",
    }
}

fn plain(asked: &str) -> Option<String> {
    let mut plain = Vec::with_capacity(asked.len());
    let mut bytes = asked.bytes();
    while let Some(byte) = bytes.next() {
        if byte == b'%' {
            let digits = [bytes.next()?, bytes.next()?];
            plain.push(u8::from_str_radix(std::str::from_utf8(&digits).ok()?, 16).ok()?);
        } else {
            plain.push(byte);
        }
    }
    String::from_utf8(plain).ok()
}

/// The file an address is of. An application has pages with addresses of their own, and it's the same file for each.
fn found(page: &Path, address: &str) -> Option<PathBuf> {
    let asked = plain(address.split(['?', '#']).next()?.trim_start_matches('/'))?;
    let asked = Path::new(&asked);
    if !asked.components().all(|part| matches!(part, Component::Normal(_))) {
        return None;
    }
    let place = page.join(asked);
    if place.is_file() {
        return Some(place);
    }
    asked.extension().is_none().then(|| page.join("index.html"))
}

fn answer(page: &Path, mut browser: TcpStream) -> std::io::Result<()> {
    browser.set_read_timeout(Some(PATIENCE))?;
    browser.set_write_timeout(Some(PATIENCE))?;
    let mut said = BufReader::new(browser.try_clone()?.take(LONGEST)).lines();
    let first = said.next().transpose()?.unwrap_or_default();
    for line in said {
        if line?.is_empty() {
            break;
        }
    }
    let mut words = first.split(' ');
    let (doing, address) = (words.next().unwrap_or_default(), words.next().unwrap_or_default());
    let (status, kind, held) = if !matches!(doing, "GET" | "HEAD") {
        ("405 Method Not Allowed", "text/plain", Vec::new())
    } else {
        match found(page, address).and_then(|place| Some((kind(&place), fs::read(place).ok()?))) {
            Some((kind, held)) => ("200 OK", kind, held),
            None => ("404 Not Found", "text/plain", b"There's nothing here".to_vec()),
        }
    };
    // Built again, it has to be asked for again.
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        held.len()
    );
    browser.write_all(head.as_bytes())?;
    if doing != "HEAD" {
        browser.write_all(&held)?;
    }
    browser.flush()
}

/// Goes on until it's stopped.
pub fn serve(page: PathBuf, port: Option<u16>, title: &str) -> Result<(), String> {
    let listener = listen(port)?;
    let port = listener.local_addr().map_err(|why| why.to_string())?.port();
    println!("{title} is at http://localhost:{port}. Ctrl and C stops it.");
    let page = Arc::new(page);
    for browser in listener.incoming().flatten() {
        let page = Arc::clone(&page);
        // One that goes away in the middle has nobody left to tell.
        thread::spawn(move || answer(&page, browser).ok());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::{env, fs, process, thread};

    use super::{answer, found, listen};

    #[test]
    fn an_address_leads_only_to_what_the_page_has() {
        let page = env::temp_dir().join(format!("guipui-served-{}", process::id()));
        fs::create_dir_all(page.join("art")).unwrap();
        for file in ["index.html", "app.js", "art/a b.png"] {
            fs::write(page.join(file), file).unwrap();
        }
        let leads = |address: &str| found(&page, address).map(|place| place.strip_prefix(&page).unwrap().to_owned());
        for (address, file) in [
            ("/", "index.html"),
            ("/app.js?123", "app.js"),
            ("/art/a%20b.png", "art/a b.png"),
            ("/notes", "index.html"),
        ] {
            assert_eq!(leads(address).as_deref(), Some(file.as_ref()), "{address}");
        }
        for address in ["/other.js", "/../secret", "/%2e%2e/secret", "/art/../../secret", "/%zz", "/a%"] {
            assert_eq!(leads(address), None, "{address}");
        }

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let place = listener.local_addr().unwrap();
        let (served, taken) = (page.clone(), listen(Some(place.port())));
        assert!(taken.is_err());
        let serving = thread::spawn(move || answer(&served, listener.accept().unwrap().0));
        let mut browser = TcpStream::connect(place).unwrap();
        browser.write_all(b"GET /app.js HTTP/1.1\r\nHost: localhost\r\n\r\n").unwrap();
        let mut said = String::new();
        browser.read_to_string(&mut said).unwrap();
        serving.join().unwrap().unwrap();
        assert!(
            said.starts_with("HTTP/1.1 200 OK\r\nContent-Type: text/javascript") && said.ends_with("\r\n\r\napp.js")
        );
        fs::remove_dir_all(page).unwrap();
    }
}
