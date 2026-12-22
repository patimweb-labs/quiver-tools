# SAP BTP and SAP Integration Suite

Enable **SAP BTP – Destinations** and **SAP Integration Suite – Cloud Integration**
independently in Quiver. Each entry targets one SAP Cloud Foundry service key.

## Before signing in

Use an existing service instance with a dedicated client-secret key. Your CF
user must be able to read that key. API calls run as its **technical client**.
Give it only the permissions needed, including read access for the connection test.

| Entry | Service | Test |
| --- | --- | --- |
| BTP | [Destination service](https://help.sap.com/docs/connectivity/sap-btp-connectivity-cf/consuming-destination-service) | List subaccount destinations |
| CPI | [Process Integration Runtime, plan api](https://help.sap.com/docs/integration-suite/sap-integration-suite/oauth-with-client-credentials-grant-for-api-clients) | List integration packages |

1. Enter the complete region from the API host, including any suffix.
   For `api.cf.eu10-004.hana.ondemand.com` enter `eu10-004`.
2. Leave **Service-Key-GUID** empty to choose a key after sign-in.
   An existing GUID pins a key and skips discovery.
3. Click **Anmelden** and open [SAP SSO](https://help.sap.com/docs/btp/sap-business-technology-platform/log-on-with-browser-to-cloud-foundry-cli-and-service-dashboards).
   Copy the one-time passcode back into the local Quiver page. Never send codes or keys in chat.
4. Choose the combination of Cloud Foundry organization, space, service instance
   and key. The organization identifies the subaccount and may differ from
   its cockpit display name. Only keys visible in this region are listed.
   Confirm within four minutes of starting sign-in. Only the chosen key is read.
5. Check **Verbindung testen**. Repeat sign-in after the API token expires.
   Each successful selection replaces the previous selection for this tool and region.
   Review write permissions before switching targets. **Abmelden** removes the
   local session. Sign out before changing the GUID or region.

## MCP operations

| Tool | Inputs and effect |
| --- | --- |
| btp_destinations | Returns name, type, proxy and authentication method. |
| btp_create_destination | Creates a new NoAuthentication HTTP destination from name, url and proxy. Internet requires HTTPS. OnPremise supports HTTP or HTTPS and uses the virtual host. |
| cpi_packages | Lists integration packages. |
| cpi_flows | Lists iFlows in a package by package ID. |
| cpi_parameters | Lists parameter keys and types by flow ID and version. Values stay private. |
| cpi_set_parameter | Updates one [externalized string parameter](https://help.sap.com/docs/integration-suite/sap-integration-suite/integration-flow-example-requests) by flow, version, parameter and value. No deployment. |

Enable **Schreiben erlauben** for changes. For CPI also enter exact pairs such
as `Orders/BatchSize,Invoices/Interval` in **Änderbare iFlow-Parameter**.
Only allow non-sensitive settings. Never send secrets in tool arguments.
Identifiers accept ASCII letters, digits, dot, underscore and hyphen.
Lists show the first page and signal OData continuation with `hasMore`.
There is no general HTTP tool, credential editing, deployment or deletion.
Only standard SAP CF endpoints under hana.ondemand.com and Integration Suite
hosts under integrationsuite.cloud.sap are supported. Certificate keys are unsupported.
