//! Phase 0 proof of concept: Sign in with ChatGPT + one plan-authorized inference.
//!
//! Run:  cargo run --example siwc_poc
//!
//! What it does (all against documented endpoints only):
//!   1. Opens your system browser at auth.openai.com with PKCE and a 127.0.0.1 loopback redirect.
//!   2. Exchanges the code, verifies the ID token (JWKS signature, issuer, audience, nonce).
//!   3. Reports granted scopes, lists models visible to the account, and streams one tiny
//!      `/v1/responses` request (`store:false`, `stream:true`).
//! Tokens are kept in memory only and are never printed. The OAuth client registered
//! by the first sign-in is visible and revocable in your ChatGPT settings.

use std::time::Duration;
use studyspace_lib::providers::chatgpt::{api, oauth};

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

#[tokio::main]
async fn main() {
    if let Err(e) = run().await {
        eprintln!("\nRESULT: BLOCKED — {:?}: {}", e.code, e.message);
        if let Some(d) = e.details {
            eprintln!("details: {d}");
        }
        std::process::exit(1);
    }
}

async fn run() -> Result<(), studyspace_lib::error::AppError> {
    let host_id = oauth::new_host_id();
    let (listener, port) = oauth::bind_loopback().await?;
    let req = oauth::build_authorize_request(None, &host_id, port);
    println!("Step 1/4 — opening the browser for Sign in with ChatGPT (listening on 127.0.0.1:{port}) ...");
    println!("If the browser does not open, paste this URL:\n{}\n", req.url);
    open_browser(&req.url);

    let cb = oauth::await_callback(listener, &req.state, Duration::from_secs(600)).await?;
    let client_id = cb.issued_client_id.clone().unwrap_or_else(|| req.request_client_id.clone());
    println!("Step 2/4 — callback received. issued client id present: {}", cb.issued_client_id.is_some());
    println!("          scopes in callback: {}", cb.scope.clone().unwrap_or_default());

    let tokens = oauth::exchange_code(&client_id, &cb.code, &req.pkce.verifier, &req.redirect_uri, now_ms()).await?;
    println!("          token exchange OK; granted scopes: {}", tokens.scope);
    println!("          plan-usage scope ({}) granted: {}", oauth::PLAN_SCOPE, tokens.has_plan_scope());
    println!("          refresh token issued: {}", tokens.refresh_token.is_some());
    if let Some(idt) = &tokens.id_token {
        match oauth::verify_id_token(idt, &client_id, &req.nonce).await {
            Ok(id) => println!("          ID token verified (signature/issuer/audience/nonce). email present: {}", id.email.is_some()),
            Err(e) => println!("          ID token verification FAILED: {}", e.message),
        }
    } else {
        println!("          no ID token returned");
    }
    if !tokens.has_plan_scope() {
        println!("\nRESULT: plan usage NOT granted — inference not attempted (identity-only sign-in).");
        return Ok(());
    }

    println!("Step 3/4 — listing models ...");
    let models = api::list_models(&tokens.access_token).await?;
    for m in models.iter().take(10) {
        println!("          - {} ({})", m.display_name, m.slug);
    }
    let Some(model) = models.first() else {
        println!("\nRESULT: signed in, but no models are listed for this account.");
        return Ok(());
    };

    println!("Step 4/4 — one short streamed inference with model {} ...", model.slug);
    let r = api::ResponseRequest {
        model: model.slug.clone(),
        instructions: "Reply with exactly one short sentence.".into(),
        input: vec![("user".into(), "Say hello to a student starting to use StudySpace.".into())],
        text_format: None,
    };
    let cancel = api::tokio_util_cancel::CancelFlag::new();
    print!("          > ");
    let out = api::stream_response(&tokens.access_token, &r, &cancel, |d| {
        print!("{d}");
        use std::io::Write;
        let _ = std::io::stdout().flush();
    })
    .await?;
    println!("\n          completed event received: {}", out.completed);

    println!("Refresh check — rotating refresh token ...");
    match oauth::refresh(&tokens, now_ms()).await {
        Ok(t2) => println!("          refresh OK; new refresh token differs: {}", t2.refresh_token != tokens.refresh_token),
        Err(e) => println!("          refresh failed: {}", e.message),
    }
    println!("\nRESULT: VERIFIED — plan-authorized inference works for this account.");
    Ok(())
}

fn open_browser(url: &str) {
    #[cfg(target_os = "windows")]
    let r = std::process::Command::new("rundll32").args(["url.dll,FileProtocolHandler", url]).spawn();
    #[cfg(target_os = "macos")]
    let r = std::process::Command::new("open").arg(url).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let r = std::process::Command::new("xdg-open").arg(url).spawn();
    if let Err(e) = r {
        eprintln!("could not open browser automatically: {e}");
    }
}
