use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use rand::RngCore;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::Duration;

const AUTHORITY_URL: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0";
const SCOPE: &str = "XboxLive.signin offline_access";

pub struct MicrosoftSession {
    pub access_token: String,
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
}

pub fn sign_in(client_id: &str) -> Result<MicrosoftSession, String> {
    let (listener, redirect_uri) = bind_redirect()?;

    let verifier = random_token(32);
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let state = random_token(16);

    let url = format!(
        "{AUTHORITY_URL}/authorize?client_id={}&response_type=code&redirect_uri={}&response_mode=query&scope={}&state={}&code_challenge={}&code_challenge_method=S256&prompt=select_account",
        encode(client_id),
        encode(&redirect_uri),
        encode(SCOPE),
        state,
        challenge,
    );

    webbrowser::open(&url).map_err(|e| format!("Cannot open the browser: {e}"))?;

    let code = wait_for_code(&listener, &state)?;

    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(30))
        .timeout_write(Duration::from_secs(30))
        .build();

    let response = agent
        .post(&format!("{AUTHORITY_URL}/token"))
        .send_form(&[
            ("client_id", client_id),
            ("grant_type", "authorization_code"),
            ("code", code.as_str()),
            ("redirect_uri", redirect_uri.as_str()),
            ("code_verifier", verifier.as_str()),
            ("scope", SCOPE),
        ])
        .map_err(microsoft_error)?;

    let token: TokenResponse = response
        .into_json()
        .map_err(|e| format!("Cannot read the sign-in response: {e}"))?;

    Ok(MicrosoftSession {
        access_token: token.access_token,
    })
}

// Uses http://localhost:<random port> by default. Set KOFI_REDIRECT_URI to use a
// different loopback redirect URI, for example http://localhost:8080.
fn bind_redirect() -> Result<(TcpListener, String), String> {
    if let Ok(uri) = std::env::var("KOFI_REDIRECT_URI") {
        let port = uri
            .rsplit(':')
            .next()
            .and_then(|part| part.split('/').next())
            .and_then(|port| port.parse::<u16>().ok())
            .ok_or("KOFI_REDIRECT_URI must contain a port, for example http://localhost:8080")?;
        let listener = TcpListener::bind(("127.0.0.1", port))
            .map_err(|e| format!("Cannot open the local sign-in port {port}: {e}"))?;
        return Ok((listener, uri));
    }

    let listener = TcpListener::bind("127.0.0.1:0")
        .map_err(|e| format!("Cannot open the local sign-in port: {e}"))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("Cannot read the local sign-in port: {e}"))?
        .port();
    Ok((listener, format!("http://localhost:{port}")))
}

fn wait_for_code(listener: &TcpListener, expected_state: &str) -> Result<String, String> {
    for stream in listener.incoming() {
        let mut stream = match stream {
            Ok(stream) => stream,
            Err(_) => continue,
        };
        let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));

        let mut buf = [0u8; 8192];
        let size = match stream.read(&mut buf) {
            Ok(size) => size,
            Err(_) => continue,
        };
        let request = String::from_utf8_lossy(&buf[..size]);
        let target = request
            .lines()
            .next()
            .and_then(|line| line.split_whitespace().nth(1))
            .unwrap_or("");
        let Some((_, query)) = target.split_once('?') else {
            respond(&mut stream, "text/html", &page("Kofi", "Waiting for sign-in..."));
            continue;
        };
        let params = parse_query(query);

        if let Some(error) = params.get("error") {
            let detail = params
                .get("error_description")
                .map(String::as_str)
                .unwrap_or(error.as_str());
            respond(&mut stream, "text/html", &page("Sign-in failed", "You can close this window and return to Kofi."));
            return Err(format!("Microsoft sign-in failed: {detail}"));
        }

        if let Some(code) = params.get("code") {
            let returned_state = params.get("state").map(String::as_str).unwrap_or("");
            if returned_state != expected_state {
                respond(&mut stream, "text/html", &page("Sign-in failed", "You can close this window and return to Kofi."));
                return Err("The sign-in response does not match this request.".into());
            }
            respond(&mut stream, "text/html", &page("Signed in", "You can close this window and return to Kofi."));
            return Ok(code.clone());
        }

        respond(&mut stream, "text/html", &page("Kofi", "Return to Kofi and try again."));
    }
    Err("Sign-in was cancelled.".into())
}

fn microsoft_error(error: ureq::Error) -> String {
    match error {
        ureq::Error::Status(code, response) => {
            let body = response.into_string().unwrap_or_default();
            let detail = serde_json::from_str::<serde_json::Value>(&body)
                .ok()
                .and_then(|value| {
                    value
                        .get("error_description")
                        .or_else(|| value.get("error"))
                        .and_then(|field| field.as_str())
                        .map(str::to_string)
                })
                .unwrap_or(body);
            if detail.is_empty() {
                format!("Microsoft sign-in failed (HTTP {code}).")
            } else {
                format!("Microsoft sign-in failed: {detail}")
            }
        }
        ureq::Error::Transport(error) => {
            format!("Microsoft sign-in failed: network error ({error}).")
        }
    }
}

fn respond(stream: &mut TcpStream, content_type: &str, body: &str) {
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.flush();
}

fn page(title: &str, message: &str) -> String {
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>{title}</title></head><body style=\"font-family:sans-serif;text-align:center;padding-top:4rem\"><h1>{title}</h1><p>{message}</p></body></html>"
    )
}

fn parse_query(query: &str) -> HashMap<String, String> {
    query
        .split('&')
        .filter_map(|pair| {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            if key.is_empty() {
                None
            } else {
                Some((decode(key), decode(value)))
            }
        })
        .collect()
}

fn random_token(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes];
    let mut rng = rand::rngs::OsRng;
    rng.fill_bytes(&mut buf);
    URL_SAFE_NO_PAD.encode(buf)
}

fn encode(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(byte as char);
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

fn decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3])
                    .ok()
                    .and_then(|h| u8::from_str_radix(h, 16).ok());
                match hex {
                    Some(byte) => {
                        out.push(byte);
                        i += 3;
                    }
                    None => {
                        out.push(b'%');
                        i += 1;
                    }
                }
            }
            byte => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}
