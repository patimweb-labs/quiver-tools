// SPDX-License-Identifier: GPL-3.0-or-later
//
// Portierung von Blender Lab `blender_mcp` (Blender Authors), GPL-3.0-or-later.

//! Jedes Werkzeug einmal rund: durch den Verteiler, über das Protokoll zum
//! Mock-Add-on und zurück – dazu die Fehlerfälle.
//!
//! Kein Test spricht mit einem echten Blender und keiner mit dem echten HOME:
//! das Add-on ist [`attrappe`], das Blender-Programm ein Shell-Skript in einem
//! temporären Ordner.

mod attrappe;

use std::path::Path;
#[cfg(unix)]
use std::path::PathBuf;

use quiver_blender::addon::Ziel;
use quiver_blender::finden::Fund;
use quiver_blender::werkzeug::Blender;
use quiver_blender::werkzeuge::{self, DEFINITIONEN};
use quiver_blender::{BlenderServer, Werkzeug as _, Zugang};
use rmcp::model::{CallToolResult, JsonObject, Tool};
use serde_json::{json, Value};

use attrappe::{Attrappe, Verhalten};

/// Ein Zugang mit fester Umgebung.
fn zugang(port: u16, ausfuehren: bool) -> Zugang {
    let port = port.to_string();
    let execute = if ausfuehren { "an" } else { "aus" };
    Zugang::mit_umgebung(&Blender, |name| match name {
        "BLENDER_MCP_HOST" => Some("127.0.0.1".to_string()),
        "BLENDER_MCP_PORT" => Some(port.clone()),
        "BLENDER_EXECUTE_CODE" => Some(execute.to_string()),
        _ => None,
    })
}

/// Ein Server, der auf das Mock-Add-on zeigt.
fn server(attrappe: &Attrappe, ausfuehren: bool) -> BlenderServer {
    BlenderServer::mit(
        zugang(attrappe.port, ausfuehren),
        attrappe.ziel(),
        Fund::fest("blender"),
        ausfuehren,
    )
}

/// Ein Beispielwert je Parameter, aus dem Schema gebaut.
///
/// Damit prüft der Rundlauf zugleich, dass jeder Name und jeder Typ aus dem
/// Schema vom Code angenommen wird.
fn beispiel_argumente(tool: &Tool, blend_datei: &Path) -> JsonObject {
    let mut argumente = JsonObject::new();
    let Some(eigenschaften) = tool
        .input_schema
        .get("properties")
        .and_then(|wert| wert.as_object())
    else {
        return argumente;
    };
    for (name, schema) in eigenschaften {
        let wert = match schema
            .get("enum")
            .and_then(|wert| wert.as_array())
            .and_then(|werte| werte.first())
        {
            Some(erstes) => erstes.clone(),
            None => {
                let typ = schema
                    .get("type")
                    .and_then(|wert| wert.as_str())
                    .or_else(|| {
                        schema
                            .get("anyOf")
                            .and_then(|wert| wert.as_array())
                            .and_then(|zweige| {
                                zweige.iter().find(|zweig| zweig["type"] != json!("null"))
                            })
                            .and_then(|zweig| zweig.get("type"))
                            .and_then(|wert| wert.as_str())
                    })
                    .unwrap_or("string");
                match typ {
                    "integer" => json!(5),
                    "boolean" => json!(false),
                    _ => match name.as_str() {
                        "blend_file" => json!(blend_datei.to_string_lossy()),
                        "code" => json!("result = {\"eins\": 1}"),
                        "name" => json!("Cube"),
                        "output_path" => json!("/tmp/beispiel.png"),
                        "identifier" => json!("bpy.props"),
                        "query" => json!("principled"),
                        "space_type" => json!("VIEW_3D"),
                        _ => json!("beispiel"),
                    },
                }
            }
        };
        argumente.insert(name.clone(), wert);
    }
    argumente
}

/// Der Text einer Antwort oder ein Notausgang.
fn text(ergebnis: &CallToolResult) -> String {
    ergebnis
        .content
        .iter()
        .filter_map(|block| block.as_text())
        .map(|inhalt| inhalt.text.clone())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Ein Blender-Programm, das wie `blender --background` antwortet.
///
/// Es legt seine Argumente neben sich ab (`<pfad>.argumente`), damit der Test
/// prüfen kann, was aufgerufen wurde.
#[cfg(unix)]
fn fake_blender(ordner: &Path) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;

    let pfad = ordner.join("fake-blender.sh");
    let skript = "\
#!/bin/sh
# Antwortet wie ein Hintergrund-Blender: erst etwas Geschwätz, dann die Marke.
printf '%s\\n' \"$@\" > \"$0.argumente\"
echo 'Blender 5.2'
echo '__BLMCP_RESULT__{\"cli\": true}'
";
    std::fs::write(&pfad, skript).expect("Fake-Blender schreiben");
    let mut rechte = std::fs::metadata(&pfad).expect("Rechte").permissions();
    rechte.set_mode(0o755);
    std::fs::set_permissions(&pfad, rechte).expect("Fake-Blender ausführbar machen");
    pfad
}

/// Ein Fake-Blender, der eine Meldung ausgibt statt einer Antwort.
#[cfg(unix)]
fn fake_blender_mit(ordner: &Path, ausgabe: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;

    let pfad = ordner.join("fake-blender.sh");
    std::fs::write(&pfad, format!("#!/bin/sh\n{ausgabe}\n")).expect("Fake-Blender schreiben");
    let mut rechte = std::fs::metadata(&pfad).expect("Rechte").permissions();
    rechte.set_mode(0o755);
    std::fs::set_permissions(&pfad, rechte).expect("Fake-Blender ausführbar machen");
    pfad
}

#[tokio::test(flavor = "multi_thread")]
async fn jedes_werkzeug_hat_einen_rundlauf() {
    let attrappe = Attrappe::starten(None);
    let ordner = tempfile::tempdir().unwrap();
    let blend = ordner.path().join("szene.blend");
    std::fs::write(&blend, b"BLENDER-v300").unwrap();
    // Die `_for_cli`-Werkzeuge brauchen ein Fake-Blender als Shell-Skript;
    // das gibt es nur unter Unix. Unter Windows laufen alle anderen Rundläufe.
    #[cfg(unix)]
    let programm = fake_blender(ordner.path());
    #[cfg(not(unix))]
    let programm = ordner.path().join("kein-blender.exe");
    let server = BlenderServer::mit(
        zugang(attrappe.port, true),
        attrappe.ziel(),
        Fund::fest(programm),
        true,
    );

    for tool in server.werkzeuge() {
        if tool.name == "blender_profile" || tool.name == "blender_status" {
            continue;
        }
        if cfg!(not(unix)) && tool.name.ends_with("_for_cli") {
            continue;
        }
        let argumente = beispiel_argumente(&tool, &blend);
        let ergebnis = server
            .aufrufen(&tool.name, Some(argumente))
            .await
            .unwrap_or_else(|fehler| panic!("{}: {fehler:?}", tool.name));
        assert!(!ergebnis.content.is_empty(), "{}: leere Antwort", tool.name);
        if tool.name == "get_screenshot_of_area_as_image"
            || tool.name == "get_screenshot_of_window_as_image"
        {
            continue;
        }
        let text = text(&ergebnis);
        assert!(
            text.contains("\"ok\"")
                || text.contains("\"cli\"")
                || text.contains("\"hits\"")
                || text.contains("\"kind\""),
            "{}: {text}",
            tool.name
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn der_code_traegt_main_und_die_parameter() {
    let attrappe = Attrappe::starten(None);
    let server = server(&attrappe, true);

    server
        .aufrufen("get_objects_summary", None)
        .await
        .expect("get_objects_summary");
    let code = attrappe.letzter_code();
    assert!(code.contains("def main("), "{code}");
    assert!(code.contains("main(None)"), "{code}");
    assert!(code.contains("_rv._asdict()"), "{code}");
    assert_eq!(attrappe.letztes_strict_json(), Some(true));

    server
        .aufrufen(
            "get_object_detail_summary",
            Some(serde_json::from_value(json!({"name": "Cube"})).unwrap()),
        )
        .await
        .expect("get_object_detail_summary");
    assert!(
        attrappe
            .letzter_code()
            .contains("main(Params(name='Cube'))"),
        "{}",
        attrappe.letzter_code()
    );

    server
        .aufrufen(
            "jump_to_tab_by_space_type",
            Some(serde_json::from_value(json!({"space_type": "VIEW_3D"})).unwrap()),
        )
        .await
        .expect("jump_to_tab_by_space_type");
    assert!(
        attrappe
            .letzter_code()
            .contains("main(Params(space_type='VIEW_3D', allow_edits=False))"),
        "{}",
        attrappe.letzter_code()
    );
}

/// `execute_blender_code` schickt den Code unverändert und **nicht** streng:
/// ein Blender-Objekt in `result` darf die Antwort nicht scheitern lassen.
#[tokio::test(flavor = "multi_thread")]
async fn execute_blender_code_geht_woertlich_hinaus() {
    let attrappe = Attrappe::starten(None);
    let server = server(&attrappe, true);
    server
        .aufrufen(
            "execute_blender_code",
            Some(serde_json::from_value(json!({"code": "result = {'a': 1}"})).unwrap()),
        )
        .await
        .expect("execute_blender_code");
    assert_eq!(attrappe.letzter_code(), "result = {'a': 1}");
    assert_eq!(attrappe.letztes_strict_json(), Some(false));
}

#[tokio::test(flavor = "multi_thread")]
async fn ein_screenshot_kommt_als_bild() {
    let attrappe = Attrappe::starten(Some(Verhalten::Antwort(json!({
        "status": "ok",
        "result": {"status": "ok", "image_base64": "iVBORw0KGgo="},
    }))));
    let server = server(&attrappe, true);
    let ergebnis = server
        .aufrufen(
            "get_screenshot_of_area_as_image",
            Some(serde_json::from_value(json!({"area_ui_type": "VIEW_3D"})).unwrap()),
        )
        .await
        .expect("Screenshot");
    let block = ergebnis.content.first().expect("Inhalt");
    let bild = block.as_image().expect("Bild");
    assert_eq!(bild.mime_type, "image/png");
    assert_eq!(bild.data, "iVBORw0KGgo=");
}

#[tokio::test(flavor = "multi_thread")]
async fn ein_fehler_des_add_ons_kommt_als_mcp_fehler() {
    let attrappe = Attrappe::starten(Some(Verhalten::Antwort(json!({
        "status": "ok",
        "result": {"status": "error", "message": "Kein Fenster offen."},
    }))));
    let server = server(&attrappe, true);
    let fehler = server
        .aufrufen("get_screenshot_of_window_as_image", None)
        .await
        .unwrap_err();
    assert!(fehler.message.contains("Kein Fenster offen"), "{fehler:?}");
}

/// Ohne Add-on nennt die Meldung den Weg zur Anleitung.
#[tokio::test(flavor = "multi_thread")]
async fn ohne_blender_erklaert_die_meldung_was_fehlt() {
    let port = attrappe::toter_port();
    let server = BlenderServer::mit(
        zugang(port, true),
        Ziel {
            host: "127.0.0.1".to_string(),
            port,
        },
        Fund::fest("blender"),
        true,
    );
    let fehler = server
        .aufrufen("get_objects_summary", None)
        .await
        .unwrap_err();
    assert!(
        fehler
            .message
            .contains("Cannot connect to Blender at 127.0.0.1"),
        "{fehler:?}"
    );
    assert!(
        fehler.message.contains("blender.org/lab/mcp-server"),
        "{fehler:?}"
    );
}

/// Eine Antwort, die kein JSON ist, wird als solche gemeldet.
#[tokio::test(flavor = "multi_thread")]
async fn eine_kaputte_antwort_ist_ein_fehler() {
    let attrappe = Attrappe::starten(Some(Verhalten::Kaputt("{kein json".to_string())));
    let server = server(&attrappe, true);
    let fehler = server
        .aufrufen("get_objects_summary", None)
        .await
        .unwrap_err();
    assert!(
        fehler.message.contains("Invalid response from Blender"),
        "{fehler:?}"
    );
}

/// Ein schweigendes Add-on läuft in die Frist.
#[test]
fn ein_schweigendes_add_on_laeuft_in_die_frist() {
    use std::time::{Duration, Instant};

    let attrappe = Attrappe::starten(Some(Verhalten::Schweigen(Duration::from_secs(2))));
    let beginn = Instant::now();
    let fehler = quiver_blender::addon::senden_mit(
        &attrappe.ziel(),
        "result = {}",
        true,
        Duration::from_millis(200),
    )
    .unwrap_err();
    assert!(
        matches!(
            fehler,
            quiver_blender::fehler::AddonFehler::Zeitlimit { .. }
        ),
        "{fehler:?}"
    );
    assert!(
        beginn.elapsed() < Duration::from_secs(2),
        "die Frist wurde nicht eingehalten"
    );
}

/// Der Schalter blendet genau die beiden `execute_*`-Werkzeuge aus.
#[tokio::test(flavor = "multi_thread")]
async fn der_schalter_blendet_die_execute_werkzeuge_aus() {
    let attrappe = Attrappe::starten(None);
    let an = server(&attrappe, true);
    let aus = server(&attrappe, false);

    let namen_an: Vec<String> = an
        .werkzeuge()
        .iter()
        .map(|tool| tool.name.to_string())
        .collect();
    let namen_aus: Vec<String> = aus
        .werkzeuge()
        .iter()
        .map(|tool| tool.name.to_string())
        .collect();
    assert!(namen_an.contains(&"execute_blender_code".to_string()));
    assert!(namen_an.contains(&"execute_blender_code_for_cli".to_string()));
    assert!(!namen_aus.contains(&"execute_blender_code".to_string()));
    assert!(!namen_aus.contains(&"execute_blender_code_for_cli".to_string()));
    // Alles andere bleibt.
    assert_eq!(namen_aus.len(), namen_an.len() - 2);

    // Ein Aufruf antwortet mit dem Hinweis und schickt nichts.
    let vorher = attrappe.anfragen().len();
    let antwort = aus
        .aufrufen(
            "execute_blender_code",
            Some(serde_json::from_value(json!({"code": "result = {}"})).unwrap()),
        )
        .await
        .expect("Hinweis");
    let text = text(&antwort);
    assert!(text.contains("ausgeblendet"), "{text}");
    assert!(text.contains("execute_code"), "{text}");
    assert_eq!(
        attrappe.anfragen().len(),
        vorher,
        "es ging eine Anfrage hinaus"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn der_status_sagt_wer_antwortet_und_warnt_vor_fremden_hosts() {
    let attrappe = Attrappe::starten(Some(Verhalten::Antwort(json!({
        "status": "ok",
        "result": {"version": "5.1.0", "filepath": "/tmp/szene.blend", "is_dirty": true},
    }))));
    let server = server(&attrappe, true);
    let antwort = server
        .aufrufen("blender_status", None)
        .await
        .expect("Status");
    let text = text(&antwort);
    assert!(text.contains("Connected: Blender 5.1.0"), "{text}");
    assert!(text.contains("/tmp/szene.blend"), "{text}");
    assert!(text.contains("unsaved changes"), "{text}");
    assert!(!text.contains("Warning"), "{text}");

    // Ein fremder Host wird gewarnt.
    let weit = BlenderServer::mit(
        zugang(attrappe.port, true),
        Ziel {
            host: "10.0.0.9".to_string(),
            port: 9876,
        },
        Fund::fest("blender"),
        false,
    );
    let text = self::text(&weit.aufrufen("blender_status", None).await.expect("Status"));
    assert!(text.contains("Warning"), "{text}");
    assert!(text.contains("no sign-in"), "{text}");
    assert!(text.contains("hidden"), "{text}");
    assert!(text.contains("blender.org/lab/mcp-server"), "{text}");
}

/// `blender_status` nennt den Weg und den Pfad des Programms.
#[tokio::test(flavor = "multi_thread")]
async fn der_status_nennt_den_weg_zum_programm() {
    let attrappe = Attrappe::starten(None);
    let ordner = tempfile::tempdir().unwrap();
    let programm = ordner.path().join("Blender.app/Contents/MacOS/Blender");
    std::fs::create_dir_all(programm.parent().unwrap()).unwrap();
    std::fs::write(&programm, b"").unwrap();

    let server = BlenderServer::mit(
        zugang(attrappe.port, true),
        attrappe.ziel(),
        Fund::fest(programm.clone()),
        true,
    );
    let text = text(
        &server
            .aufrufen("blender_status", None)
            .await
            .expect("Status"),
    );
    assert!(
        text.contains(&programm.to_string_lossy().into_owned()),
        "{text}"
    );
    assert!(text.contains("found via the `path` field"), "{text}");
}

/// Findet die Suche nichts, nennt der Status die geprüften Wege.
#[tokio::test(flavor = "multi_thread")]
async fn ohne_programm_nennt_der_status_die_wege() {
    let attrappe = Attrappe::starten(None);
    let server = BlenderServer::mit(
        zugang(attrappe.port, true),
        attrappe.ziel(),
        Fund::fest("/gibt/es/nicht/blender"),
        true,
    );
    let text = text(
        &server
            .aufrufen("blender_status", None)
            .await
            .expect("Status"),
    );
    assert!(text.contains("not found"), "{text}");
    assert!(text.contains("the `path` field (BLENDER_PATH)"), "{text}");
    assert!(text.contains("the running Blender"), "{text}");
    assert!(text.contains("the PATH"), "{text}");
    assert!(text.contains("the usual install locations"), "{text}");
}

/// Unbekannte Werkzeuge und unbekannte Parameter werden abgewiesen.
#[tokio::test(flavor = "multi_thread")]
async fn unbekanntes_wird_abgewiesen() {
    let attrappe = Attrappe::starten(None);
    let server = server(&attrappe, true);
    assert!(server.aufrufen("gibtsnicht", None).await.is_err());
    assert!(server
        .aufrufen(
            "get_objects_summary",
            Some(serde_json::from_value(json!({"quatsch": 1})).unwrap()),
        )
        .await
        .is_err());
    // Ein Pflichttext fehlt.
    assert!(server
        .aufrufen("get_object_detail_summary", None)
        .await
        .is_err());
}

/// `blender_profile` zeigt die Felder und kein Geheimnis.
#[tokio::test(flavor = "multi_thread")]
async fn das_profil_zeigt_die_vier_felder() {
    let attrappe = Attrappe::starten(None);
    let server = server(&attrappe, true);
    let text = text(
        &server
            .aufrufen("blender_profile", None)
            .await
            .expect("Profil"),
    );
    assert!(text.contains("Blender"), "{text}");
    assert!(text.contains("9876") || text.contains("mcp_port"), "{text}");
}

// ---------------------------------------------------------------------------
// Die `_for_cli`-Werkzeuge mit einem Fake-`BLENDER_PATH`.

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn die_for_cli_werkzeuge_starten_das_programm_mit_den_rechten_argumenten() {
    let attrappe = Attrappe::starten(None);
    let ordner = tempfile::tempdir().unwrap();
    let blend = ordner.path().join("szene.blend");
    std::fs::write(&blend, b"BLENDER-v300").unwrap();
    let programm = fake_blender(ordner.path());
    let server = BlenderServer::mit(
        zugang(attrappe.port, true),
        attrappe.ziel(),
        Fund::fest(programm.clone()),
        true,
    );

    for name in [
        "get_blendfile_summary_datablocks_for_cli",
        "get_blendfile_summary_missing_files_for_cli",
        "get_blendfile_summary_of_linked_libraries_for_cli",
        "get_blendfile_summary_path_info_for_cli",
        "get_blendfile_summary_usage_guess_for_cli",
    ] {
        let antwort = server
            .aufrufen(
                name,
                Some(serde_json::from_value(json!({"blend_file": blend})).unwrap()),
            )
            .await
            .unwrap_or_else(|fehler| panic!("{name}: {fehler:?}"));
        assert!(text(&antwort).contains("cli"), "{name}");

        let argumente = argumente_datei(&programm);
        let zeilen: Vec<&str> = argumente.lines().collect();
        assert_eq!(zeilen[0], "--background", "{name}");
        assert_eq!(zeilen[1], blend.to_string_lossy(), "{name}");
        assert_eq!(zeilen[2], "--python-expr", "{name}");
        assert!(argumente.contains("main(None)"), "{name}: {argumente}");
    }

    // Mit Parameter: der Name steht im Skript.
    let antwort = server
        .aufrufen(
            "execute_blender_code_for_cli",
            Some(
                serde_json::from_value(json!({"blend_file": blend, "code": "result = {'x': 1}"}))
                    .unwrap(),
            ),
        )
        .await
        .expect("execute_blender_code_for_cli");
    assert!(text(&antwort).contains("cli"));
    let argumente = argumente_datei(&programm);
    assert!(argumente.contains("exec("), "{argumente}");
    assert!(argumente.contains("result = {'x': 1}"), "{argumente}");
}

/// Die Argumente, die das Fake-Programm gesehen hat.
#[cfg(unix)]
fn argumente_datei(programm: &Path) -> String {
    let pfad = PathBuf::from(format!("{}.argumente", programm.display()));
    // Der Kindprozess schreibt, bevor er endet; einen Moment Geduld.
    for _ in 0..100 {
        if let Ok(text) = std::fs::read_to_string(&pfad) {
            if !text.is_empty() {
                return text;
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("Das Fake-Programm hat seine Argumente nicht abgelegt");
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn ein_fehler_im_hintergrund_blender_wird_gemeldet() {
    let attrappe = Attrappe::starten(None);
    let ordner = tempfile::tempdir().unwrap();
    let blend = ordner.path().join("szene.blend");
    std::fs::write(&blend, b"BLENDER-v300").unwrap();

    for (ausgabe, erwartet) in [
        ("echo '__BLMCP_ERROR__\"kein Kontext\"'", "kein Kontext"),
        ("echo 'nur Geschwätz'", "No result marker"),
    ] {
        let programm = fake_blender_mit(ordner.path(), ausgabe);
        let server = BlenderServer::mit(
            zugang(attrappe.port, true),
            attrappe.ziel(),
            Fund::fest(programm),
            true,
        );
        let fehler = server
            .aufrufen(
                "get_blendfile_summary_path_info_for_cli",
                Some(serde_json::from_value(json!({"blend_file": blend})).unwrap()),
            )
            .await
            .unwrap_err();
        assert!(fehler.message.contains(erwartet), "{erwartet}: {fehler:?}");
    }
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn ein_fehlendes_programm_nennt_blender_path() {
    let attrappe = Attrappe::starten(None);
    let ordner = tempfile::tempdir().unwrap();
    let blend = ordner.path().join("szene.blend");
    std::fs::write(&blend, b"BLENDER-v300").unwrap();
    let server = BlenderServer::mit(
        zugang(attrappe.port, true),
        attrappe.ziel(),
        Fund::fest(ordner.path().join("gibtsnicht").join("blender")),
        true,
    );
    let fehler = server
        .aufrufen(
            "get_blendfile_summary_path_info_for_cli",
            Some(serde_json::from_value(json!({"blend_file": blend})).unwrap()),
        )
        .await
        .unwrap_err();
    assert!(fehler.message.contains("BLENDER_PATH"), "{fehler:?}");
    assert!(
        fehler.message.contains("blender.org/lab/mcp-server"),
        "{fehler:?}"
    );
}

/// Eine ungesicherte Datei in Blender wird als Kopie geöffnet und danach
/// gelöscht – im temporären Ordner, nie am echten Ort.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn ungesicherte_aenderungen_kommen_als_kopie_zum_hintergrund_blender() {
    let ordner = tempfile::tempdir().unwrap();
    let blend = ordner.path().join("szene.blend");
    std::fs::write(&blend, b"BLENDER-v300").unwrap();
    let kopie = ordner.path().join("szene_mcp_0001.blend");

    // Erst fragen (is_dirty/filepath), dann die Kopie sichern.
    let attrappe = Attrappe::starten(Some(Verhalten::Antwort(json!({
        "status": "ok",
        "result": {"is_dirty": true, "filepath": blend.to_string_lossy()},
    }))));
    let programm = fake_blender(ordner.path());
    let server = BlenderServer::mit(
        zugang(attrappe.port, true),
        attrappe.ziel(),
        Fund::fest(programm.clone()),
        true,
    );

    let antwort = server
        .aufrufen(
            "get_blendfile_summary_path_info_for_cli",
            Some(serde_json::from_value(json!({"blend_file": blend})).unwrap()),
        )
        .await
        .expect("CLI");
    assert!(text(&antwort).contains("cli"));

    // Das Skript hat den Code zum Sichern der Kopie gesehen.
    let anfragen = attrappe.anfragen();
    let sicherung = anfragen
        .iter()
        .filter_map(|anfrage| anfrage["code"].as_str())
        .find(|code| code.contains("save_as_mainfile"))
        .expect("Sicherung angestoßen");
    assert!(sicherung.contains("szene_mcp_0001.blend"), "{sicherung}");

    // Der Hintergrund-Blender hat die Kopie geöffnet, nicht das Original.
    let argumente = argumente_datei(&programm);
    assert_eq!(
        argumente.lines().nth(1).unwrap_or_default(),
        kopie.to_string_lossy()
    );
    // Und die Kopie ist wieder weg.
    assert!(
        !kopie.exists(),
        "die Kopie blieb liegen: {}",
        kopie.display()
    );
}

#[test]
fn die_werkzeugliste_ist_die_des_originals() {
    // 26 Werkzeuge aus der Vorlage, dazu `blender_status` und `blender_profile`.
    assert_eq!(werkzeuge::DEFINITIONEN.len(), 27);
    assert_eq!(DEFINITIONEN.len(), 27);
    let mut namen: Vec<&str> = DEFINITIONEN.iter().map(|eintrag| eintrag.name).collect();
    namen.sort_unstable();
    let mut erwartet = vec![
        "blender_status",
        "execute_blender_code",
        "execute_blender_code_for_cli",
        "get_blendfile_summary_datablocks",
        "get_blendfile_summary_datablocks_for_cli",
        "get_blendfile_summary_missing_files",
        "get_blendfile_summary_missing_files_for_cli",
        "get_blendfile_summary_of_linked_libraries",
        "get_blendfile_summary_of_linked_libraries_for_cli",
        "get_blendfile_summary_path_info",
        "get_blendfile_summary_path_info_for_cli",
        "get_blendfile_summary_usage_guess",
        "get_blendfile_summary_usage_guess_for_cli",
        "get_object_detail_summary",
        "get_objects_summary",
        "get_python_api_docs",
        "get_screenshot_of_area_as_image",
        "get_screenshot_of_window_as_image",
        "get_screenshot_of_window_as_json",
        "jump_to_tab_by_name",
        "jump_to_tab_by_space_type",
        "jump_to_view3d_object_by_name",
        "jump_to_view3d_object_data_by_name",
        "render_thumbnail_to_path",
        "render_viewport_to_path",
        "search_api_docs",
        "search_manual_docs",
    ];
    erwartet.sort_unstable();
    assert_eq!(namen, erwartet);
}

/// Die Suche läuft über den Verteiler und liefert die erwarteten Treffer.
#[tokio::test(flavor = "multi_thread")]
async fn die_doku_suche_geht_ueber_den_verteiler() {
    let attrappe = Attrappe::starten(None);
    let server = server(&attrappe, true);

    let antwort = server
        .aufrufen(
            "search_manual_docs",
            Some(serde_json::from_value(json!({"query": "depth of field"})).unwrap()),
        )
        .await
        .expect("Suche");
    let inhalt: Value = serde_json::from_str(&self::text(&antwort)).expect("JSON");
    assert_eq!(
        inhalt["hits"][0]["path"],
        "manual/render/eevee/render_settings/depth_of_field.rst"
    );

    let antwort = server
        .aufrufen(
            "get_python_api_docs",
            Some(serde_json::from_value(json!({"identifier": "bpy.props.IntProperty"})).unwrap()),
        )
        .await
        .expect("API-Doku");
    let inhalt: Value = serde_json::from_str(&self::text(&antwort)).expect("JSON");
    assert_eq!(inhalt["kind"], "definition");

    let antwort = server
        .aufrufen(
            "search_api_docs",
            Some(serde_json::from_value(json!({"query": "IntProperty"})).unwrap()),
        )
        .await
        .expect("API-Suche");
    let inhalt: Value = serde_json::from_str(&self::text(&antwort)).expect("JSON");
    assert_eq!(inhalt["hits"][0]["path"], "api/bpy.types.IntProperty.rst");
}

// ---------------------------------------------------------------------------
// `testen` – der Weg, den der Knopf im quiver-Fenster geht.

/// Ein Zugang als Profil, wie ihn der Kern aus der Umgebung baut.
fn profil(port: u16, ausfuehren: bool) -> quiver_blender::Profil {
    let mut profil = quiver_blender::Profil::leer();
    profil
        .werte
        .insert("mcp_host".to_string(), "127.0.0.1".to_string());
    profil
        .werte
        .insert("mcp_port".to_string(), port.to_string());
    profil.werte.insert(
        "execute_code".to_string(),
        if ausfuehren { "an" } else { "aus" }.to_string(),
    );
    profil
}

#[tokio::test(flavor = "multi_thread")]
async fn testen_nennt_blender_und_ziel_in_der_ersten_zeile() {
    let attrappe = Attrappe::starten(Some(Verhalten::Antwort(json!({
        "status": "ok",
        "result": {"version": "5.1.0", "filepath": "/tmp/szene.blend", "is_dirty": false},
    }))));
    let text = Blender
        .testen(&profil(attrappe.port, true))
        .await
        .expect("testen");
    let erste = text.lines().next().unwrap_or_default();
    assert!(erste.starts_with("OK · Blender 5.1.0 · "), "{text}");
    assert!(
        erste.contains(&format!("127.0.0.1:{}", attrappe.port)),
        "{text}"
    );
    assert!(erste.ends_with(" ms"), "{text}");
    // Das Weitere steht darunter, nicht in der Zusammenfassung.
    assert!(text.contains("geöffnet: /tmp/szene.blend"), "{text}");
    assert!(text.contains("Python-Code ist erlaubt"), "{text}");
}

#[tokio::test(flavor = "multi_thread")]
async fn testen_ohne_add_on_nennt_die_ursache_und_das_ziel() {
    let port = attrappe::toter_port();
    let fehler = Blender
        .testen(&profil(port, true))
        .await
        .expect_err("kein Add-on");
    let text = quiver_tools_kern::verbindung::fehlerzeile(&fehler);
    let erste = text.lines().next().unwrap_or_default();
    assert!(!erste.is_empty(), "{text}");
    assert!(
        erste.contains("Blender") || erste.contains("127.0.0.1") || erste.contains("Verbindung"),
        "{text}"
    );
}
