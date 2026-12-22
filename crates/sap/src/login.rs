// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

use super::*;
use axum::{
    http::{HeaderMap, StatusCode},
    response::Html,
    routing::get,
    Form, Router,
};
use url::Url;

pub(super) struct Target {
    sap: Sap,
    region: String,
    binding: String,
}
impl Target {
    pub fn new(sap: Sap, p: &Profil) -> Result<Self> {
        let region = p.werte.get("region").context("Region fehlt")?.to_owned();
        let binding = p.werte.get("binding").cloned().unwrap_or_default();
        ensure!(
            (2..=40).contains(&region.len())
                && region
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'),
            "Ungültige Region"
        );
        ensure!(
            binding.is_empty() || discovery::valid_guid(&binding),
            "Ungültige Service-Key-GUID"
        );
        Ok(Self {
            sap,
            region,
            binding,
        })
    }
    pub fn key(&self) -> String {
        format!("{}:{}:{}", self.sap.name(), self.region, self.binding)
    }
    pub async fn login(&self) -> Result<Session> {
        let client = http()?;
        let api = format!("https://api.cf.{}.hana.ondemand.com", self.region);
        let links = json(client.get(&api), "Cloud Foundry").await?;
        let login = origin(&links["links"]["login"]["href"])?;
        ensure!(
            login.starts_with("https://login.cf."),
            "Unerwartete SSO-Adresse"
        );
        let (cf, guid) = browser(&login, self, open::that, async |code: String| {
            let cf = json(
                client
                    .post(format!("{login}/oauth/token"))
                    .basic_auth("cf", Some(""))
                    .form(&[
                        ("grant_type", "password"),
                        ("passcode", code.trim()),
                        ("response_type", "token"),
                    ]),
                "SAP SSO",
            )
            .await?;
            let token = field(&cf, "access_token")?.to_owned();
            let options = if self.binding.is_empty() {
                discovery::choices(&client, &api, &token, self.sap).await?
            } else {
                Vec::new()
            };
            Ok((token, options))
        })
        .await?;
        let binding = json(
            client
                .get(format!(
                    "{api}/v3/service_credential_bindings/{guid}/details"
                ))
                .bearer_auth(cf),
            "Service Key",
        )
        .await?;
        service(&client, self.sap, &binding["credentials"]).await
    }
}

fn field<'a>(v: &'a Value, k: &str) -> Result<&'a str> {
    v[k].as_str()
        .filter(|s| !s.is_empty())
        .context("SAP-Antwort unvollständig. Serviceplan und Key-Typ prüfen.")
}
fn origin(v: &Value) -> Result<String> {
    let u = Url::parse(v.as_str().context("SAP-Endpunkt fehlt")?)?;
    ensure!(
        u.scheme() == "https"
            && u.domain()
                .is_some_and(|d| d.ends_with(".hana.ondemand.com")
                    || d.ends_with(".integrationsuite.cloud.sap"))
            && u.port().is_none()
            && u.username().is_empty()
            && u.password().is_none(),
        "Unbekannter SAP-Endpunkt"
    );
    Ok(u.origin().ascii_serialization())
}
async fn service(client: &Client, sap: Sap, key: &Value) -> Result<Session> {
    let (creds, api, auth) = match sap {
        Sap::Btp => (key, origin(&key["uri"])?, origin(&key["url"])?),
        Sap::Cpi => {
            let o = &key["oauth"];
            (o, origin(&o["url"])?, origin(&o["tokenurl"])?)
        }
    };
    ensure!(
        Url::parse(&auth)?.domain().is_some_and(
            |host| host.contains(".authentication.") && host.ends_with(".hana.ondemand.com")
        ),
        "Unerwartete XSUAA-Adresse"
    );
    let expires = now()?;
    let token = json(
        client
            .post(format!("{auth}/oauth/token"))
            .basic_auth(
                field(creds, "clientid")?,
                Some(field(creds, "clientsecret")?),
            )
            .form(&[("grant_type", "client_credentials")]),
        "Service-Anmeldung",
    )
    .await?;
    Ok(Session {
        api,
        token: field(&token, "access_token")?.into(),
        expires: expires
            + token["expires_in"]
                .as_u64()
                .context("Token-Laufzeit fehlt")?
                .min(86400),
    })
}

#[derive(Deserialize)]
struct Code {
    code: Option<String>,
    choice: Option<usize>,
}
async fn browser(
    login: &str,
    target: &Target,
    open_page: impl FnOnce(String) -> std::io::Result<()>,
    discover: impl AsyncFnOnce(String) -> Result<(String, Vec<discovery::Choice>)>,
) -> Result<(String, String)> {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let host = listener.local_addr()?.to_string();
    let path = format!("/{:032x}", rand::random::<u128>());
    let address = format!("http://{host}{path}");
    let html = format!(
        r#"<!doctype html><html lang="de"><meta charset="utf-8"><title>Quiver – SAP</title>
 <h1>Quiver · {}</h1><p>Region {} · {}</p>
 <p><a href="{login}/passcode" target="_blank" rel="noopener noreferrer">Bei SAP anmelden und Einmalcode holen</a></p>
 <form method="post" autocomplete="off"><label>Einmalcode <input name="code" type="password" required></label>
 <button>An Quiver übergeben</button></form><p>Kein SAP-Passwort eingeben.</p></html>"#,
        target.sap.titel(),
        target.region,
        if target.binding.is_empty() {
            "Auswahl nach Anmeldung"
        } else {
            &target.binding
        }
    );
    let (tx, mut rx) =
        tokio::sync::mpsc::channel::<(Code, tokio::sync::oneshot::Sender<String>)>(1);
    let app = Router::new()
        .route(
            &path,
            get(move || async move { Html(html) }).post(
                move |h: HeaderMap, Form(data): Form<Code>| async move {
                    if h.get("host").and_then(|v| v.to_str().ok()) != Some(host.as_str())
                        || h.get("origin").and_then(|v| v.to_str().ok())
                            != Some(format!("http://{host}").as_str())
                    {
                        return StatusCode::FORBIDDEN.into_response();
                    }
                    let (reply, wait) = tokio::sync::oneshot::channel();
                    if tx.try_send((data, reply)).is_err() {
                        return StatusCode::CONFLICT.into_response();
                    }
                    Html(wait.await.unwrap_or_else(|_| {
                        "Anmeldung fehlgeschlagen. Bitte Quiver prüfen.".into()
                    }))
                    .into_response()
                },
            ),
        )
        .layer(axum::middleware::map_response(
            |mut response: axum::response::Response| async move {
                for (k, v) in [
                    ("cache-control", "no-store"),
                    ("referrer-policy", "no-referrer"),
                    (
                        "content-security-policy",
                        "default-src 'none'; form-action 'self'; frame-ancestors 'none'",
                    ),
                ] {
                    response
                        .headers_mut()
                        .insert(k, axum::http::HeaderValue::from_static(v));
                }
                response
            },
        ))
        .layer(axum::extract::DefaultBodyLimit::max(2048));
    use axum::response::IntoResponse;
    open_page(address).map_err(|_| anyhow::anyhow!("Browser konnte nicht geöffnet werden"))?;
    let (stop, done) = tokio::sync::oneshot::channel();
    let task = tokio::spawn(async move {
        axum::serve(listener, app)
            .with_graceful_shutdown(async {
                let _ = done.await;
            })
            .await
    });
    let flow = async {
        let (data, reply) = rx.recv().await.context("Anmeldung abgebrochen")?;
        let code = data
            .code
            .filter(|v| !v.trim().is_empty())
            .context("Einmalcode fehlt")?;
        let (token, options) = discover(code).await?;
        let (guid, reply) = if target.binding.is_empty() {
            let mut page = String::from(
                r#"<!doctype html>
<html lang="de"><meta charset="utf-8"><title>SAP-Zugang wählen</title>
<h1>SAP-Zugang wählen</h1><form method="post">
<label>Subaccount (CF-Organisation) / Space / Instanz / Service Key<br>
<select required name="choice"><option disabled selected value="">Bitte auswählen</option>"#,
            );
            for (index, item) in options.iter().enumerate() {
                let label = item
                    .label
                    .replace('&', "&amp;")
                    .replace('<', "&lt;")
                    .replace('>', "&gt;");
                page.push_str(&format!(r#"<option value="{index}">{label}</option>"#));
            }
            page.push_str(
                "</select></label><button>Mit diesem Schlüssel verbinden</button></form></html>",
            );
            reply
                .send(page)
                .map_err(|_| anyhow::anyhow!("Browser geschlossen"))?;
            let (selected, reply) = rx.recv().await.context("Auswahl abgebrochen")?;
            let item = selected
                .choice
                .and_then(|idx| options.get(idx))
                .context("Ungültige Auswahl")?;
            (item.guid.clone(), reply)
        } else {
            (target.binding.clone(), reply)
        };
        let _ = reply.send(
            "<meta charset=utf-8>Auswahl übernommen. Ergebnis im Quiver-Fenster prüfen.".into(),
        );
        Ok((token, guid))
    };
    let result = tokio::time::timeout(Duration::from_secs(240), flow).await;
    drop(rx);
    let _ = stop.send(());
    let _ = tokio::time::timeout(Duration::from_secs(1), task).await;
    result.context("Zeit für SAP-Anmeldung abgelaufen")?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn check_addresses() {
        for invalid in [
            "http://login.cf.eu10.hana.ondemand.com",
            "https://hana.ondemand.com.example.org",
            "https://127.0.0.1",
            "https://user@a.hana.ondemand.com",
        ] {
            assert!(origin(&Value::from(invalid)).is_err());
        }
        assert_eq!(
            origin(&Value::from(
                "https://a.authentication.eu10.hana.ondemand.com/oauth/token"
            ))
            .unwrap(),
            "https://a.authentication.eu10.hana.ondemand.com"
        );
    }
    #[tokio::test]
    async fn browser_accepts_only_local_form() {
        let target = Target {
            sap: Sap::Btp,
            region: "eu10".into(),
            binding: String::new(),
        };
        let (tx, rx) = tokio::sync::oneshot::channel();
        let login = browser(
            "https://example.invalid",
            &target,
            move |url| {
                tx.send(url).unwrap();
                Ok(())
            },
            async |code| {
                Ok((
                    code,
                    vec![
                        discovery::Choice {
                            guid: "first".into(),
                            label: "Org / <name>".into(),
                        },
                        discovery::Choice {
                            guid: "second".into(),
                            label: "Second".into(),
                        },
                    ],
                ))
            },
        );
        let user = async {
            let url: String = rx.await.unwrap();
            let client = http().unwrap();
            let page = client.get(&url).send().await.unwrap().text().await.unwrap();
            assert!(page.contains("https://example.invalid/passcode"));
            let post = || client.post(&url).form(&[("code", "dummy")]);
            assert_eq!(
                post()
                    .header("Origin", "https://example.invalid")
                    .send()
                    .await
                    .unwrap()
                    .status(),
                403
            );
            let local = Url::parse(&url).unwrap().origin().ascii_serialization();
            let html = post()
                .header("Origin", &local)
                .send()
                .await
                .unwrap()
                .text()
                .await
                .unwrap();
            assert!(html.contains("Org / &lt;name&gt;") && !html.contains("dummy"));
            assert!(client
                .post(&url)
                .header("Origin", local)
                .form(&[("choice", "1")])
                .send()
                .await
                .unwrap()
                .status()
                .is_success());
        };
        let (result, ()) = tokio::join!(login, user);
        assert!(result.unwrap() == ("dummy".into(), "second".into()));
    }
}
