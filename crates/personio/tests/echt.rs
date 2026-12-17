// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Gegen den echten Personio-Dienst – nur die Metadaten, ohne Anmeldung.
//! Läuft nur, wenn er ausdrücklich aufgerufen wird:
//! `cargo test -p quiver-personio --test echt -- --ignored`.

use quiver_personio::metadaten;
use url::Url;

#[tokio::test]
#[ignore = "spricht mit app.personio.com (nur bei Bedarf)"]
async fn die_echten_metadaten_nennen_audience_und_token_endpunkt() {
    let http = reqwest::Client::new();
    let mcp = Url::parse("https://app.personio.com/mcp").unwrap();
    let metadaten = metadaten::holen(&http, &mcp).await.expect("Metadaten");
    assert_eq!(
        metadaten.token_endpoint.as_str(),
        "https://login.personio.com/oauth/token"
    );
    assert_eq!(
        metadaten.authorization_endpoint.as_str(),
        "https://login.personio.com/authorize?audience=https://app.personio.com/mcp"
    );
    assert!(metadaten.scopes.iter().any(|scope| scope == "mcp:access"));
}
