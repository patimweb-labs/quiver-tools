// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Angemeldet bleiben: Authorization Code + PKCE im Browser, Rückleitung an den
//! Loopback, Refresh-Token im Tresor.
//!
//! Personio meldet sich wie ein öffentlicher OAuth-Client an (kein Secret,
//! `token_endpoint_auth_method = none`). Die `client_id` trägt der User im
//! quiver-Fenster ein – Personio unterstützt weder Dynamic Client Registration
//! (DCR) noch eine eigene Registrierung je Organisation. Die erlaubten
//! Rückleitungen sind fest vorgegeben ([`UMLEITUNGEN`]).
//!
//! - **Access-Token** nur im Arbeitsspeicher, **Refresh-Token** im Tresor dieses
//!   Programms; ein rotiertes Refresh-Token wird sofort gesichert.
//! - **Hintergrund-Erneuerung** bei 80 % der Laufzeit, damit die Anmeldung
//!   nicht aus Untätigkeit verfällt.
//! - **Kein Browser aus einem Werkzeugaufruf** ([`Anmeldung::ohne_browser`]).
//!
//! Kein Wert von hier erscheint in einer Meldung: weder Code noch Token.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use m365_anmeldung::{AnmeldeFehler, Anmeldung as AnmeldeFassade, Browser, Token, Tresor};
use quiver_tools_kern::{net, Profil};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::time::Instant;
use url::Url;

use crate::metadaten::{self, Metadaten};
use crate::oauth::{self, OauthFehler, TokenAntwort};
use crate::pkce::{self, Pkce};
use crate::werkzeug::FELD_CLIENT_ID;

/// Präfix aller Umgebungsvariablen dieses Werkzeugs.
pub const PRAEFIX: &str = "PERSONIO";
/// Der Programmname: Ordner des eigenen Tresors (ohne quiver).
pub const PROGRAMM: &str = "quiver-personio";
/// Der offizielle Personio-MCP – dieselbe Adresse für jede Organisation.
pub const STANDARD_MCP: &str = "https://app.personio.com/mcp";

/// So lange wartet `quiver-personio anmelden` auf die Rückleitung.
pub const ANMELDEN_WARTEN: Duration = Duration::from_secs(300);
/// So lange darf der Browser höchstens brauchen.
pub const LAUSCHER_HOECHSTENS: Duration = Duration::from_secs(300);
/// Wartezeit eines Werkzeugaufrufs (der Browser ist dort zu).
pub const AUFRUF_WARTEN: Duration = Duration::from_secs(45);
/// Takt der Hintergrund-Erneuerung.
pub const TAKT: Duration = Duration::from_secs(60);

/// Der Satz, den jedes Werkzeug sagt, wenn keine Anmeldung möglich ist.
pub const HINWEIS_ANMELDUNG: &str =
    "Personio-Anmeldung nötig – bitte im quiver-Fenster unter Tools → Personio auf „Anmelden“ \
     klicken.";

/// Die Rückleitungen, die Personio für den manuellen Client zulässt
/// (`http://localhost:5000/callback`, `…/oauth/callback` und
/// `http://127.0.0.1:33418` bzw. `http://localhost:33418`).
///
/// Die erste, die sich binden lässt, wird genommen. Der Port ist fest, weil
/// Personio die Rückleitung genau prüft.
pub const UMLEITUNGEN: [&str; 4] = [
    "http://localhost:5000/callback",
    "http://localhost:5000/oauth/callback",
    "http://127.0.0.1:33418",
    "http://localhost:33418",
];

/// Wer sich anmeldet und wo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ziel {
    /// Die MCP-Adresse (`PERSONIO_URL`, Standard [`STANDARD_MCP`]).
    pub mcp: String,
    /// Die OAuth-Client-ID aus Personio (kein Geheimnis, kein Secret).
    pub client_id: String,
    /// Die Scopes (`PERSONIO_SCOPES`, sonst die Standardliste).
    pub scopes: Vec<String>,
    /// Die erlaubten Rückleitungen (`PERSONIO_REDIRECT_URIS`, sonst [`UMLEITUNGEN`]).
    pub umleitungen: Vec<String>,
    /// Wie lange ein Werkzeugaufruf auf die Anmeldung wartet.
    pub warten: Duration,
    /// Wie lange der Lauscher höchstens offen bleibt.
    pub lauscher_hoechstens: Duration,
    /// Takt der Hintergrund-Erneuerung.
    pub takt: Duration,
}

impl Ziel {
    /// Aus dem Zugang; Adresse und Listen kommen aus der Umgebung oder dem Standard.
    pub fn aus_profil(profil: &Profil) -> Result<Ziel, String> {
        Ziel::mit_umgebung(profil, |name| std::env::var(name).ok())
    }

    /// Die reine Regel hinter [`Ziel::aus_profil`].
    pub fn mit_umgebung(
        profil: &Profil,
        lesen: impl Fn(&str) -> Option<String>,
    ) -> Result<Ziel, String> {
        let feld = |name: &str| {
            profil
                .werte
                .get(name)
                .map(|wert| wert.trim().to_string())
                .filter(|wert| !wert.is_empty())
        };
        let wert = |name: &str| {
            lesen(name)
                .map(|roh| roh.trim().to_string())
                .filter(|wert| !wert.is_empty())
        };

        let mcp = wert("PERSONIO_URL").unwrap_or_else(|| STANDARD_MCP.to_string());
        // Dorthin geht das Token: https, oder die Attrappe auf dem Loopback.
        net::adresse_erlaubt(&mcp, false).map_err(|fehler| fehler.to_string())?;

        let client_id = feld(FELD_CLIENT_ID).ok_or_else(|| {
            format!(
                "Für Personio fehlt die OAuth-Client-ID ({PRAEFIX}_{}). Sie steht in Personio \
                 unter Persönliche Einstellungen → Personio MCP → Andere Clients.",
                FELD_CLIENT_ID.to_uppercase()
            )
        })?;

        let scopes = match wert("PERSONIO_SCOPES") {
            Some(roh) => {
                let liste: Vec<String> = roh
                    .split([' ', ',', '\t', '\n'])
                    .map(str::trim)
                    .filter(|teil| !teil.is_empty())
                    .map(str::to_string)
                    .collect();
                if liste.is_empty() {
                    standard_scopes()
                } else {
                    liste
                }
            }
            None => standard_scopes(),
        };

        let umleitungen = match wert("PERSONIO_REDIRECT_URIS") {
            Some(roh) => {
                let liste: Vec<String> = roh
                    .split([' ', ',', '\t', '\n'])
                    .map(str::trim)
                    .filter(|teil| !teil.is_empty())
                    .map(str::to_string)
                    .collect();
                if liste.is_empty() {
                    standard_umleitungen()
                } else {
                    liste
                }
            }
            None => standard_umleitungen(),
        };

        Ok(Ziel {
            mcp,
            client_id,
            scopes,
            umleitungen,
            warten: ANMELDEN_WARTEN,
            lauscher_hoechstens: LAUSCHER_HOECHSTENS,
            takt: TAKT,
        })
    }
}

fn standard_scopes() -> Vec<String> {
    metadaten::SCOPES
        .iter()
        .map(|scope| scope.to_string())
        .collect()
}

fn standard_umleitungen() -> Vec<String> {
    UMLEITUNGEN.iter().map(|uri| uri.to_string()).collect()
}

/// Ein Access-Token samt Ablauf – nur im Arbeitsspeicher. `Debug` schweigt.
#[derive(Clone)]
struct Paar {
    access: String,
    refresh: Option<String>,
    ablauf: Instant,
    laufzeit: Duration,
}

impl Paar {
    /// Ein Token gilt 60 s vor seinem Ablauf schon als abgelaufen (SPEC §2).
    const VORLAUF: Duration = Duration::from_secs(60);

    fn aus(antwort: TokenAntwort) -> Paar {
        Paar {
            access: antwort.access,
            refresh: antwort.refresh,
            ablauf: Instant::now() + antwort.gueltig,
            laufzeit: antwort.gueltig,
        }
    }

    fn gilt_noch(&self) -> bool {
        Self::gueltig_bis(self.ablauf, Instant::now())
    }

    /// Reine Regel, damit sie ohne Uhr prüfbar ist.
    fn gueltig_bis(ablauf: Instant, jetzt: Instant) -> bool {
        jetzt + Self::VORLAUF < ablauf
    }

    /// Bei 80 % der Laufzeit ist das Token fällig für die Erneuerung im
    /// Hintergrund.
    fn faellig_bis(ablauf: Instant, laufzeit: Duration, jetzt: Instant) -> bool {
        jetzt + laufzeit / 5 >= ablauf
    }
}

impl std::fmt::Debug for Paar {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Paar")
            .field("access", &"<geheim>")
            .field(
                "refresh",
                &if self.refresh.is_some() {
                    "<geheim>"
                } else {
                    "<keins>"
                },
            )
            .field("ablauf", &self.ablauf)
            .finish()
    }
}

/// Die Anmeldung an Personio. Klonbar: alle Klone teilen Speicher, Tresor und
/// den laufenden Vorgang.
#[derive(Clone)]
pub struct Anmeldung {
    inner: Arc<Inner>,
}

struct Inner {
    ziel: Ziel,
    http: reqwest::Client,
    tresor: Arc<dyn Tresor>,
    browser: Arc<dyn Browser>,
    /// Schlüssel des Refresh-Tokens im Tresor.
    schluessel: String,
    /// Gültiges Access-Token + Ablauf, nur im Arbeitsspeicher.
    zwischen: Mutex<Option<Paar>>,
    /// Der eine laufende Anmeldevorgang.
    vorgang: Mutex<Option<Vorgang>>,
    /// `true` = im MCP-Betrieb: nie einen Browser öffnen.
    browser_aus: AtomicBool,
    /// Die Metadaten (einmal holen, dann merken).
    metadaten: Mutex<Option<Metadaten>>,
}

/// Ein laufender oder gerade fertiger Browser-Vorgang. Beliebig viele Aufrufe
/// hängen an demselben Kanal, damit nur ein Browser aufgeht. Der Kanal trägt
/// nur Text (der Fehlertyp der Fassade ist nicht klonbar).
struct Vorgang {
    rx: tokio::sync::watch::Receiver<Option<Result<Paar, String>>>,
}

impl Anmeldung {
    /// Eine Anmeldung mit den gegebenen Diensten. Ohne Browser (Standard).
    pub fn neu(
        ziel: Ziel,
        tresor: Arc<dyn Tresor>,
        browser: Arc<dyn Browser>,
    ) -> anyhow::Result<Anmeldung> {
        // Kein Folgen von Weiterleitungen: das Token erreicht nur den
        // eingestellten Endpunkt. Feste Frist.
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(60))
            .user_agent(concat!("quiver-personio/", env!("CARGO_PKG_VERSION")))
            .build()?;
        let schluessel = ziel.mcp.clone();
        Ok(Anmeldung {
            inner: Arc::new(Inner {
                ziel,
                http,
                tresor,
                browser,
                schluessel,
                zwischen: Mutex::new(None),
                vorgang: Mutex::new(None),
                browser_aus: AtomicBool::new(true),
                metadaten: Mutex::new(None),
            }),
        })
    }

    /// Erlaubt den Browser-Ablauf (nur `anmelden`, also für einen Menschen, der
    /// im quiver-Fenster geklickt hat).
    pub fn mit_browser(self) -> Anmeldung {
        self.inner.browser_aus.store(false, Ordering::SeqCst);
        self
    }

    /// Schaltet den Browser-Ablauf ab (MCP-Betrieb): fehlt ein gültiges Token,
    /// antwortet die Anmeldung sofort mit [`AnmeldeFehler::NichtAngemeldet`].
    pub fn ohne_browser(self) -> Anmeldung {
        self.inner.browser_aus.store(true, Ordering::SeqCst);
        self
    }

    /// Die geprüfte MCP-Adresse.
    pub fn mcp_url(&self) -> Result<Url, String> {
        Url::parse(&self.inner.ziel.mcp).map_err(|fehler| fehler.to_string())
    }

    /// Gültiges Token aus dem Speicher, sonst `None`.
    fn aus_dem_speicher(&self) -> Option<String> {
        let fach = self
            .inner
            .zwischen
            .lock()
            .unwrap_or_else(|vergiftet| vergiftet.into_inner());
        match fach.as_ref() {
            Some(paar) if paar.gilt_noch() => Some(paar.access.clone()),
            _ => None,
        }
    }

    /// Das gespeicherte Refresh-Token (nie geloggt).
    fn refresh_token(&self) -> Option<String> {
        self.inner
            .tresor
            .lesen(&self.inner.schluessel)
            .ok()
            .flatten()
            .map(|wert| wert.trim().to_string())
            .filter(|wert| !wert.is_empty())
    }

    fn refresh_loeschen(&self) {
        if let Err(fehler) = self.inner.tresor.loeschen(&self.inner.schluessel) {
            tracing::warn!("Refresh-Token ließ sich nicht löschen: {fehler}");
        }
        // Der Schlüssel bleibt im Tresor-Ordner, nur der Eintrag geht.
    }

    /// Neues Refresh-Token sofort sichern (Rotation!), damit ein Absturz es
    /// nicht verliert. Das Access-Token bleibt im Arbeitsspeicher.
    fn uebernehmen(&self, antwort: TokenAntwort) -> Paar {
        let paar = Paar::aus(antwort);
        if let Some(refresh) = &paar.refresh {
            if let Err(fehler) = self.inner.tresor.schreiben(&self.inner.schluessel, refresh) {
                tracing::warn!("Refresh-Token ließ sich nicht sichern: {fehler}");
            }
        }
        {
            let mut fach = self
                .inner
                .zwischen
                .lock()
                .unwrap_or_else(|vergiftet| vergiftet.into_inner());
            *fach = Some(paar.clone());
        }
        paar
    }

    /// Die Metadaten von Personio-MCP und Anmeldedienst (einmal holen, dann merken).
    async fn metadaten(&self) -> Result<Metadaten, AnmeldeFehler> {
        if let Some(metadaten) = self
            .inner
            .metadaten
            .lock()
            .unwrap_or_else(|vergiftet| vergiftet.into_inner())
            .clone()
        {
            return Ok(metadaten);
        }
        let mcp = self
            .mcp_url()
            .map_err(|text| AnmeldeFehler::Sonstiges(anyhow::anyhow!(text)))?;
        let geholt = metadaten::holen(&self.inner.http, &mcp)
            .await
            .map_err(|fehler| sonstiges(fehler.to_string()))?;
        let mut fach = self
            .inner
            .metadaten
            .lock()
            .unwrap_or_else(|vergiftet| vergiftet.into_inner());
        *fach = Some(geholt.clone());
        Ok(geholt)
    }

    /// Refresh-Token gegen ein neues Paar tauschen (grant_type=refresh_token).
    async fn erneuern(&self, refresh: &str) -> Result<Paar, AnmeldeFehler> {
        tracing::info!("Token wird erneuert");
        let metadaten = self.metadaten().await?;
        let antwort = oauth::erneuern(
            &self.inner.http,
            &metadaten.token_endpoint,
            &self.inner.ziel.client_id,
            refresh,
        )
        .await
        .map_err(oauth_fehler)?;
        tracing::info!("Token erneuert");
        Ok(self.uebernehmen(antwort))
    }

    /// Aus dem Tresor erneuern und den Speicher füllen.
    async fn erneuern_aus_tresor(&self) -> Result<(), AnmeldeFehler> {
        let Some(refresh) = self.refresh_token() else {
            return Err(AnmeldeFehler::NichtAngemeldet);
        };
        self.erneuern(&refresh).await.map(|_| ())
    }

    /// Ein gültiges Token: aus dem Speicher, per Refresh-Token oder – wenn
    /// beides nicht geht und der Browser erlaubt ist – im Browser.
    async fn token_holen(&self) -> Result<Token, AnmeldeFehler> {
        if let Some(access) = self.aus_dem_speicher() {
            return Ok(Token::Bereit(access));
        }
        if self.refresh_token().is_some() {
            match self.erneuern_aus_tresor().await {
                Ok(()) => {
                    if let Some(access) = self.aus_dem_speicher() {
                        return Ok(Token::Bereit(access));
                    }
                }
                Err(fehler) if ist_invalid_grant(&fehler) => {
                    tracing::info!(
                        "Refresh-Token abgelehnt (invalid_grant) – neue Anmeldung nötig"
                    );
                    self.refresh_loeschen();
                }
                Err(fehler) => return Err(fehler),
            }
        }
        if self.inner.browser_aus.load(Ordering::SeqCst) {
            tracing::info!("Kein gültiges Token und kein Browser in diesem Betrieb");
            return Err(AnmeldeFehler::NichtAngemeldet);
        }
        self.browser_oder_warten().await
    }

    /// Anmelden oder auf den laufenden Vorgang warten (höchstens
    /// `Ziel::warten`). Danach läuft der Vorgang weiter; der nächste Aufruf
    /// erbt das Ergebnis.
    async fn browser_oder_warten(&self) -> Result<Token, AnmeldeFehler> {
        let mut rx = {
            let mut fach = self
                .inner
                .vorgang
                .lock()
                .unwrap_or_else(|vergiftet| vergiftet.into_inner());
            let fertig = fach
                .as_ref()
                .and_then(|vorgang| (*vorgang.rx.borrow()).clone());
            if let Some(ergebnis) = fertig {
                *fach = None;
                drop(fach);
                return ergebnis
                    .map(|paar| Token::Bereit(paar.access))
                    .map_err(sonstiges);
            }
            match fach.as_ref() {
                Some(vorgang) => vorgang.rx.clone(),
                None => {
                    let (senden, rx) =
                        tokio::sync::watch::channel::<Option<Result<Paar, String>>>(None);
                    *fach = Some(Vorgang { rx: rx.clone() });
                    let inner = Arc::clone(&self.inner);
                    tokio::spawn(async move {
                        let ergebnis = browser_ablauf(&inner).await;
                        let _ = senden.send(Some(ergebnis));
                    });
                    rx
                }
            }
        };

        let gewartet =
            tokio::time::timeout(self.inner.ziel.warten, rx.wait_for(|wert| wert.is_some())).await;
        let ergebnis = match gewartet {
            Ok(Ok(fach)) => {
                let ergebnis = (*fach).clone();
                drop(fach);
                match ergebnis {
                    Some(ergebnis) => ergebnis,
                    None => {
                        return Err(sonstiges(
                            "Anmeldevorgang ohne Ergebnis beendet".to_string(),
                        ))
                    }
                }
            }
            Ok(Err(_)) => {
                let mut fach = self
                    .inner
                    .vorgang
                    .lock()
                    .unwrap_or_else(|vergiftet| vergiftet.into_inner());
                *fach = None;
                return Err(sonstiges("Anmeldevorgang abgebrochen".to_string()));
            }
            Err(_) => return Ok(Token::WartetAufBrowser),
        };

        {
            let mut fach = self
                .inner
                .vorgang
                .lock()
                .unwrap_or_else(|vergiftet| vergiftet.into_inner());
            *fach = None;
        }
        ergebnis
            .map(|paar| Token::Bereit(paar.access))
            .map_err(sonstiges)
    }

    /// Erneuern, wenn das Access-Token bei 80 % seiner Laufzeit angekommen ist.
    pub async fn erneuern_wenn_noetig(&self) -> Result<bool, AnmeldeFehler> {
        let faellig = {
            let fach = self
                .inner
                .zwischen
                .lock()
                .unwrap_or_else(|vergiftet| vergiftet.into_inner());
            match fach.as_ref() {
                Some(paar) => Paar::faellig_bis(paar.ablauf, paar.laufzeit, Instant::now()),
                None => false,
            }
        };
        if !faellig {
            return Ok(false);
        }
        self.erneuern_aus_tresor().await?;
        Ok(true)
    }

    /// Die Hintergrund-Erneuerung starten: ein Takt, ein Versuch, kein Login.
    pub fn starte_hintergrund(self: &Arc<Self>) -> tokio::task::JoinHandle<()> {
        let inner = Arc::clone(self);
        let takt = inner.inner.ziel.takt;
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(takt).await;
                match inner.erneuern_wenn_noetig().await {
                    Ok(true) => tracing::info!("Access-Token im Hintergrund erneuert"),
                    Ok(false) => {}
                    Err(fehler) => {
                        tracing::debug!(%fehler, "Hintergrund-Erneuerung nicht möglich")
                    }
                }
            }
        })
    }
}

impl AnmeldeFassade for Anmeldung {
    async fn access_token(&self) -> Result<Token, AnmeldeFehler> {
        self.token_holen().await
    }

    /// Nach einem 401: nur den Speicher leeren, das Refresh-Token bleibt.
    fn verwerfen(&self) {
        let mut fach = self
            .inner
            .zwischen
            .lock()
            .unwrap_or_else(|vergiftet| vergiftet.into_inner());
        *fach = None;
    }

    /// Abmelden: Refresh-Token löschen, Speicher leeren.
    fn abmelden(&self) -> anyhow::Result<()> {
        self.inner.tresor.loeschen(&self.inner.schluessel)?;
        self.verwerfen();
        tracing::info!("Abgemeldet");
        Ok(())
    }
}

/// Der Browser-Ablauf: Rückleitung binden, Browser öffnen, Code abwarten,
/// `state` prüfen, Code gegen Token tauschen.
async fn browser_ablauf(inner: &Arc<Inner>) -> Result<Paar, String> {
    let zwischen = Anmeldung {
        inner: Arc::clone(inner),
    };
    let metadaten = zwischen
        .metadaten()
        .await
        .map_err(|fehler| fehler.to_string())?;
    let (lauscher, umleitung) = lauscher_waehlen(&inner.ziel.umleitungen).await?;

    let pkce = Pkce::neu();
    let state = pkce::state();
    let ziel = oauth::authorize_url(
        &metadaten.authorization_endpoint,
        &inner.ziel.client_id,
        umleitung.as_str(),
        &state,
        &pkce,
        &metadaten.scopes,
    );

    tracing::info!(rueckleitung = %umleitung, "Browser-Anmeldung");
    inner
        .browser
        .oeffnen(ziel.as_str())
        .map_err(|fehler| format!("Browser ließ sich nicht öffnen: {fehler}"))?;

    let zurueck = warte_auf_rueckleitung(lauscher, inner.ziel.lauscher_hoechstens).await?;
    let (code, zurueck_state, fehler) = aus_query(&zurueck);
    if let Some(fehler) = fehler {
        return Err(format!("Der Anmeldedienst meldet: {fehler}"));
    }
    // Konstantzeit-Vergleich: der Zustand ist ein Geheimnis zwischen Anmeldung
    // und Rückleitung.
    let state_passt = zurueck_state
        .as_deref()
        .is_some_and(|rueck| gleich_konstant(rueck.as_bytes(), state.as_bytes()));
    if !state_passt {
        return Err(
            "Der state der Rückleitung passt nicht – der Vorgang wird verworfen.".to_string(),
        );
    }
    let Some(code) = code else {
        return Err("Die Rückleitung kam ohne Code.".to_string());
    };

    let antwort = oauth::code_tauschen(
        &inner.http,
        &metadaten.token_endpoint,
        &inner.ziel.client_id,
        &code,
        pkce.verifier(),
        umleitung.as_str(),
    )
    .await
    .map_err(|fehler| oauth_fehler(fehler).to_string())?;
    tracing::info!("Code gegen Token getauscht – angemeldet");
    Ok(zwischen.uebernehmen(antwort))
}

fn sonstiges(text: String) -> AnmeldeFehler {
    AnmeldeFehler::Sonstiges(anyhow::anyhow!(text))
}

/// Übersetzt einen OAuth-Fehler in die Fassade. `invalid_grant` bleibt als
/// Text erkennbar (daran entscheidet [`ist_invalid_grant`]), Token-Werte
/// stehen in keinem Fehler.
fn oauth_fehler(fehler: OauthFehler) -> AnmeldeFehler {
    if fehler.ist_invalid_grant() {
        return AnmeldeFehler::Abgelehnt("invalid_grant".to_string());
    }
    AnmeldeFehler::Abgelehnt(fehler.to_string())
}

/// Hat der Anmeldedienst das Refresh-Token abgelehnt?
fn ist_invalid_grant(fehler: &AnmeldeFehler) -> bool {
    matches!(fehler, AnmeldeFehler::Abgelehnt(text) if text.contains("invalid_grant"))
}

// ------------------------------------------------------------ Loopback

/// Die erste erlaubte Rückleitung, die sich binden lässt.
async fn lauscher_waehlen(umleitungen: &[String]) -> Result<(Vec<TcpListener>, Url), String> {
    let mut fehler = Vec::new();
    for roh in umleitungen {
        match lauscher_binden(roh).await {
            Ok(ergebnis) => return Ok(ergebnis),
            Err(grund) => fehler.push(format!("{roh}: {grund}")),
        }
    }
    Err(format!(
        "Keine der erlaubten Rückleitungen ist frei ({})",
        fehler.join("; ")
    ))
}

/// Einen Lauscher an genau dieser Loopback-Adresse binden.
///
/// `localhost` bekommt **beide** Stacks (127.0.0.1 und ::1): ein Browser löst
/// `localhost` gern zuerst als ::1 auf. Port 0 heißt „einen freien Port
/// nehmen“ – nur für Tests und Attrappen; die Rückleitung nennt dann den
/// tatsächlichen Port.
async fn lauscher_binden(roh: &str) -> Result<(Vec<TcpListener>, Url), String> {
    let url = Url::parse(roh).map_err(|fehler| format!("keine gültige Adresse: {fehler}"))?;
    if url.scheme() != "http" {
        return Err("nur http auf dem Loopback".to_string());
    }
    let host = url
        .host_str()
        .ok_or_else(|| "ohne Host".to_string())?
        .to_string();
    if host != "localhost" && host != "127.0.0.1" && host != "[::1]" && host != "::1" {
        return Err("nur Loopback (localhost oder 127.0.0.1)".to_string());
    }
    let port = url
        .port()
        .ok_or_else(|| "ohne Port (die Rückleitung muss einen Port nennen)".to_string())?;

    let v4 = TcpListener::bind(("127.0.0.1", port))
        .await
        .map_err(|fehler| format!("Port {port} ist belegt: {fehler}"))?;
    let echter_port = v4
        .local_addr()
        .map_err(|fehler| format!("Lauscher ohne Adresse: {fehler}"))?
        .port();
    let mut lauscher = vec![v4];
    if host != "127.0.0.1" {
        if let Ok(v6) = TcpListener::bind(("::1", echter_port)).await {
            lauscher.push(v6);
        }
    }
    let mut ziel = url;
    ziel.set_port(Some(echter_port))
        .map_err(|()| "die Rückleitung nimmt keinen Port an".to_string())?;
    Ok((lauscher, ziel))
}

/// Warten, bis der Browser auf einem der Lauscher ankommt, und die Adresse lesen.
async fn warte_auf_rueckleitung(
    lauscher: Vec<TcpListener>,
    geduld: Duration,
) -> Result<Url, String> {
    let (senden, mut empfangen) = tokio::sync::mpsc::channel::<Result<Url, String>>(1);
    for listener in lauscher {
        let senden = senden.clone();
        tokio::spawn(async move {
            let ergebnis = eine_anfrage(listener).await;
            let _ = senden.send(ergebnis).await;
        });
    }
    drop(senden);
    match tokio::time::timeout(geduld, empfangen.recv()).await {
        Ok(Some(ergebnis)) => ergebnis,
        Ok(None) => Err("Der Loopback-Lauscher wurde beendet.".to_string()),
        Err(_) => Err(format!(
            "Der Browser ist innerhalb von {} Sekunden nicht zurückgekommen.",
            geduld.as_secs()
        )),
    }
}

/// Eine Anfrage annehmen, antworten und die Rückleitungs-Adresse zurückgeben.
async fn eine_anfrage(lauscher: TcpListener) -> Result<Url, String> {
    let port = lauscher
        .local_addr()
        .map_err(|fehler| format!("Der Lauscher hat keine Adresse: {fehler}"))?
        .port();
    let (mut strom, _adresse) = lauscher
        .accept()
        .await
        .map_err(|fehler| format!("Der Loopback-Lauscher nimmt nichts an: {fehler}"))?;

    let mut puffer = vec![0u8; 4096];
    let gelesen = tokio::time::timeout(Duration::from_secs(10), strom.read(&mut puffer))
        .await
        .map_err(|_| "Der Browser hat nichts geschickt.".to_string())?
        .map_err(|fehler| format!("Der Browser hat nichts geschickt: {fehler}"))?;
    let anfrage = String::from_utf8_lossy(&puffer[..gelesen]).to_string();

    let antwort = "<!doctype html><html lang=\"de\"><head><meta charset=\"utf-8\">\
                   <title>quiver-personio – Anmeldung</title></head><body>\
                   <p>Angemeldet. Dieses Fenster kann geschlossen werden.</p>\
                   </body></html>";
    let kopf = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{antwort}",
        antwort.len()
    );
    let _ = strom.write_all(kopf.as_bytes()).await;
    let _ = strom.shutdown().await;

    // „GET /callback?code=…&state=… HTTP/1.1“
    let ziel = anfrage
        .lines()
        .next()
        .and_then(|zeile| zeile.split_whitespace().nth(1))
        .ok_or_else(|| "Die Anfrage des Browsers ist unlesbar.".to_string())?;
    Url::parse(&format!("http://127.0.0.1:{port}{ziel}"))
        .map_err(|fehler| format!("Die Rückleitung ist keine gültige Adresse: {fehler}"))
}

/// Was in der Rückleitung steht (RFC 6749 §4.1.2).
fn aus_query(url: &Url) -> (Option<String>, Option<String>, Option<String>) {
    let mut code = None;
    let mut state = None;
    let mut fehler = None;
    for (name, wert) in url.query_pairs() {
        match name.as_ref() {
            "code" => code = Some(wert.to_string()),
            "state" => state = Some(wert.to_string()),
            "error" => fehler = Some(wert.to_string()),
            "error_description" if fehler.is_some() => {
                let bisher = fehler.take().unwrap_or_default();
                fehler = Some(format!("{bisher} ({wert})"));
            }
            _ => {}
        }
    }
    (code, state, fehler)
}

/// Vergleich ohne Zeitkanal: gleiche Länge und kein Byte-Unterschied.
fn gleich_konstant(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut unterschied = 0u8;
    for (x, y) in a.iter().zip(b) {
        unterschied |= x ^ y;
    }
    unterschied == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profil(werte: &[(&str, &str)]) -> Profil {
        let mut profil = Profil::leer();
        for (name, wert) in werte {
            profil.werte.insert(name.to_string(), wert.to_string());
        }
        profil
    }

    #[test]
    fn die_standards_zeigen_auf_personio() {
        let ziel = Ziel::mit_umgebung(&profil(&[(FELD_CLIENT_ID, " client ")]), |_| None).unwrap();
        assert_eq!(ziel.client_id, "client");
        assert_eq!(ziel.mcp, STANDARD_MCP);
        assert_eq!(ziel.scopes, ["openid", "offline_access", "mcp:access"]);
        assert_eq!(ziel.umleitungen.len(), UMLEITUNGEN.len());
        assert_eq!(ziel.umleitungen[0], "http://localhost:5000/callback");
    }

    #[test]
    fn ohne_client_id_gibt_es_kein_ziel() {
        let fehler = Ziel::mit_umgebung(&Profil::leer(), |_| None).unwrap_err();
        assert!(fehler.contains("PERSONIO_CLIENT_ID"), "{fehler}");
    }

    #[test]
    fn das_token_geht_nie_unverschluesselt_ins_netz() {
        let profil = profil(&[(FELD_CLIENT_ID, "client")]);
        let ergebnis = Ziel::mit_umgebung(&profil, |gefragt| {
            (gefragt == "PERSONIO_URL").then(|| "http://personio.example.test/mcp".to_string())
        });
        assert!(ergebnis.is_err());
        // Loopback darf http sein (Attrappe).
        let erlaubt = Ziel::mit_umgebung(&profil, |gefragt| {
            (gefragt == "PERSONIO_URL").then(|| "http://127.0.0.1:8080/mcp".to_string())
        })
        .unwrap();
        assert_eq!(erlaubt.mcp, "http://127.0.0.1:8080/mcp");
    }

    #[test]
    fn scopes_und_rueckleitungen_kommen_aus_der_umgebung() {
        let profil = profil(&[(FELD_CLIENT_ID, "client")]);
        let ziel = Ziel::mit_umgebung(&profil, |gefragt| match gefragt {
            "PERSONIO_SCOPES" => Some("openid offline_access".to_string()),
            "PERSONIO_REDIRECT_URIS" => {
                Some("http://127.0.0.1:9/callback http://localhost:8/x".to_string())
            }
            _ => None,
        })
        .unwrap();
        assert_eq!(ziel.scopes, ["openid", "offline_access"]);
        assert_eq!(ziel.umleitungen.len(), 2);
    }

    #[test]
    fn das_token_gilt_bis_vorlauf_und_wird_bei_80_prozent_faellig() {
        let jetzt = Instant::now();
        let laufzeit = Duration::from_secs(100);
        let ablauf = jetzt + laufzeit;
        assert!(Paar::gueltig_bis(ablauf, jetzt));
        // Kurz vor Ablauf: schon abgelaufen (60 s Vorlauf).
        assert!(!Paar::gueltig_bis(
            ablauf,
            jetzt + laufzeit - Duration::from_secs(30)
        ));
        // 80 % der Laufzeit vorbei: fällig für die Erneuerung im Hintergrund.
        assert!(!Paar::faellig_bis(ablauf, laufzeit, jetzt));
        assert!(!Paar::faellig_bis(
            ablauf,
            laufzeit,
            jetzt + Duration::from_secs(79)
        ));
        assert!(Paar::faellig_bis(
            ablauf,
            laufzeit,
            jetzt + Duration::from_secs(80)
        ));
    }

    #[test]
    fn der_state_vergleich_ist_konstant() {
        assert!(gleich_konstant(b"abc", b"abc"));
        assert!(!gleich_konstant(b"abc", b"abd"));
        assert!(!gleich_konstant(b"abc", b"ab"));
    }

    #[test]
    fn die_rueckleitung_steht_in_der_rfc_liste() {
        assert_eq!(
            UMLEITUNGEN,
            [
                "http://localhost:5000/callback",
                "http://localhost:5000/oauth/callback",
                "http://127.0.0.1:33418",
                "http://localhost:33418",
            ]
        );
    }

    #[tokio::test]
    async fn nur_loopback_und_nur_http_werden_gebunden() {
        assert!(lauscher_binden("https://localhost:5000/callback")
            .await
            .is_err());
        assert!(lauscher_binden("http://10.0.0.5:5000/callback")
            .await
            .is_err());
        assert!(lauscher_binden("http://localhost/callback").await.is_err());
        assert!(lauscher_binden("http://localhost:0/callback").await.is_ok());
    }

    #[test]
    fn debug_zeigt_keine_token_werte() {
        let paar = Paar {
            access: "geheimer-access".to_string(),
            refresh: Some("geheimer-refresh".to_string()),
            ablauf: Instant::now(),
            laufzeit: Duration::from_secs(60),
        };
        let text = format!("{paar:?}");
        assert!(!text.contains("geheimer-access"));
        assert!(!text.contains("geheimer-refresh"));
    }
}
