// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Cloud Foundry v3. List only metadata. Fetch key details after explicit selection.
use super::*;
use std::collections::HashMap;

pub struct Choice {
    pub guid: String,
    pub label: String,
}

pub fn valid_guid(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(i, b)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        })
}

async fn pages(
    client: &Client,
    api: &str,
    token: &str,
    resource: &str,
    filters: &[(&str, &str)],
) -> Result<Vec<Value>> {
    let mut values = Vec::new();
    for page in 1..=100 {
        let result = json(
            client
                .get(format!("{api}/v3/{resource}"))
                .bearer_auth(token)
                .query(filters)
                .query(&[("page", page), ("per_page", 500)]),
            "Cloud-Foundry-Auswahl",
        )
        .await?;
        ensure!(
            result["resources"].is_array(),
            "Cloud Foundry liefert keine Liste."
        );
        let last = result["pagination"]["next"].is_null();
        values.push(result);
        // Do not follow server-provided URLs with a bearer token.
        if last {
            return Ok(values);
        }
    }
    anyhow::bail!("Zu viele Einträge. Bitte die Service-Key-GUID in Quiver angeben.")
}
fn rows(pages: &[Value]) -> impl Iterator<Item = &Value> {
    pages
        .iter()
        .flat_map(|p| p["resources"].as_array().into_iter().flatten())
}
pub async fn choices(client: &Client, api: &str, token: &str, sap: Sap) -> Result<Vec<Choice>> {
    let mut filters = vec![("type", "key"), ("include", "service_instance")];
    match sap {
        Sap::Btp => filters.push(("service_offering_names", "destination")),
        Sap::Cpi => filters.extend([
            ("service_offering_names", "it-rt"),
            ("service_plan_names", "api"),
        ]),
    }
    let keys = pages(client, api, token, "service_credential_bindings", &filters).await?;
    ensure!(
        rows(&keys).next().is_some(),
        "Keine passenden Service Keys in der Region sichtbar."
    );
    let spaces = pages(client, api, token, "spaces", &[]).await?;
    let orgs = pages(client, api, token, "organizations", &[]).await?;
    let org_names: HashMap<_, _> = rows(&orgs)
        .filter_map(|r| Some((r["guid"].as_str()?, r["name"].as_str()?)))
        .collect();
    let space_names: HashMap<_, _> = rows(&spaces)
        .filter_map(|r| {
            let org = org_names.get(
                r.pointer("/relationships/organization/data/guid")?
                    .as_str()?,
            )?;
            Some((
                r["guid"].as_str()?,
                format!("{org} / {}", r["name"].as_str()?),
            ))
        })
        .collect();
    let mut out = Vec::new();
    for page in &keys {
        let instances: HashMap<_, _> = page["included"]["service_instances"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|r| {
                let space =
                    space_names.get(r.pointer("/relationships/space/data/guid")?.as_str()?)?;
                Some((
                    r["guid"].as_str()?,
                    format!("{space} / {}", r["name"].as_str()?),
                ))
            })
            .collect();
        for key in page["resources"].as_array().into_iter().flatten() {
            if key["type"] != "key" {
                continue;
            }
            let Some(instance) = key
                .pointer("/relationships/service_instance/data/guid")
                .and_then(Value::as_str)
                .and_then(|id| instances.get(id))
            else {
                continue;
            };
            let Some(guid) = key["guid"].as_str().filter(|s| valid_guid(s)) else {
                continue;
            };
            if let Some(name) = key["name"].as_str() {
                out.push(Choice {
                    guid: guid.into(),
                    label: format!("{instance} / {name}"),
                });
            }
        }
    }
    ensure!(
        !out.is_empty(),
        "Keine zuordenbaren Schlüssel. Rechte für Organisation und Space prüfen."
    );
    out.sort_by(|a, b| a.label.cmp(&b.label));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{extract::Query, routing::get, Json, Router};
    use serde_json::json;
    #[tokio::test]
    async fn discovery_only_lists_matching_keys_and_resolves_parents() {
        let app=Router::new()
 .route("/v3/service_credential_bindings",get(|Query(q):Query<HashMap<String,String>>| async move {
 assert_eq!(q["type"],"key");
 assert_eq!(q["include"],"service_instance");
 match q["service_offering_names"].as_str(){
 "it-rt"=>assert_eq!(q["service_plan_names"],"api"),
 "destination"=>assert!(!q.contains_key("service_plan_names")),
 _=>panic!("unexpected service")
 }
 Json(json!({
 "resources":[{"name":"K","type":"key","guid":"00000000-0000-0000-0000-000000000001",
 "relationships":{"service_instance":{"data":{"guid":"i"}}}}],
 "included":{"service_instances":[{"guid":"i","name":"I","relationships":{"space":{"data":{"guid":"s"}}}}]}
 }))
 }))
 .route("/v3/spaces",get(||async{Json(json!({"resources":[{"name":"S","guid":"s","relationships":{"organization":{"data":{"guid":"o"}}}}]}))}))
 .route("/v3/organizations",get(|Query(q):Query<HashMap<String,String>>|async move{
 if q["page"]=="1"{Json(json!({"resources":[],"pagination":{"next":{"href":"https://invalid.example/"}}}))}
 else{Json(json!({"resources":[{"name":"O","guid":"o"}]}))}
 }));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let api = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        for sap in [Sap::Btp, Sap::Cpi] {
            let result = choices(
                &http().unwrap(),
                &api,
                &rand::random::<u64>().to_string(),
                sap,
            )
            .await
            .unwrap();
            assert_eq!(result.len(), 1);
            assert_eq!(result[0].label, "O / S / I / K");
        }
    }
    #[test]
    fn region_alone_is_sufficient_and_existing_bindings_remain_pinned() {
        let mut p = Profil::leer();
        p.werte.insert("region".into(), "eu10-004".into());
        assert_eq!(
            login::Target::new(Sap::Btp, &p).unwrap().key(),
            "btp:eu10-004:"
        );
        let id = "00000000-0000-0000-0000-000000000001";
        p.werte.insert("binding".into(), id.into());
        assert_eq!(
            login::Target::new(Sap::Btp, &p).unwrap().key(),
            format!("btp:eu10-004:{id}")
        );
        p.werte.insert("binding".into(), "../wrong".into());
        assert!(login::Target::new(Sap::Btp, &p).is_err());
    }
}
