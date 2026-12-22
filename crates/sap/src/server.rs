// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

use super::*;
use kern::mcp;
use rmcp::{model::*, service::RequestContext, ErrorData, RoleServer, ServerHandler};
use serde_json::json;
use url::Url;

pub struct Server(pub Sap, pub Zugang);
const DEST: &str = "/destination-configuration/v1/subaccountDestinations";
const PACK: &str = "/api/v1/IntegrationPackages";

#[derive(Clone, Copy, PartialEq)]
enum Action {
    Destinations,
    Create,
    Packages,
    Flows,
    Parameters,
    Set,
}
use Action::*;
impl Action {
    fn tool(self) -> Tool {
        let (name, description, args): (&str, &str, &[&str]) = match self {
            Destinations => (
                "btp_destinations",
                "Subaccount-Destinations ohne URLs oder Zugangsdaten lesen.",
                &[],
            ),
            Create => (
                "btp_create_destination",
                "HTTP-Destination ohne Authentifizierung anlegen. Keine Geheimnisse.",
                &["name","url","proxy"],
            ),
            Packages => (
                "cpi_packages",
                "Integrationspakete lesen.",
                &[],
            ),
            Flows => (
                "cpi_flows",
                "iFlows eines Pakets lesen.",
                &["package"],
            ),
            Parameters => (
                "cpi_parameters",
                "Externalisierte Parameter eines iFlows ohne Werte lesen. version z. B. active.",
                &["flow","version"],
            ),
            Set => (
                "cpi_set_parameter",
                "Freigegebenen String-Parameter ändern, ohne Deployment. Keine Geheimnisse übergeben.",
                &["flow","version","parameter","value"],
            ),
 };
        let read = !matches!(self, Create | Set);
        let props = args
            .iter()
            .map(|k| {
                (
                    k.to_string(),
                    if *k == "proxy" {
                        json!({"type":"string","enum":["Internet","OnPremise"]})
                    } else {
                        json!({"type":"string"})
                    },
                )
            })
            .collect::<JsonObject>();
        let schema = json!({
        "type":"object","properties":props,"required":args,"additionalProperties":false
        });
        Tool::new(
            name,
            description,
            serde_json::from_value::<JsonObject>(schema).unwrap(),
        )
        .annotate(ToolAnnotations::from_raw(
            None,
            Some(read),
            Some(!read),
            None,
            Some(true),
        ))
    }
    async fn run(self, s: &Session, a: Value, p: &Profil) -> Result<String> {
        let client = http()?;
        let arg = |k: &str| a[k].as_str().context("Textargument fehlt");
        let id = |k: &str| -> Result<&str> {
            let v = arg(k)?;
            ensure!(
                !v.is_empty()
                    && v.len() <= 255
                    && v.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b)),
                "Ungültige Kennung"
            );
            Ok(v)
        };
        let flow = || -> Result<String> {
            Ok(format!(
                "/api/v1/IntegrationDesigntimeArtifacts(Id='{}',Version='{}')",
                id("flow")?,
                id("version")?
            ))
        };
        let get = |path: &str| {
            client
                .get(format!("{}{path}", s.api))
                .bearer_auth(&s.token)
                .header("Accept", "application/json")
        };
        let (path, fields): (_, &[&str]) = match self {
            Destinations => (
                DEST.to_owned(),
                &["Name", "Type", "ProxyType", "Authentication"],
            ),
            Packages => (PACK.to_owned(), &["Id", "Name", "Version"]),
            Flows => (
                format!(
                    "{PACK}('{}')/IntegrationDesigntimeArtifacts",
                    id("package")?
                ),
                &["Id", "Name", "Version"],
            ),
            Parameters => (
                format!("{}/Configurations", flow()?),
                &["ParameterKey", "DataType"],
            ),
            Create => {
                let proxy = arg("proxy")?;
                let url = Url::parse(arg("url")?)?;
                ensure!(
                    match proxy {
                        "Internet" => url.scheme() == "https",
                        "OnPremise" => matches!(url.scheme(), "http" | "https"),
                        _ => false,
                    } && url.host().is_some()
                        && url.username().is_empty()
                        && url.password().is_none()
                        && url.query().is_none()
                        && url.fragment().is_none(),
                    "Ungültiger Proxy oder Ziel-URL mit unzulässigen Bestandteilen"
                );
                let data = json!({
                    "Name":id("name")?, "Type":"HTTP", "Authentication":"NoAuthentication",
                    "ProxyType":proxy, "URL":url.as_str()
                });
                send(
                    client
                        .post(format!("{}{DEST}", s.api))
                        .bearer_auth(&s.token)
                        .json(&data),
                    "Destination anlegen",
                )
                .await?;
                return Ok("Destination angelegt.".into());
            }
            Set => {
                let parameter = id("parameter")?;
                let pair = format!("{}/{parameter}", id("flow")?);
                ensure!(
                    p.werte
                        .get("parameters")
                        .is_some_and(|s| s.split(',').any(|entry| entry.trim() == pair)),
                    "Parameter in Quiver nicht freigegeben."
                );
                let path = flow()?;
                let data = json!({"ParameterValue":arg("value")?,"DataType":"xsd:string"});
                let res = send(
                    get(&format!("{path}/Configurations")).header("X-CSRF-Token", "Fetch"),
                    "CSRF",
                )
                .await?;
                let csrf = res
                    .headers()
                    .get("x-csrf-token")
                    .context("CSRF-Token fehlt")?
                    .clone();
                let cookies = res
                    .headers()
                    .get_all("set-cookie")
                    .iter()
                    .filter_map(|h| h.to_str().ok()?.split(';').next())
                    .collect::<Vec<_>>()
                    .join("; ");
                let config: Value = res
                    .json()
                    .await
                    .map_err(|_| anyhow::anyhow!("Parameterliste unlesbar"))?;
                ensure!(
                    config["d"]["results"].as_array().is_some_and(|rows| rows
                        .iter()
                        .any(|row| row["ParameterKey"] == parameter
                            && row["DataType"] == "xsd:string")),
                    "Kein passender String-Parameter gefunden."
                );
                let mut put = client
                    .put(format!(
                        "{}{path}/$links/Configurations('{parameter}')",
                        s.api
                    ))
                    .bearer_auth(&s.token)
                    .header("X-CSRF-Token", csrf)
                    .json(&data);
                if !cookies.is_empty() {
                    put = put.header("Cookie", cookies);
                }
                send(put, "Parameter setzen").await?;
                return Ok("Parameter geändert. Kein Deployment ausgeführt.".into());
            }
        };
        let body = json(get(&path), "SAP lesen").await?;
        let rows = body
            .as_array()
            .or_else(|| body["d"]["results"].as_array())
            .context("SAP-Liste fehlt")?;
        let items: Vec<_> = rows
            .iter()
            .map(|r| {
                fields
                    .iter()
                    .filter_map(|k| Some((k.to_string(), Value::String(r[*k].as_str()?.into()))))
                    .collect::<JsonObject>()
            })
            .collect();
        Ok(json!({"items":items,"hasMore":body["d"]["__next"].is_string()}).to_string())
    }
}
fn actions(sap: Sap) -> &'static [Action] {
    match sap {
        Sap::Btp => &[Destinations, Create],
        Sap::Cpi => &[Packages, Flows, Parameters, Set],
    }
}
pub async fn probe(sap: Sap, s: &Session) -> Result<()> {
    actions(sap)[0].run(s, Value::Null, &Profil::leer()).await?;
    Ok(())
}
impl Server {
    pub fn werkzeuge(&self) -> Vec<Tool> {
        std::iter::once(mcp::profile_tool(&self.1))
            .chain(actions(self.0).iter().map(|a| a.tool()))
            .collect()
    }
    pub async fn aufrufen(
        &self,
        name: &str,
        args: Option<JsonObject>,
    ) -> Result<CallToolResult, ErrorData> {
        Ok(self
            .call(name, Value::Object(args.unwrap_or_default()))
            .await
            .unwrap_or_else(|e| kern::antwort(e.to_string())))
    }
    async fn call(&self, name: &str, args: Value) -> Result<CallToolResult> {
        if name == mcp::profile_tool_name(&self.1) {
            return mcp::profile_antwort(&self.1).map_err(|_| anyhow::anyhow!("Profil fehlt"));
        }
        let action = actions(self.0)
            .iter()
            .find(|a| a.tool().name == name)
            .context("Unbekanntes SAP-Werkzeug")?;
        if let Err(msg) = kern::schreibschutz(
            &self.werkzeuge(),
            name,
            true,
            kern::schalter_aus(self.1.wert(kern::FELD_SCHREIBEN)),
            self.0.titel(),
            kern::TITEL_SCHREIBEN,
        ) {
            return Ok(msg);
        }
        let p = self.1.profil()?;
        Ok(kern::antwort(
            action.run(&self.0.session(&p)?, args, &p).await?,
        ))
    }
}
impl ServerHandler for Server {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(mcp::server_info(&self.1))
            .with_instructions(self.0.beschreibung())
    }
    async fn list_tools(
        &self,
        _: Option<PaginatedRequestParams>,
        _: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult::with_all_items(self.werkzeuge()))
    }
    async fn call_tool(
        &self,
        r: CallToolRequestParams,
        _: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        self.aufrufen(&r.name, r.arguments).await.map(Into::into)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        http::HeaderMap,
        routing::{get, put},
        Json, Router,
    };
    async fn mock(app: Router) -> Session {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let api = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        Session {
            api,
            token: rand::random::<u64>().to_string(),
            expires: 0,
        }
    }
    #[tokio::test]
    async fn destinations() {
        let s = mock(
            Router::new().route(
                DEST,
                get(|| async {
                    Json(json!([{"Name":"ERP","Password":"private","URL":"private"}]))
                })
                .post(|Json(v): Json<Value>| async move {
                    assert_eq!(v["Authentication"], "NoAuthentication");
                    assert_eq!(v["ProxyType"], "OnPremise");
                    assert_eq!(v["Name"], "ERP");
                }),
            ),
        )
        .await;
        let p = Profil::leer();
        let out = Destinations.run(&s, Value::Null, &p).await.unwrap();
        assert!(out.contains("ERP") && !out.contains("private"));
        let mut args =
            json!({"name":"ERP","proxy":"OnPremise","url":"http://virtual.example:8080"});
        Create.run(&s, args.clone(), &p).await.unwrap();
        args["proxy"] = json!("Internet");
        assert!(Create.run(&s, args, &p).await.is_err());
    }
    #[tokio::test]
    async fn parameter_scope_csrf_and_privacy() {
        let base = "/api/v1/IntegrationDesigntimeArtifacts(Id='Demo',Version='active')";
        let app=Router::new().route(&format!("{base}/Configurations"),get(||async{
 ([("x-csrf-token","test"),("set-cookie","session=test; Secure")],Json(json!({"d":{"results":[{"ParameterKey":"Host","DataType":"xsd:string","ParameterValue":"private"}]}})))
 })).route(&format!("{base}/$links/Configurations('Host')"),put(|h:HeaderMap,Json(v):Json<Value>|async move{
 assert!(h["cookie"]=="session=test" && h["x-csrf-token"]=="test");
 assert_eq!(v,json!({"ParameterValue":"local","DataType":"xsd:string"}));
 }));
        let s = mock(app).await;
        let mut p = Profil::leer();
        let mut args = json!({"flow":"Demo","version":"active","parameter":"Host","value":"local"});
        let out = Parameters.run(&s, args.clone(), &p).await.unwrap();
        assert!(out.contains("Host") && !out.contains("private"));
        assert!(Set.run(&s, args.clone(), &p).await.is_err());
        p.werte.insert("parameters".into(), "Demo/Host".into());
        Set.run(&s, args.clone(), &p).await.unwrap();
        args["version"] = json!("a')/bad");
        assert!(Set.run(&s, args, &p).await.is_err());
    }
    #[tokio::test]
    async fn default_read_only() {
        for sap in [Sap::Btp, Sap::Cpi] {
            let server = Server(sap, Zugang::mit_umgebung(&sap, |_| None));
            let tool = actions(sap).last().unwrap().tool();
            let msg = server.call(&tool.name, Value::Null).await.unwrap();
            assert!(serde_json::to_string(&msg)
                .unwrap()
                .contains(kern::TITEL_SCHREIBEN));
        }
    }
}
