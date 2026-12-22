// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Vertrag über **alle** Programme: die Feldnamen im Bibliothekseintrag bleiben
//! stabil.
//!
//! `quiver-<tool> eintrag` gibt die Namen aus, unter denen der Client die Werte
//! und Geheimnisse des Users ablegt (im Tresor z. B. `…/passwort`) und aus denen
//! er `<NAME>_<FELD>` bildet. Diese Namen sind eingefroren – sie stammen aus
//! `origin/main` (0.4.0). Ein neuer Name hier nähme jedem Benutzer seine
//! eingetragenen Werte und Passwörter und stellte die Schalter „Schreiben
//! erlauben“ auf ihren Standard zurück.
//!
//! Gelesen wird trotzdem beides: erst der neue englische Name, dann der alte
//! (`quiver_tools_kern::umgebung::env_with_legacy`). Hier stehen darum nur die
//! **Namen im Eintrag**, nicht die Feldnamen des Werkzeugs.
//!
//! **Ändern nur mit Client-Migration:** erst muss der Client die Werte unter dem
//! neuen Namen weiterführen (Phase 2), dann diese Listen (siehe
//! `docs/environment.md`).

use std::collections::BTreeMap;

use quiver_tools_kern::Werkzeug;
use serde_json::Value;

/// Ein Programm mit den Feldnamen seines Bibliothekseintrags.
struct Programm {
    /// Kennung des Eintrags (`Eintrag.id`) und Präfix der Variablen.
    id: &'static str,
    /// Name des Programms: `quiver-<name>`.
    name: &'static str,
    /// Die Feldnamen im Eintrag, in dessen Reihenfolge.
    felder: &'static [&'static str],
    /// `None`: mehrere Zugänge (`Werkzeug::mehrfach`) – der Eintrag hat dann
    /// keine Umgebung. `Some`: ein Zugang mit diesen festen Einträgen obendrauf.
    umgebung: Option<&'static [(&'static str, &'static str)]>,
}

/// Die Feldnamen aus `origin/main`, Programm für Programm.
const PROGRAMME: &[Programm] = &[
    Programm {
        id: "abap",
        name: "abap",
        felder: &[
            "benutzer",
            "url",
            "mandant",
            "sprache",
            "passwort",
            "zertifikat_pruefen",
            "ca_zertifikat",
            "unverschluesselt_erlauben",
            "schreiben",
            // Neu in Paket A2: ein eigener Schalter neben „schreiben“. Ein neuer
            // Name verdrängt keinen alten – der Client legt ihn neu an.
            "execute",
            // Neu in Paket C (B4): der Arbeitsordner für `sourceFile`. Auch er
            // ist neu und verdrängt keinen eingetragenen Wert.
            "source_folder",
        ],
        umgebung: None,
    },
    Programm {
        id: "confluence",
        name: "confluence",
        felder: &[
            "url",
            "email",
            "api_token",
            "nur",
            "unverschluesselt_erlauben",
            "ca_zertifikat",
            "schreiben",
        ],
        umgebung: None,
    },
    Programm {
        id: "devops",
        name: "devops",
        felder: &[
            "url",
            "projekt",
            "pat",
            "unverschluesselt_erlauben",
            "ca_zertifikat",
            "schreiben",
        ],
        umgebung: None,
    },
    Programm {
        id: "drawio",
        name: "drawio",
        felder: &["ordner", "schreiben"],
        umgebung: Some(&[]),
    },
    Programm {
        id: "dynamics",
        name: "dynamics",
        felder: &["client_id", "url", "tenant", "schreiben"],
        umgebung: Some(&[]),
    },
    Programm {
        id: "email",
        name: "email",
        felder: &[
            "adresse",
            "name",
            "imap_host",
            "imap_port",
            "imap_sicherheit",
            "smtp_host",
            "smtp_port",
            "smtp_sicherheit",
            "benutzer",
            "passwort",
            "zertifikat_pruefen",
            "schreiben",
        ],
        umgebung: Some(&[]),
    },
    Programm {
        id: "excalidraw",
        name: "excalidraw",
        felder: &["ordner", "schreiben"],
        umgebung: Some(&[]),
    },
    Programm {
        id: "jira",
        name: "jira",
        felder: &[
            "url",
            "email",
            "api_token",
            "nur",
            "unverschluesselt_erlauben",
            "ca_zertifikat",
            "schreiben",
        ],
        umgebung: None,
    },
    Programm {
        id: "microsoft-365",
        name: "m365",
        felder: &[
            "client_id",
            "tenant",
            "schreiben_mail",
            "schreiben_kalender",
            "schreiben_dateien",
            "schreiben_teams",
            "schreiben_planner",
            "schreiben_kontakte",
            "schreiben_onenote",
        ],
        umgebung: Some(&[("RUST_LOG", "info")]),
    },
    Programm {
        id: "outline",
        name: "outline",
        felder: &[
            "url",
            "api_key",
            "unverschluesselt_erlauben",
            "ca_zertifikat",
            "ordner",
            "schreiben",
        ],
        umgebung: Some(&[]),
    },
    Programm {
        id: "skills",
        name: "skills",
        felder: &["install", "filter"],
        umgebung: Some(&[]),
    },
    Programm {
        id: "ssh",
        name: "ssh",
        felder: &[
            "benutzer",
            "host",
            "port",
            "anmelde_passwort",
            "schreiben",
            "austauschordner",
        ],
        umgebung: None,
    },
    Programm {
        id: "browser",
        name: "browser",
        felder: &[
            "browser",
            "schreiben",
            "blocklist",
            "javascript",
            "record",
            "script_folder",
            "flatpak",
        ],
        umgebung: Some(&[]),
    },
    Programm {
        id: "tonfeder",
        name: "tonfeder",
        felder: &["url", "token"],
        umgebung: Some(&[]),
    },
    Programm {
        id: "powerbi",
        name: "powerbi",
        felder: &["client_id", "tenant", "schreiben"],
        umgebung: Some(&[]),
    },
    Programm {
        id: "personio",
        name: "personio",
        felder: &["client_id", "schreiben"],
        umgebung: Some(&[]),
    },
    Programm {
        id: "btp",
        name: "btp",
        felder: &["region", "binding", "schreiben"],
        umgebung: Some(&[]),
    },
    Programm {
        id: "cpi",
        name: "cpi",
        felder: &["region", "binding", "schreiben", "parameters"],
        umgebung: Some(&[]),
    },
    Programm {
        id: "web",
        name: "web",
        felder: &[
            "search",
            "searxng_url",
            "brave_api_key",
            "blocklist",
            "allow_internal",
        ],
        umgebung: Some(&[]),
    },
    Programm {
        id: "zep",
        name: "zep",
        felder: &[
            "url",
            "benutzer",
            "passwort",
            "login_method",
            "unverschluesselt_erlauben",
            "schreiben",
        ],
        umgebung: Some(&[]),
    },
    Programm {
        id: "zephyr",
        name: "zephyr",
        felder: &[
            "basis_url",
            "api_token",
            "projekt",
            "nur",
            "unverschluesselt_erlauben",
            "ca_zertifikat",
            "schreiben",
        ],
        umgebung: None,
    },
];

/// Der Eintrag jedes Programms, so wie `quiver-<tool> eintrag` ihn ausgibt.
fn eintraege() -> Vec<(&'static str, Value)> {
    fn bau<W: Werkzeug>(id: &'static str, werkzeug: &W) -> (&'static str, Value) {
        let eintrag = quiver_tools_kern::eintrag(werkzeug, Some(format!("quiver-{id}")));
        (id, serde_json::to_value(eintrag).expect("Eintrag als JSON"))
    }

    vec![
        bau("abap", &quiver_abap::Abap),
        bau("confluence", &quiver_confluence::Confluence),
        bau("devops", &quiver_devops::Devops),
        bau("drawio", &quiver_drawio::Drawio),
        bau("dynamics", &quiver_dynamics::Dynamics),
        bau("email", &quiver_email::Email),
        bau("excalidraw", &quiver_excalidraw::Excalidraw),
        bau("jira", &quiver_jira::Jira),
        // Der Eintrag von m365 entsteht in seinem eigenen Modul (Anmeldung im
        // Fenster, Schalter je Bereich).
        (
            "microsoft-365",
            quiver_m365::umgebung::eintrag(Some("quiver-m365")),
        ),
        bau("outline", &quiver_outline::Outline),
        bau("skills", &quiver_skills::Skills),
        bau("ssh", &quiver_ssh::Ssh),
        bau("browser", &quiver_browser::BrowserWerkzeug),
        bau("tonfeder", &quiver_tonfeder::Tonfeder),
        bau("powerbi", &quiver_powerbi::PowerBi),
        bau("personio", &quiver_personio::Personio),
        bau("btp", &quiver_sap::Sap::Btp),
        bau("cpi", &quiver_sap::Sap::Cpi),
        bau("web", &quiver_web::Web),
        // Der Eintrag von zep entsteht in seinem eigenen Modul (Anmeldevertrag
        // `anmeldung` für den Knopf im quiver-Fenster, Aufgabe 21).
        ("zep", quiver_zep::eintrag(Some("quiver-zep"))),
        bau("zephyr", &quiver_zephyr::Zephyr),
    ]
}

/// Die Feldnamen eines Eintrags: erst `felder`, dann die einer Liste (`mehrfach`).
fn namen(json: &Value) -> Vec<String> {
    let aus = |liste: Option<&Value>| {
        liste
            .and_then(Value::as_array)
            .map(|felder| {
                felder
                    .iter()
                    .map(|feld| {
                        feld["name"]
                            .as_str()
                            .unwrap_or_else(|| panic!("Feld ohne Namen: {feld}"))
                            .to_string()
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
    };

    let mut alle = aus(json.get("felder"));
    alle.extend(aus(json
        .get("mehrfach")
        .and_then(|liste| liste.get("felder"))));
    alle
}

/// `OUTLINE_URL` → `${url}`: die Umgebung, die aus den Feldern des Eintrags folgt.
fn umgebung(programm: &Programm) -> BTreeMap<String, String> {
    // Mehrere Zugänge: die Felder stehen unter `mehrfach`, der Eintrag hat
    // keine Umgebung.
    let Some(extra) = programm.umgebung else {
        return BTreeMap::new();
    };
    let mut karte = BTreeMap::new();
    for (schluessel, wert) in extra {
        karte.insert((*schluessel).to_string(), (*wert).to_string());
    }
    for feld in programm.felder {
        let variable = format!(
            "{}_{}",
            programm.name.to_uppercase().replace('-', "_"),
            feld.to_uppercase()
        );
        karte.insert(variable, format!("${{{feld}}}"));
    }
    karte
}

/// Die Feldnamen im Eintrag sind die des Clients. Ändern nur mit Migration:
/// sonst verlieren alle Benutzer ihre Werte und Passwörter.
#[test]
fn die_feldnamen_im_bibliothekseintrag_sind_stabil() {
    for (id, json) in eintraege() {
        let programm = PROGRAMME
            .iter()
            .find(|programm| programm.id == id)
            .unwrap_or_else(|| panic!("{id} fehlt in PROGRAMME"));

        assert_eq!(
            namen(&json),
            programm.felder,
            "{id}: die Feldnamen im Bibliothekseintrag sind der Schlüssel beim Client \
             (Werte und Geheimnisse) – ändern nur mit Client-Migration"
        );
    }
}

/// Kennung und Laufzeit bleiben ebenfalls, wie sie waren: quiver erkennt den
/// Eintrag an der Kennung und startet ihn über `befehl` und `umgebung`.
#[test]
fn kennung_und_laufzeit_des_eintrags_sind_stabil() {
    for (id, json) in eintraege() {
        let programm = PROGRAMME
            .iter()
            .find(|programm| programm.id == id)
            .unwrap_or_else(|| panic!("{id} fehlt in PROGRAMME"));

        assert_eq!(json["id"], id);
        assert_eq!(json["laufzeit"]["art"], "stdio");
        assert_eq!(
            json["laufzeit"]["befehl"],
            format!("quiver-{}", programm.name)
        );

        let ist: BTreeMap<String, String> = json["laufzeit"]["umgebung"]
            .as_object()
            .map(|karte| {
                karte
                    .iter()
                    .map(|(schluessel, wert)| {
                        (
                            schluessel.clone(),
                            wert.as_str().unwrap_or_default().to_string(),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        assert_eq!(
            ist,
            umgebung(programm),
            "{id}: die Variablen aus dem Eintrag (und damit <NAME>_<FELD>) bleiben"
        );
    }
}

/// Der Anmeldevertrag (`anmeldung`) steht genau bei den Werkzeugen, die eine
/// Anmeldung im quiver-Fenster brauchen – und dann mit allen drei Befehlen.
/// Der Client bietet darauf den Knopf „Anmelden“ an; ein Agent löst ihn nie aus.
#[test]
fn der_anmeldevertrag_steht_nur_bei_den_richtigen_werkzeugen() {
    let mit_anmeldung: Vec<&'static str> = eintraege()
        .into_iter()
        .filter(|(_, json)| json.get("anmeldung").is_some())
        .map(|(id, _)| id)
        .collect();
    // Der Browser nutzt denselben Vertrag für „Einrichten“, „Status“ und
    // „Entfernen“ (ADR 0021 §5).
    assert_eq!(
        mit_anmeldung,
        vec![
            "dynamics",
            "microsoft-365",
            "browser",
            "powerbi",
            "personio",
            "btp",
            "cpi",
            "zep"
        ]
    );

    for (id, json) in eintraege() {
        let Some(anmeldung) = json.get("anmeldung") else {
            continue;
        };
        for befehl in ["anmelden", "status", "abmelden"] {
            let liste = anmeldung
                .get(befehl)
                .and_then(Value::as_array)
                .unwrap_or_else(|| panic!("{id}: `{befehl}` fehlt in `anmeldung`: {anmeldung}"));
            assert!(!liste.is_empty(), "{id}: `{befehl}` ist leer");
            assert!(
                liste.iter().all(Value::is_string),
                "{id}: `{befehl}` enthält keinen Text: {anmeldung}"
            );
        }
    }
}

/// Die Version im Eintrag ist die des Arbeitsbereichs (`[workspace.package]`,
/// die alle Kisten erben). `verteilung/eintraege.sh` schreibt sie als
/// `version` in `ENTRIES.json` und bricht ab, wenn ein Eintrag etwas anderes
/// nennt — der quiver-Server erkennt daran, ob sein Abgleich zum Release paßt.
#[test]
fn jeder_eintrag_traegt_die_version_des_arbeitsbereichs() {
    for (id, json) in eintraege() {
        assert_eq!(
            json["version"],
            env!("CARGO_PKG_VERSION"),
            "{id}: der Eintrag nennt eine andere Version als der Arbeitsbereich"
        );
    }
}

/// Kein Programm fehlt in dieser Prüfung – und keines steht doppelt darin.
#[test]
fn jedes_programm_hat_genau_einen_eintrag_in_der_liste() {
    let ids: Vec<&str> = eintraege().iter().map(|(id, _)| *id).collect();
    let erwartet: Vec<&str> = PROGRAMME.iter().map(|programm| programm.id).collect();
    assert_eq!(
        ids, erwartet,
        "die Liste der Programme ist nicht vollständig"
    );
    assert_eq!(
        ids.len(),
        ids.iter().collect::<std::collections::BTreeSet<_>>().len(),
        "ein Programm steht doppelt in der Liste"
    );
}
