//! Shared helpers for desktop OAuth: PKCE, random state, and a one-shot HTTP
//! loopback listener bound to 127.0.0.1 only (RFC 8252). Used by Google Calendar.
//! The ChatGPT provider (`providers::chatgpt::oauth`) has its own equivalent,
//! verified implementation; it can adopt these helpers later without behaviour
//! change (kept separate for now to avoid churn in verified code).

use crate::error::{AppError, AppResult, ErrorCode};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use rand::RngCore;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::Notify;

pub fn random_token(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes];
    rand::rng().fill_bytes(&mut buf);
    URL_SAFE_NO_PAD.encode(buf)
}

pub struct Pkce {
    pub verifier: String,
    pub challenge: String,
}

/// RFC 7636 S256 pair (64-character verifier).
pub fn pkce() -> Pkce {
    let verifier = random_token(48);
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    Pkce { verifier, challenge }
}

/// Bind the loopback listener on an OS-assigned port. Bind *before* opening the browser.
pub async fn bind() -> AppResult<(TcpListener, u16)> {
    let listener = TcpListener::bind(("127.0.0.1", 0))
        .await
        .map_err(|e| AppError::internal(format!("Could not open the local sign-in listener: {e}")))?;
    let port = listener.local_addr().map_err(|e| AppError::internal(e.to_string()))?.port();
    Ok((listener, port))
}

/// Wait for the browser redirect to `path`, validate `state`, answer with a small
/// page and return the callback's query parameters. Requests to other paths get 404
/// and are ignored (browsers probe /favicon.ico).
pub async fn await_callback(
    listener: TcpListener,
    path: &str,
    expected_state: &str,
    timeout: Duration,
    cancel: Arc<Notify>,
    service_name: &str,
) -> AppResult<HashMap<String, String>> {
    let accept_loop = async {
        loop {
            let (mut sock, _) = listener.accept().await.map_err(|e| AppError::internal(e.to_string()))?;
            let mut buf = vec![0u8; 8192];
            let n = sock.read(&mut buf).await.unwrap_or(0);
            let req = String::from_utf8_lossy(&buf[..n]);
            let target = req.lines().next().unwrap_or_default().split_whitespace().nth(1).unwrap_or_default().to_string();
            if !(target == path || target.starts_with(&format!("{path}?"))) {
                let _ = sock.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
                continue;
            }
            let Ok(parsed) = url::Url::parse(&format!("http://127.0.0.1{target}")) else {
                let _ = sock.write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: 47\r\nConnection: close\r\n\r\nThis sign-in link is not valid for this window.").await;
                continue;
            };
            let params: HashMap<String, String> = parsed.query_pairs().into_owned().collect();
            // A request with the wrong state cannot belong to this sign-in: answer 400 and
            // keep waiting for the genuine redirect (review M7: no local denial of service).
            if params.get("state").map(String::as_str) != Some(expected_state) {
                let _ = sock.write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: 47\r\nConnection: close\r\n\r\nThis sign-in link is not valid for this window.").await;
                let _ = sock.shutdown().await;
                continue;
            }
            let (status, body, result) = if let Some(err) = params.get("error") {
                let msg = if err == "access_denied" { "Sign-in was cancelled.".to_string() } else { format!("{service_name} sign-in failed.") };
                ("200 OK", msg.clone(), Err(AppError::new(ErrorCode::AuthRequired, format!("{msg} ({err})"))))
            } else if params.contains_key("code") {
                ("200 OK", format!("{service_name} is connected. You can close this tab and return to StudySpace."), Ok(params.clone()))
            } else {
                ("400 Bad Request", "Sign-in response was incomplete.".to_string(), Err(AppError::invalid("Callback had no authorization code.")))
            };
            let html = format!(
                "<!doctype html><meta charset=utf-8><title>StudySpace</title>\
                 <body style=\"font:15px -apple-system,Segoe UI,sans-serif;background:#F6F5F1;color:#1D1C1A;display:grid;place-items:center;height:90vh\">\
                 <p>{body}</p></body>"
            );
            let resp = format!(
                "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{html}",
                html.len()
            );
            let _ = sock.write_all(resp.as_bytes()).await;
            let _ = sock.shutdown().await;
            return result;
        }
    };
    tokio::select! {
        r = tokio::time::timeout(timeout, accept_loop) => {
            r.map_err(|_| AppError::new(ErrorCode::Cancelled, "Sign-in timed out. Try again when you're ready."))?
        }
        _ = cancel.notified() => Err(AppError::new(ErrorCode::Cancelled, "Sign-in was cancelled.")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_is_s256() {
        let p = pkce();
        assert!((43..=128).contains(&p.verifier.len()));
        assert_eq!(p.challenge, URL_SAFE_NO_PAD.encode(Sha256::digest(p.verifier.as_bytes())));
    }

    #[tokio::test]
    async fn callback_validates_state_and_cancel_works() {
        let (l, port) = bind().await.unwrap();
        let t = tokio::spawn(async move { await_callback(l, "/cb", "s1", Duration::from_secs(5), Arc::new(Notify::new()), "X").await });
        let _ = reqwest::get(format!("http://127.0.0.1:{port}/favicon.ico")).await;
        let _ = reqwest::get(format!("http://127.0.0.1:{port}/cb?code=abc&state=s1")).await.unwrap();
        assert_eq!(t.await.unwrap().unwrap()["code"], "abc");

        // Review M7 (lows): a request with the wrong state is answered with 400 and
        // ignored; the real callback still completes the flow.
        let (l, port) = bind().await.unwrap();
        let t = tokio::spawn(async move { await_callback(l, "/cb", "s1", Duration::from_secs(5), Arc::new(Notify::new()), "X").await });
        let evil = reqwest::get(format!("http://127.0.0.1:{port}/cb?code=forged&state=evil")).await.unwrap();
        assert_eq!(evil.status().as_u16(), 400);
        assert!(!t.is_finished(), "a forged request must not abort the sign-in");
        let _ = reqwest::get(format!("http://127.0.0.1:{port}/cb?code=real&state=s1")).await.unwrap();
        assert_eq!(t.await.unwrap().unwrap()["code"], "real");

        let (l, _) = bind().await.unwrap();
        let cancel = Arc::new(Notify::new());
        let c2 = cancel.clone();
        let t = tokio::spawn(async move { await_callback(l, "/cb", "s1", Duration::from_secs(5), c2, "X").await });
        tokio::time::sleep(Duration::from_millis(50)).await;
        cancel.notify_waiters();
        assert_eq!(t.await.unwrap().unwrap_err().code, ErrorCode::Cancelled);
    }
}
