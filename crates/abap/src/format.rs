// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Reine Formatierung: Daten → Text (AGENTS.md §2.4).
//!
//! Kein Netz, kein Zustand. Antworten sind knapp – Agenten zahlen Tokens –,
//! und lange Inhalte tragen einen Kürzungshinweis.

use quiver_tools_kern::kuerzen;

use crate::adt::daten::{
    Abfrage, Aktivierung, Auftragsobjekt, Aufzeichnung, Aussage, Baumknoten, DumpKopf, DumpSeite,
    Erweiterung, Hotspot, Meldungsklasse, Nachricht, Objektart, Sperre, Syntaxmeldung,
    Tabelleneinstellungen, Testklasse, Textelement, Transport, Transportdetail, Treffer,
    Verwendung,
};
use crate::systeme::System;
use crate::werkzeug::TITEL;

/// So viele Zeichen eines Dump-Textes stehen in der Liste.
pub const DUMP_AUSZUG: usize = 300;

/// Der Kopf der Systemliste: wie viele Systeme es gibt und wie viele gesperrt
/// sind. Ein gesperrtes System fällt nicht aus der Liste.
pub fn status(systeme: &[System]) -> String {
    if systeme.is_empty() {
        return "Kein SAP-System eingerichtet.".to_string();
    }
    let zeilen: Vec<String> = systeme.iter().map(zeile_mit_warnung).collect();
    let gesperrt = systeme.iter().filter(|system| !system.nutzbar()).count();
    let mut text = format!("{} SAP-System(e):\n{}", systeme.len(), zeilen.join("\n"));
    if gesperrt > 0 {
        text.push_str(&format!(
            "\n\n{gesperrt} von {} System(en) gesperrt – die anderen sind nutzbar.",
            systeme.len()
        ));
    }
    text
}

/// Eine Statuszeile – mit dem Warntext darunter, wenn die Prüfung aus ist.
fn zeile_mit_warnung(system: &System) -> String {
    let mut zeile = format!("- {}", system.beschreibung());
    if let Some(hindernis) = system.hindernis() {
        zeile.push_str(&format!(
            "\n  Gesperrt: {hindernis}\n  So beheben: im quiver-Fenster unter Tools → {TITEL} → \
             Systeme → {} die Adresse auf https:// umstellen oder dort ‚Unverschlüsselt \
             erlauben‘ einschalten.",
            system.name
        ));
    }
    if let Some(warnung) = system.zertifikat_warnung() {
        zeile.push_str(&format!("\n  Achtung: {warnung}"));
    }
    zeile
}

/// Das Ergebnis von `abap_test_connection`.
pub fn verbindung(system: &System, bereiche: &[String]) -> String {
    let mut text = format!(
        "Anmeldung an {} erfolgreich: {} als {} (Mandant {}, Sprache {}).",
        system.name,
        system.url,
        system.anmeldung(),
        system.mandant,
        system.sprache
    );
    if !bereiche.is_empty() {
        let kurz: Vec<&str> = bereiche.iter().take(8).map(String::as_str).collect();
        text.push_str(&format!(
            "\nADT-Bereiche ({}): {}",
            bereiche.len(),
            kurz.join(", ")
        ));
        if bereiche.len() > kurz.len() {
            text.push_str(", …");
        }
    }
    if let Some(warnung) = system.zertifikat_warnung() {
        text.push_str(&format!("\nAchtung: {warnung}"));
    }
    text
}

/// Die Treffer einer Suche.
pub fn suche(abfrage: &str, treffer: &[Treffer]) -> String {
    if treffer.is_empty() {
        return format!("Kein Objekt gefunden für „{abfrage}“.");
    }
    let zeilen: Vec<String> = treffer
        .iter()
        .map(|treffer| {
            let mut teile = vec![treffer.name.clone(), format!("type={}", treffer.typ)];
            if !treffer.paket.is_empty() {
                teile.push(format!("package={}", treffer.paket));
            }
            if !treffer.beschreibung.is_empty() {
                teile.push(treffer.beschreibung.clone());
            }
            format!("- {}  ({})", teile.join(" | "), treffer.uri)
        })
        .collect();
    format!(
        "{} Objekt(e) für „{abfrage}“:\n{}",
        treffer.len(),
        zeilen.join("\n")
    )
}

/// Die Struktur eines Objekts.
pub fn objektstruktur(objekt: &crate::adt::daten::Objekt) -> String {
    let mut text = format!("Name: {}", objekt.name);
    text.push_str(&format!("\nTyp: {}", objekt.typ));
    if !objekt.beschreibung.is_empty() {
        text.push_str(&format!("\nBeschreibung: {}", objekt.beschreibung));
    }
    text.push_str(&format!(
        "\nVerantwortlich: {}",
        ortfrage(&objekt.verantwortlich)
    ));
    text.push_str(&format!("\nSprache: {}", ortfrage(&objekt.sprache)));
    text.push_str(&format!("\nObjekt: {}", objekt.objekt_url));
    text.push_str(&format!("\nQuelltext: {}", objekt.quelltext_url));
    if !objekt.includes.is_empty() {
        let arten: Vec<&str> = objekt
            .includes
            .iter()
            .map(|include| include.art.as_str())
            .collect();
        text.push_str(&format!("\nIncludes: {}", arten.join(", ")));
    }
    text
}

/// Ein Fragezeichen, wenn ADT nichts geliefert hat.
fn ortfrage(wert: &str) -> &str {
    if wert.is_empty() {
        "?"
    } else {
        wert
    }
}

/// Ein Quelltext, gekürzt auf `max_zeichen`.
///
/// Der Hinweis auf die Kürzung steht **vorn** und nennt Gesamtlänge und
/// Zeilenzahl (Vorgabe B3): wer erst am Ende liest, hat die Quelle schon
/// kopiert und baut aus ihr eine neue.
pub fn quelltext(name: &str, url: &str, quelle: &str, max_zeichen: usize) -> String {
    quelltext_teil(name, None, url, quelle, max_zeichen)
}

/// Ein Quelltext eines Includes (oder der Hauptquelle, `include` = `None`).
pub fn quelltext_teil(
    name: &str,
    include: Option<&str>,
    url: &str,
    quelle: &str,
    max_zeichen: usize,
) -> String {
    let (gekuerzt, weggelassen) = kuerzen(quelle, max_zeichen);
    let zeilen = quelle.lines().count();
    let zeichen = quelle.chars().count();
    let was = match include {
        Some(art) => format!("{name} (Include {art})"),
        None => name.to_string(),
    };
    let mut text = format!("{was} ({url}, {zeilen} Zeile(n), {zeichen} Zeichen):");
    if let Some(weggelassen) = weggelassen {
        let gezeigt = gekuerzt.chars().count();
        text.push_str(&format!(
            "\nGEKÜRZT: nur {gezeigt} von {zeichen} Zeichen (max_zeichen={max_zeichen}), \
             {weggelassen} Zeichen fehlen – die Quelle ist unvollständig. Wer sie so \
             zurückschreibt, verliert Code; abap_write lehnt das ohne `allow_shrink` ab."
        ));
    }
    text.push('\n');
    text.push_str(&gekuerzt);
    text
}

/// Eine Wo-eingesetzt-Liste.
///
/// `versteckt` sind die eigenen Bestandteile, die ausgelassen wurden (Methoden,
/// Sections, Includes des gesuchten Objekts).
pub fn verwendungen(verwendungen: &[Verwendung], versteckt: usize) -> String {
    let mut text = if verwendungen.is_empty() {
        "Keine Verwendung gefunden.".to_string()
    } else {
        let zeilen: Vec<String> = verwendungen
            .iter()
            .map(|verwendung| {
                // Ohne Typ keine Klammer: ein `?` sagt nichts.
                let typ = if verwendung.typ.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", verwendung.typ)
                };
                let beschreibung = if verwendung.beschreibung.is_empty() {
                    String::new()
                } else {
                    format!(" – {}", verwendung.beschreibung)
                };
                format!("- {}{typ}{beschreibung}", verwendung.name)
            })
            .collect();
        format!(
            "{} Verwendung(en):\n{}",
            verwendungen.len(),
            zeilen.join("\n")
        )
    };
    if versteckt > 0 {
        text.push_str(&format!(
            "\n\n{versteckt} eigene(r) Bestandteil(e) des Objekts ausgelassen – mit \
             `include_self: true` erscheinen sie."
        ));
    }
    text
}

/// Die durchsuchbaren Objektarten.
pub fn objektarten(arten: &[Objektart]) -> String {
    if arten.is_empty() {
        return "Keine Objektart verfügbar.".to_string();
    }
    let zeilen: Vec<String> = arten
        .iter()
        .map(|art| {
            let mut text = format!("- {}", art.name);
            if !art.typ.is_empty() {
                text.push_str(&format!(" ({})", art.typ));
            }
            if !art.beschreibung.is_empty() {
                text.push_str(&format!(" — {}", art.beschreibung));
            }
            if !art.verwendet_fuer.is_empty() {
                text.push_str(&format!(" [{}]", art.verwendet_fuer.join(", ")));
            }
            text
        })
        .collect();
    format!("{} Objektart(en):\n{}", arten.len(), zeilen.join("\n"))
}

/// Der Inhalt eines Pakets.
pub fn baumknoten(knoten: &[Baumknoten]) -> String {
    if knoten.is_empty() {
        return "Keine Objekte im Knoten gefunden.".to_string();
    }
    let zeilen: Vec<String> = knoten
        .iter()
        .map(|knoten| {
            let beschreibung = if knoten.beschreibung.is_empty() {
                String::new()
            } else {
                format!(" ({})", knoten.beschreibung)
            };
            format!("- {}  [{}]{beschreibung}", knoten.name, knoten.typ)
        })
        .collect();
    format!("{} Objekt(e):\n{}", knoten.len(), zeilen.join("\n"))
}

/// Eine Tabelle aus Spalten und Zeilen, ausgerichtet.
pub fn abfrage(abfrage: &Abfrage) -> String {
    if abfrage.zeilen.is_empty() {
        return "Die Abfrage hat keine Zeilen geliefert.".to_string();
    }
    let spalten = &abfrage.spalten;
    let breiten: Vec<usize> = spalten
        .iter()
        .enumerate()
        .map(|(index, name)| {
            abfrage
                .zeilen
                .iter()
                .filter_map(|zeile| zeile.get(index))
                .map(|wert| wert.chars().count())
                .chain(std::iter::once(name.chars().count()))
                .max()
                .unwrap_or(0)
        })
        .collect();

    let zeile_bauen = |zellen: &[String]| {
        zellen
            .iter()
            .enumerate()
            .map(|(index, wert)| {
                let breite = breiten.get(index).copied().unwrap_or(0);
                format!("{wert:breite$}")
            })
            .collect::<Vec<_>>()
            .join(" | ")
            .trim_end()
            .to_string()
    };

    let mut zeilen = vec![
        zeile_bauen(spalten),
        breiten
            .iter()
            .map(|breite| "-".repeat(*breite))
            .collect::<Vec<_>>()
            .join("-+-"),
    ];
    for zeile in &abfrage.zeilen {
        zeilen.push(zeile_bauen(zeile));
    }
    zeilen.push(format!("\n{} Zeile(n).", abfrage.zeilen.len()));
    format!(
        "{} Spalte(n): {}\n{}",
        spalten.len(),
        spalten.join(", "),
        zeilen.join("\n")
    )
}

/// Die Meldungen eines Syntax-Checks.
pub fn syntax(meldungen: &[Syntaxmeldung]) -> String {
    if meldungen.is_empty() {
        return "Der Syntax-Check hat nichts zu beanstanden.".to_string();
    }
    let zeilen: Vec<String> = meldungen
        .iter()
        .map(|meldung| {
            let schwere = if meldung.schwere.is_empty() {
                "?".to_string()
            } else {
                meldung.schwere.clone()
            };
            match meldung.zeile {
                Some(zeile) => format!("- [{schwere}] Zeile {zeile}: {}", meldung.text),
                None => format!("- [{schwere}] {}", meldung.text),
            }
        })
        .collect();
    format!("{} Meldung(en):\n{}", meldungen.len(), zeilen.join("\n"))
}

/// Das Ergebnis eines ABAP-Unit-Laufs.
pub fn unit_tests(klassen: &[Testklasse]) -> String {
    let methoden: Vec<&crate::adt::daten::Testmethode> = klassen
        .iter()
        .flat_map(|klasse| klasse.methoden.iter())
        .collect();
    if methoden.is_empty() {
        return "Keine Testklasse gefunden oder kein Test gelaufen.".to_string();
    }
    let fehlgeschlagen = methoden
        .iter()
        .filter(|methode| methode.ergebnis == "fehlgeschlagen")
        .count();
    let mut zeilen = vec![format!(
        "{} Testmethode(n), {} fehlgeschlagen.",
        methoden.len(),
        fehlgeschlagen
    )];
    for klasse in klassen {
        zeilen.push(format!(
            "Klasse: {} (risiko={})",
            klasse.name, klasse.risiko
        ));
        for methode in &klasse.methoden {
            zeilen.push(format!("  - {}: {}", methode.name, methode.ergebnis));
            for meldung in methode.meldungen.iter().take(5) {
                for zeile in meldung.lines() {
                    zeilen.push(format!("      {zeile}"));
                }
            }
        }
    }
    zeilen.join("\n")
}

/// Die Befunde einer ATC-Prüfung.
pub fn atc(befunde: &[crate::adt::daten::AtcBefund]) -> String {
    if befunde.is_empty() {
        return "Die ATC-Prüfung hat nichts beanstandet.".to_string();
    }
    let zeilen: Vec<String> = befunde
        .iter()
        .map(|befund| {
            let ort = match befund.zeile {
                Some(zeile) => format!(" (Zeile {zeile})"),
                None => String::new(),
            };
            format!(
                "- [P{}] {} ({}): {} — {}{ort}",
                befund.prio, befund.objekt, befund.typ, befund.pruefung, befund.nachricht
            )
        })
        .collect();
    format!("{} ATC-Befund(e):\n{}", befunde.len(), zeilen.join("\n"))
}

/// Die Kurzspeicherauszüge – nur die Kopfdaten und ein Auszug des Textes.
pub fn dumps(seite: &DumpSeite) -> String {
    if seite.dumps.is_empty() {
        return "Kein Kurzspeicherauszug vorhanden.".to_string();
    }
    let mut zeilen = Vec::new();
    for dump in &seite.dumps {
        let zeit = if dump.zeitpunkt.is_empty() {
            "Zeit unbekannt".to_string()
        } else {
            dump.zeitpunkt.clone()
        };
        let fehler = if dump.laufzeitfehler.is_empty() {
            dump.titel.clone()
        } else {
            dump.laufzeitfehler.clone()
        };
        let kategorie = if dump.kategorie.is_empty() {
            String::new()
        } else {
            format!(" ({})", dump.kategorie)
        };
        let id = if dump.id.is_empty() {
            String::new()
        } else {
            format!(" [{}]", dump.id)
        };
        zeilen.push(format!("- {zeit}{id}: {fehler}{kategorie}"));

        // Die übrigen Kopfdaten in einer Zeile, nur was da ist.
        let mut kopf = Vec::new();
        if !dump.benutzer.is_empty() {
            kopf.push(format!("Benutzer={}", dump.benutzer));
        }
        if !dump.programm.is_empty() {
            kopf.push(format!("Programm={}", dump.programm));
        }
        if !dump.exception.is_empty() {
            kopf.push(format!("Exception={}", dump.exception));
        }
        if !kopf.is_empty() {
            zeilen.push(format!("  {}", kopf.join(" · ")));
        }
        if !dump.text.is_empty() {
            // Der Auszug steht in **einer** Zeile; Zeilenumbrüche im HTML
            // würden die Liste auseinanderreißen.
            let einzeilig = dump
                .text
                .lines()
                .map(str::trim)
                .filter(|zeile| !zeile.is_empty())
                .collect::<Vec<_>>()
                .join(" · ");
            let (text, weggelassen) = kuerzen(&einzeilig, DUMP_AUSZUG);
            let rest = match weggelassen {
                Some(anzahl) => format!(" … ({anzahl} Zeichen mehr)"),
                None => String::new(),
            };
            zeilen.push(format!("  Text: {text}{rest}"));
        }
    }

    let mut text = format!(
        "{} Kurzspeicherauszug/-auszüge:\n{}",
        seite.dumps.len(),
        zeilen.join("\n")
    );
    if let Some(weiter) = seite.weiter.as_deref() {
        text.push_str(&format!(
            "\n\nWeiterblättern: `from={weiter}` mitgeben – die nächste Seite beginnt bei diesem \
             Zeitpunkt."
        ));
    }
    text
}

/// Die Kopfdaten eines einzelnen Dumps.
pub fn dump_kopf(kopf: &DumpKopf) -> String {
    let mut zeilen = vec![format!("Dump: {}", kopf.id)];
    let feld = |name: &str, wert: &str| -> Option<String> {
        if wert.is_empty() {
            None
        } else {
            Some(format!("  {name}: {wert}"))
        }
    };
    for (name, wert) in [
        ("Zeit", kopf.zeitpunkt.as_str()),
        ("Laufzeitfehler", kopf.laufzeitfehler.as_str()),
        ("Exception", kopf.exception.as_str()),
        ("Programm", kopf.programm.as_str()),
        ("Benutzer", kopf.benutzer.as_str()),
        ("Instanz", kopf.instanz.as_str()),
        ("Titel", kopf.titel.as_str()),
    ] {
        if let Some(zeile) = feld(name, wert) {
            zeilen.push(zeile);
        }
    }
    zeilen.join("\n")
}

/// Der Text eines Teils (`summary`, `formatted`) – gekürzt und mit Hinweis.
pub fn dump_teil(id: &str, teil: &str, text: &str, max_zeichen: usize) -> String {
    let inhalt = text.trim();
    if inhalt.is_empty() {
        return format!("Dump {id} hat für „{teil}“ keinen Text geliefert.");
    }
    let (gekuerzt, weggelassen) = kuerzen(inhalt, max_zeichen);
    let mut ergebnis = format!("Dump {id} – {teil}:\n{gekuerzt}");
    if let Some(anzahl) = weggelassen {
        ergebnis.push_str(&format!(
            "\n\n… {anzahl} Zeichen weggelassen (max_chars={max_zeichen})."
        ));
    }
    ergebnis
}

/// Den Rahmen eines Dump-Volltextes abstreifen.
///
/// Echte Systeme liefern den Volltext als Kasten: jede Zeile steht zwischen
/// zwei `|`, Kapitel trennt eine Reihe aus `-` oder `=`.
pub fn ohne_rahmen(text: &str) -> String {
    let mut zeilen = Vec::new();
    for zeile in text.lines() {
        let ohne = zeile.trim();
        if ohne.is_empty() {
            continue;
        }
        let innen = ohne
            .strip_prefix('|')
            .and_then(|rest| rest.strip_suffix('|'))
            .unwrap_or(ohne);
        let stampf = innen.trim();
        if !stampf.is_empty() && stampf.chars().all(|zeichen| "-=_ |".contains(zeichen)) {
            continue;
        }
        zeilen.push(innen.trim_end().to_string());
    }
    zeilen.join("\n")
}

/// Die Aufzeichnungen eines Benutzers.
pub fn aufzeichnungen(traces: &[Aufzeichnung]) -> String {
    if traces.is_empty() {
        return "Keine Aufzeichnung für diesen Benutzer gefunden.".to_string();
    }
    let zeilen: Vec<String> = traces
        .iter()
        .map(|trace| {
            let objekt = if trace.objekt.is_empty() {
                String::new()
            } else {
                format!(" ({})", trace.objekt)
            };
            format!(
                "- {}{objekt} [{}] {:.0}s — id={}",
                trace.titel, trace.zustand, trace.laufzeit, trace.id
            )
        })
        .collect();
    format!("{} Aufzeichnung(en):\n{}", traces.len(), zeilen.join("\n"))
}

/// Trefferliste und Aussagen einer Aufzeichnung.
pub fn trace_auswertung(hotspots: &[Hotspot], aussagen: &[Aussage]) -> String {
    let mut zeilen = Vec::new();
    if !aussagen.is_empty() {
        zeilen.push("Aussagen (aggregierter Aufrufbaum):".to_string());
        for aussage in aussagen.iter().take(50) {
            zeilen.push(format!(
                "  - {} — Aufrufe={}, brutto={:.1} ms",
                aussage.beschreibung, aussage.aufrufe, aussage.brutto
            ));
        }
    }
    if !hotspots.is_empty() {
        if !zeilen.is_empty() {
            zeilen.push(String::new());
        }
        zeilen.push("Trefferliste (Hot Spots):".to_string());
        let mut sortiert: Vec<&Hotspot> = hotspots.iter().collect();
        sortiert.sort_by(|a, b| {
            b.brutto
                .partial_cmp(&a.brutto)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        for hotspot in sortiert.iter().take(25) {
            zeilen.push(format!(
                "  - {} — Aufrufe={}, brutto={:.1} ms ({:.0} %)",
                hotspot.beschreibung, hotspot.aufrufe, hotspot.brutto, hotspot.anteil
            ));
        }
    }
    if zeilen.is_empty() {
        return "Die Aufzeichnung hat keine Aussagen und keine Treffer.".to_string();
    }
    zeilen.join("\n")
}

/// Die Aufträge eines Benutzers.
pub fn transporte(transporte: &[Transport]) -> String {
    if transporte.is_empty() {
        return "Kein Transportauftrag für diesen Benutzer gefunden.\nHinweis: abap_transports \
                liest den Transport Organizer über ADT. Bleibt die Liste leer, obwohl es Aufträge \
                gibt, führen abap_table oder abap_query auf E070 (Auftragskopf) und E07T (Text) \
                weiter, z. B. `SELECT trkorr, trstatus, as4user FROM e070`."
            .to_string();
    }
    let mut zeilen = Vec::new();
    let mut letzte_art = "";
    for transport in transporte {
        if transport.art != letzte_art {
            zeilen.push(format!("{}:", transport.art));
            letzte_art = &transport.art;
        }
        zeilen.push(format!(
            "  - {} [{}] {} (Ziel {}, Inhaber {})",
            transport.nummer,
            transport.status,
            transport.beschreibung,
            transport.ziel,
            transport.inhaber
        ));
    }
    format!(
        "{} Auftrag/Aufträge:\n{}",
        transporte.len(),
        zeilen.join("\n")
    )
}

/// Ein Auftrag mit Aufgaben und Objekten.
pub fn transportdetails(detail: &Transportdetail) -> String {
    let objekte = |objekte: &[Auftragsobjekt]| -> Vec<String> {
        objekte
            .iter()
            .map(|objekt| format!("{} ({})", objekt.name, objekt.typ))
            .collect()
    };

    let mut zeilen = vec![
        format!("Transport: {}", detail.nummer),
        format!("Beschreibung: {}", detail.beschreibung),
        format!("Status: {}", detail.status),
        format!("Inhaber: {}", detail.inhaber),
    ];
    if !detail.objekte.is_empty() {
        zeilen.push("Objekte:".to_string());
        for objekt in objekte(&detail.objekte) {
            zeilen.push(format!("  - {objekt}"));
        }
    }
    if !detail.aufgaben.is_empty() {
        zeilen.push("Aufgaben:".to_string());
        for aufgabe in &detail.aufgaben {
            zeilen.push(format!("  {}: {}", aufgabe.nummer, aufgabe.beschreibung));
            for objekt in objekte(&aufgabe.objekte) {
                zeilen.push(format!("    - {objekt}"));
            }
        }
    }
    zeilen.join("\n")
}

/// Die Textelemente eines Objekts.
pub fn textelemente(elemente: &[Textelement], kategorie: &str, programm: &str) -> String {
    if elemente.is_empty() {
        return format!("Keine Textelemente der Art „{kategorie}“ für {programm} gefunden.");
    }
    let zeilen: Vec<String> = elemente
        .iter()
        .map(|element| {
            let grenze = match element.max_laenge {
                Some(max) => format!(" (max {max})"),
                None => String::new(),
            };
            format!("- {} = {}{grenze}", element.id, element.text)
        })
        .collect();
    format!(
        "{} Textelement(e) der Art „{kategorie}“ für {programm}:\n{}",
        elemente.len(),
        zeilen.join("\n")
    )
}

// ------------------------------------------------- Schreiben (Teil 2)

/// Der Hinweis, wenn „schreiben“ für ein System aus ist (Aufgabe 08).
///
/// Wird **vor** jeder Anfrage an SAP geantwortet.
pub fn schreiben_aus(system: &str) -> String {
    format!(
        "Schreiben ist für {system} aus – im quiver-Fenster unter Tools → {TITEL} → Systeme → \
         {system} ‚schreiben‘ einschalten."
    )
}

/// Der Hinweis, wenn „Ausführen“ für ein System aus ist (Paket A2).
///
/// Wird **vor** jeder Anfrage an SAP geantwortet. Der Schalter hängt nicht an
/// „schreiben“: `abap_classrun` führt fremden Code aus, auch wenn niemand
/// Quelltext schreiben darf.
pub fn ausfuehren_aus(system: &str) -> String {
    format!(
        "Ausführen ist für {system} aus – im quiver-Fenster unter Tools → {TITEL} → Systeme → \
         {system} ‚Ausführen erlauben‘ einschalten. Der Schalter ‚Schreiben erlauben‘ genügt \
         dafür nicht; abap_classrun führt eigenen ABAP-Code mit den Rechten des Benutzers aus."
    )
}

/// Die Ablehnung eines Objekts außerhalb des Kundennamensraums.
pub fn namensraum(name: &str) -> String {
    format!(
        "„{name}“ liegt nicht im Kundennamensraum. Geschrieben, angelegt und gesperrt werden nur \
         Objekte mit Z*, Y* oder /…/ im Namen – SAP-Standard und fremde Namensräume bleiben \
         unberührt."
    )
}

/// `abap_classrun`: die Ausgabe des Laufs, unverändert und gekürzt.
///
/// Die Ausgabe ist das Ergebnis (`out->write( … )`), darum steht sie ohne
/// Umschweife im Text. Ein Kürzungshinweis steht **vorn**, damit die Ausgabe
/// nicht für vollständig gehalten wird.
pub fn klassenlauf(name: &str, ausgabe: &str, max_zeichen: usize) -> String {
    let zeichen = ausgabe.chars().count();
    let (gekuerzt, weggelassen) = kuerzen(ausgabe, max_zeichen);
    let mut text = format!("Ausgabe von {name}:");
    if zeichen == 0 {
        text.push_str(
            "\n(keine) – die Klasse ist gelaufen, hat aber nichts mit `out->write( )` ausgegeben.",
        );
        return text;
    }
    if let Some(weggelassen) = weggelassen {
        text.push_str(&format!(
            "\nGEKÜRZT: nur {} von {zeichen} Zeichen (max_chars={max_zeichen}), {weggelassen} \
             Zeichen fehlen.",
            gekuerzt.chars().count()
        ));
    }
    text.push('\n');
    text.push_str(&gekuerzt);
    text
}

/// `abap_lock`: Handle, Objekt, Transport und der Hinweis zum Freigeben.
pub fn sperre(objekt: &str, url: &str, sperre: &Sperre) -> String {
    let mut text = format!(
        "{objekt} ist gesperrt ({url}).\nLock-Handle: {}",
        sperre.handle
    );
    if sperre.lokal || sperre.auftrag.trim().is_empty() {
        text.push_str("\nTransport: nicht nötig (lokales Objekt).");
    } else {
        text.push_str(&format!(
            "\nTransport: {} – beim Schreiben als `transport` mitgeben.",
            sperre.auftrag
        ));
    }
    text.push_str(
        "\nFür abap_write als `lockHandle` mitgeben oder mit abap_unlock freigeben – der Handle \
         gilt nur in dieser Sitzung.",
    );
    text
}

/// `abap_unlock`: die Sperre ist weg.
pub fn entsperrt(objekt: &str, url: &str) -> String {
    format!("{objekt} ist freigegeben ({url}).")
}

/// `abap_write`: was geschrieben wurde und was mit der Sperre passiert ist.
pub fn geschrieben(name: &str, zeichen: usize, freigegeben: bool) -> String {
    geschrieben_teil(&Geschrieben {
        name,
        zeichen,
        freigegeben,
        ..Geschrieben::default()
    })
}

/// Was `abap_write` in einem Aufruf geschrieben hat.
#[derive(Debug, Clone, Default)]
pub struct Geschrieben<'a> {
    pub name: &'a str,
    /// ADT-Name des Includes; `None` heißt Hauptquelle.
    pub include: Option<&'a str>,
    pub zeichen: usize,
    pub freigegeben: bool,
    /// Das Include gab es nicht und wurde in diesem Aufruf angelegt.
    pub angelegt: bool,
    /// Der Quelltext ist leer – das Include bleibt stehen.
    pub leer: bool,
    /// Die Funktionsgruppe, zu der das Include gehört (`L<fugr>…`); dann ging
    /// der `PUT` über `/sap/bc/adt/functions/groups/…` (Vorgabe 4).
    pub funktionsgruppe: Option<String>,
    /// Der Auftrag, der als `corrNr` mitging.
    pub auftrag: Option<&'a str>,
}

/// `abap_write` mit Include, Sperre und Auftrag.
pub fn geschrieben_teil(was: &Geschrieben<'_>) -> String {
    let sperre = if was.freigegeben {
        "Lock freigegeben"
    } else {
        "Lock bleibt"
    };
    let ziel = match was.include {
        Some(art) => format!("{} (Include {art})", was.name),
        None => was.name.to_string(),
    };
    let mut text = format!(
        "Quelltext geschrieben: {ziel} ({} Zeichen). {sperre}.",
        was.zeichen
    );
    if let Some(auftrag) = was.auftrag {
        text.push_str(&format!("\nTransport: {auftrag}."));
    }
    if was.angelegt {
        text.push_str("\nDas Include gab es noch nicht und wurde angelegt.");
    }
    if was.leer {
        text.push_str(
            "\nDer Quelltext ist leer: ADT kann ein Include nicht löschen, es bleibt leer stehen.",
        );
    }
    if let Some(gruppe) = &was.funktionsgruppe {
        text.push_str(&format!(
            "\nDas Include gehört zur Funktionsgruppe {gruppe}: gesperrt und geschrieben wurde \
             über /sap/bc/adt/functions/groups/{}/includes/… – gelesen wird weiter über \
             /sap/bc/adt/programs/includes/…",
            gruppe.to_lowercase()
        ));
    }
    text.push_str("\nMit abap_activate aktivieren.");
    text
}

/// Was `abap_delete` gelöscht hat.
#[derive(Debug, Clone)]
pub struct Geloescht<'a> {
    pub name: &'a str,
    /// ADT-Typ, z. B. `CLAS/OC`; leer, wenn SAP keinen nennt.
    pub typ: &'a str,
    pub url: &'a str,
    /// Der Auftrag, der als `corrNr` mitging.
    pub auftrag: Option<&'a str>,
    /// Der vor dem Löschen gelesene Quelltext.
    pub quelle: Option<&'a str>,
    /// Wurde ein Backup verlangt? Trennt „nicht verlangt“ von „nicht möglich“.
    pub backup: bool,
    /// Konnte TADIR nicht geprüft werden, obwohl SAP das Löschen bestätigt hat?
    /// Dann ist das Löschen trotzdem ein Erfolg – mit diesem Hinweis.
    pub pruefung: Option<&'a str>,
}

/// `abap_delete`: was weg ist, womit es belegt ist und die gesicherte Quelle.
///
/// Gelöscht ist gelöscht – darum steht der Quelltext, den `backup` gelesen hat,
/// mit in der Antwort. Er ist das Einzige, was von dem Objekt übrig bleibt.
pub fn geloescht(was: &Geloescht<'_>) -> String {
    let typ = if was.typ.is_empty() {
        String::new()
    } else {
        format!(" ({})", was.typ)
    };
    let mut text = format!("{}{typ} ist gelöscht ({}).", was.name, was.url);
    let paket = was.typ.to_ascii_uppercase().starts_with("DEVC");
    match was.pruefung {
        None if paket => text.push_str(" TDEVC bestätigt: kein Eintrag mehr."),
        None => text.push_str(" TADIR bestätigt: DELFLAG = 'X' oder kein Eintrag mehr."),
        // Die Prüfung ließ sich nicht ausführen; das Löschen selbst hat SAP
        // mit 2xx bestätigt. Ein Erfolg darf nie als Fehler zurückkommen.
        Some(grund) => {
            let quelle = if paket { "TDEVC" } else { "TADIR" };
            text.push_str(&format!("\nPrüfung über {quelle} nicht möglich: {grund}"));
        }
    }
    if let Some(auftrag) = was.auftrag {
        text.push_str(&format!("\nTransport: {auftrag}."));
    }
    match (was.quelle, was.backup) {
        (Some(quelle), _) => text.push_str(&format!(
            "\nQuelltext vor dem Löschen gesichert ({} Zeichen):\n--- Anfang ---\n{quelle}\n--- \
             Ende ---",
            quelle.chars().count()
        )),
        // Kein Quelltext: Nachrichtenklassen, Pakete und Funktionsgruppen
        // haben keine Quelle, die dieser Weg lesen könnte.
        (None, true) => text.push_str(
            "\nZur Sicherung gelesen: zu diesem Objekt gibt es keinen Quelltext, es war also \
             nichts zu sichern.",
        ),
        (None, false) => text.push_str("\nKein Quelltext gesichert (`backup: false`)."),
    }
    text
}

/// `abap_read`: die Klasse hat dieses Include nicht (Vorgabe B2).
pub fn kein_include(name: &str, include: &str) -> String {
    format!(
        "{name} hat kein Include {include} – es ist nicht angelegt oder noch leer. Lesbar sind \
         {}. Ohne `include` liest abap_read den Hauptquelltext.",
        crate::teile::namen()
    )
}

/// `abap_activate`: Erfolg und Meldungen (Typ, Zeile, Text), höchstens 50.
pub fn aktivierung(name: &str, ergebnis: &Aktivierung) -> String {
    let mut text = if ergebnis.erfolg {
        format!("{name} ist aktiviert.")
    } else {
        format!("Aktivierung von {name} nicht erfolgreich.")
    };
    if ergebnis.inaktiv > 0 {
        text.push_str(&format!(
            "\nAchtung: {} Objekt(e) blieben inaktiv.",
            ergebnis.inaktiv
        ));
    }
    if !ergebnis.meldungen.is_empty() {
        let gezeigt: Vec<String> = ergebnis
            .meldungen
            .iter()
            .take(50)
            .map(|meldung| {
                let art = if meldung.art.is_empty() {
                    "?"
                } else {
                    meldung.art.as_str()
                };
                let zeile = match meldung.zeile {
                    Some(zeile) => format!("Zeile {zeile}"),
                    None => "ohne Zeile".to_string(),
                };
                format!("- [{art}] {zeile}: {}", meldung.text)
            })
            .collect();
        text.push_str(&format!(
            "\nMeldungen ({}):\n{}",
            ergebnis.meldungen.len(),
            gezeigt.join("\n")
        ));
        if ergebnis.meldungen.len() > gezeigt.len() {
            text.push_str(&format!(
                "\n… {} weitere Meldung(en) nicht gezeigt.",
                ergebnis.meldungen.len() - gezeigt.len()
            ));
        }
    }
    text
}

/// `abap_activate` für eine Funktionsgruppe: was mitaktiviert wurde, was
/// weiter inaktiv blieb und was fremde Hand inaktiv hält.
pub fn aktivierung_mehrere(
    name: &str,
    ergebnis: &Aktivierung,
    mitaktiviert: &[String],
    weiter_inaktiv: &[String],
    fremde_inaktiv: &[String],
) -> String {
    let mut text = aktivierung(name, ergebnis);
    if !mitaktiviert.is_empty() {
        text.push_str(&format!("\nmitaktiviert: {}", mitaktiviert.join(", ")));
    }
    if !weiter_inaktiv.is_empty() {
        text.push_str(&format!("\nweiter inaktiv: {}", weiter_inaktiv.join(", ")));
    }
    if !fremde_inaktiv.is_empty() {
        text.push_str(&format!(
            "\nvon anderer Hand inaktiv (nicht aktiviert): {}",
            fremde_inaktiv.join(", ")
        ));
    }
    text
}

/// `abap_create_object`: die Adresse des neuen Objekts.
pub fn neues_objekt(typ: &str, name: &str, paket: &str, url: &str) -> String {
    if typ == "TTYP/DA" {
        return format!(
            "{typ} {name} in {paket} angelegt: {url}\nSAP übernimmt beim Anlegen keinen Inhalt \
             (der Zeilentyp ist CHAR1). Jetzt mit abap_ddic_get das XML holen, Zeilentyp, \
             Zugriff und Schlüssel setzen und mit abap_ddic_put schreiben – das aktiviert auch."
        );
    }
    format!(
        "{typ} {name} in {paket} angelegt: {url}\nMit abap_write den Quelltext schreiben und \
         danach mit abap_activate aktivieren."
    )
}

/// `abap_create_object` für einen Funktionsbaustein: Gruppe, Adresse und die
/// zwei Stolperfalle des FB-Kopfes, die die Vorgabe nennt.
pub fn neuer_funktionsbaustein(name: &str, gruppe: &str, url: &str) -> String {
    format!(
        "FUGR/FF {name} in der Funktionsgruppe {gruppe} angelegt: {url}\nDer Quelltext geht mit \
         abap_write an `/sap/bc/adt/functions/groups/{}/fmodules/…`, aktiviert wird mit \
         abap_activate. Im FB-Kopf steht `CHANGING` vor `TABLES`, und `LIKE` geht, `STRUCTURE` \
         wird abgelehnt.",
        gruppe.to_lowercase()
    )
}

/// `abap_create_object` für ein Include einer Funktionsgruppe.
pub fn neues_fugr_include(name: &str, gruppe: &str, url: &str) -> String {
    format!(
        "FUGR/I {name} in der Funktionsgruppe {gruppe} angelegt: {url}\nSAP hat `INCLUDE {}.` ans \
         Ende des Rahmenprogramms `SAPL{}` gehängt, das Rahmenprogramm ist jetzt inaktiv. Den \
         Quelltext mit abap_write unter diesem Namen schreiben; abap_activate auf die Gruppe \
         aktiviert Include und Rahmenprogramm in einem Aufruf.",
        name.to_lowercase(),
        gruppe.to_uppercase()
    )
}

/// Was `abap_package_create` angelegt hat.
#[derive(Debug, Clone)]
pub struct PaketAngelegt<'a> {
    pub name: &'a str,
    pub oberpaket: &'a str,
    /// `development` oder `main`.
    pub art: &'a str,
    pub komponente: &'a str,
    /// Leer bei lokalen Paketen.
    pub schicht: &'a str,
    pub lokal: bool,
    /// `recordChanges` im Rumpf.
    pub aufzeichnen: bool,
    pub url: &'a str,
    /// Der Auftrag, der als `corrNr` mitging.
    pub auftrag: Option<&'a str>,
}

/// `abap_package_create`: das neue Paket und was daran hängt.
pub fn paket_angelegt(was: &PaketAngelegt<'_>) -> String {
    let mut text = format!(
        "Paket {} in {} angelegt ({}): {}",
        was.name, was.oberpaket, was.art, was.url
    );
    if was.lokal {
        text.push_str(&format!(
            "\nLokales Paket: Softwarekomponente {}, keine Transportschicht, keine \
             Änderungsaufzeichnung – es wird nicht transportiert.",
            was.komponente
        ));
    } else {
        text.push_str(&format!(
            "\nSoftwarekomponente {}, Transportschicht {}.",
            was.komponente,
            if was.schicht.is_empty() {
                "keine"
            } else {
                was.schicht
            }
        ));
        if was.aufzeichnen {
            text.push_str(" Änderungen werden aufgezeichnet (recordChanges=true).");
        }
    }
    if let Some(auftrag) = was.auftrag.filter(|auftrag| !auftrag.trim().is_empty()) {
        text.push_str(&format!("\nTransport: {auftrag}."));
    }
    if was.art == "main" {
        text.push_str(
            "\nEin Hauptpaket nimmt nur Unterpakete auf; Objekte gehören in ein \
             Entwicklungspaket.",
        );
    }
    text.push_str(&format!(
        "\nMit abap_create_object und `parentName: \"{}\"` Objekte darin anlegen.",
        was.name
    ));
    text
}

/// Was `abap_change_package` verschoben hat.
#[derive(Debug, Clone)]
pub struct PaketGewechselt<'a> {
    pub name: &'a str,
    pub altes_paket: &'a str,
    pub neues_paket: &'a str,
    pub url: &'a str,
    /// Der Auftrag, der in den Entwurf gesetzt wurde.
    pub auftrag: Option<&'a str>,
    /// Wie viele `newPackage`-Werte in den Entwurf gesetzt wurden.
    pub pakete: usize,
    /// Gab es im Entwurf einen Platz für den Auftrag?
    pub transport_gesetzt: bool,
}

/// `abap_change_package`: das Objekt ist umgehängt, belegt durch TADIR.
pub fn paket_gewechselt(was: &PaketGewechselt<'_>) -> String {
    let mut text = format!(
        "{} ist von {} nach {} gewechselt ({}) – TADIR bestätigt: DEVCLASS = {}.",
        was.name, was.altes_paket, was.neues_paket, was.url, was.neues_paket
    );
    match was.auftrag {
        Some(auftrag) if was.transport_gesetzt => {
            text.push_str(&format!("\nTransport: {auftrag}."));
        }
        Some(auftrag) => text.push_str(&format!(
            "\nAchtung: der Auftrag {auftrag} ließ sich im Entwurf von SAP nicht unterbringen – \
             bitte in der SE03 prüfen, ob das Objekt im richtigen Auftrag liegt."
        )),
        None => {}
    }
    if was.pakete > 1 {
        text.push_str(&format!(
            "\nBeide Angaben im Entwurf ({}) zeigen jetzt auf das Zielpaket.",
            was.pakete
        ));
    }
    text
}

/// `abap_set_text_elements`: wie viele Elemente geschrieben wurden.
pub fn textelemente_geschrieben(
    name: &str,
    kategorie: &str,
    anzahl: usize,
    freigegeben: bool,
) -> String {
    let sperre = if freigegeben {
        "Lock freigegeben"
    } else {
        "Lock bleibt"
    };
    format!("{anzahl} Textelement(e) der Art „{kategorie}“ für {name} geschrieben. {sperre}.")
}

/// `abap_ddic_get`: das XML einer Domäne oder eines Datenelements.
///
/// Der Kürzungshinweis steht **vorn** (wie bei [`quelltext`]): das XML ist die
/// Vorlage für `abap_ddic_put`, und wer eine gekürzte Vorlage zurückschreibt,
/// schreibt ein halbes Objekt.
pub fn ddic_get(name: &str, art: &str, url: &str, xml: &str, max_zeichen: usize) -> String {
    let (gekuerzt, weggelassen) = kuerzen(xml, max_zeichen);
    let mut text = format!("{name} ({art}, {url}, {} Zeichen):", xml.chars().count());
    if let Some(weggelassen) = weggelassen {
        text.push_str(&format!(
            "\nGEKÜRZT: nur {} von {} Zeichen (max_chars={max_zeichen}), {weggelassen} Zeichen \
             fehlen – so ist das XML **keine** gültige Vorlage für abap_ddic_put.",
            gekuerzt.chars().count(),
            xml.chars().count()
        ));
    }
    text.push('\n');
    text.push_str(&gekuerzt);
    text
}

/// Was `abap_ddic_put` geschrieben hat.
#[derive(Debug, Clone)]
pub struct DdicGeschrieben<'a> {
    pub name: &'a str,
    /// ADT-Kennung, z. B. `DOMA/DD`.
    pub art: &'a str,
    pub url: &'a str,
    /// Länge des übergebenen XML in Zeichen.
    pub zeichen: usize,
    /// Wurde die selbst geholte Sperre wieder freigegeben?
    pub freigegeben: bool,
    /// Der Auftrag, der als `corrNr` mitging.
    pub auftrag: Option<&'a str>,
    /// Das Ergebnis der Aktivierung, falls sie lief.
    pub aktivierung: Option<&'a Aktivierung>,
    /// Warum die Aktivierung nicht lief (dann ist das Objekt nur geschrieben).
    pub aktivierungsfehler: Option<&'a str>,
}

/// `abap_ddic_put`: geschrieben, aktiviert und mit welchem Auftrag.
pub fn ddic_geschrieben(was: &DdicGeschrieben<'_>) -> String {
    let sperre = if was.freigegeben {
        "Lock freigegeben"
    } else {
        "Lock bleibt"
    };
    let mut text = format!(
        "{} ({}) geschrieben: {} ({} Zeichen). {sperre}.",
        was.name, was.art, was.url, was.zeichen
    );
    if let Some(auftrag) = was.auftrag {
        text.push_str(&format!("\nTransport: {auftrag}."));
    }
    match (was.aktivierung, was.aktivierungsfehler) {
        (Some(ergebnis), _) => {
            text.push('\n');
            text.push_str(&aktivierung(was.name, ergebnis));
        }
        (None, Some(fehler)) => text.push_str(&format!(
            "\nAktivierung nicht möglich: {fehler}\nDas XML ist geschrieben, aber noch nicht \
             aktiv – bitte mit abap_activate nachholen."
        )),
        (None, None) => {}
    }
    text
}

/// `abap_messageclass_read`: die Nachrichten einer Nachrichtenklasse.
pub fn meldungsklasse(klasse: &Meldungsklasse) -> String {
    let mut text = format!("Nachrichtenklasse {}", klasse.name);
    if !klasse.beschreibung.is_empty() {
        text.push_str(&format!(" – {}", klasse.beschreibung));
    }
    text.push_str(&format!(
        " (MSAG/N{}, {} Nachricht(en)):",
        if klasse.paket.is_empty() {
            String::new()
        } else {
            format!(", {}", klasse.paket)
        },
        klasse.nachrichten.len()
    ));
    if klasse.nachrichten.is_empty() {
        text.push_str("\n(keine) – die Klasse hat noch keine Nachricht.");
        return text;
    }
    for nachricht in &klasse.nachrichten {
        text.push_str(&format!(
            "\n  {}  {}{}",
            nachricht.nummer,
            nachricht.text,
            if nachricht.selbsterklaerend {
                "  [selbsterklärend]"
            } else {
                ""
            }
        ));
    }
    text
}

/// `abap_messageclass_read`/`abap_messages_set`: die Klasse gibt es nicht.
pub fn meldungsklasse_fehlt(name: &str) -> String {
    format!(
        "Die Nachrichtenklasse {name} gibt es in diesem System nicht (ADT meldet „nicht \
         gefunden“). Mit abap_messageclass_create anlegen – nötig sind Name, Paket und \
         Beschreibung."
    )
}

/// `abap_messageclass_create`: die Adresse der neuen Nachrichtenklasse.
pub fn meldungsklasse_angelegt(name: &str, paket: &str, url: &str) -> String {
    format!(
        "Nachrichtenklasse {name} (MSAG/N) in {paket} angelegt: {url}\nMit abap_messages_set \
         Nachrichten anlegen oder ändern; ein Wechsel der Sitzung ist dafür nötig, das Werkzeug \
         macht ihn selbst."
    )
}

/// `abap_messages_set`: was gesetzt wurde und was `PUT` nicht kann.
pub fn meldungen_gesetzt(
    name: &str,
    nachrichten: &[Nachricht],
    freigegeben: bool,
    auftrag: Option<&str>,
) -> String {
    let sperre = if freigegeben {
        "Lock freigegeben"
    } else {
        "Lock bleibt"
    };
    let nummern: Vec<&str> = nachrichten
        .iter()
        .map(|nachricht| nachricht.nummer.as_str())
        .collect();
    let mut text = format!(
        "{} Nachricht(en) von {name} gesetzt: {}. {sperre}.",
        nachrichten.len(),
        nummern.join(", ")
    );
    if let Some(auftrag) = auftrag {
        text.push_str(&format!("\nTransport: {auftrag}."));
    }
    text.push_str(
        "\nEin PUT ändert und ergänzt nur: fehlende Nachrichten bleiben im System stehen. \
         Einzelne Nachrichten löscht dieses Werkzeug nicht (ADT lehnt das mit „invalid lock \
         handle“ ab) – löschen geht nur in der SE91.",
    );
    text
}

/// `abap_enhancement_read`: eine BAdI-Implementierung (Punkt 14).
///
/// Erkennt der Leser die Antwortform nicht, steht der Rohtext (gekürzt, mit
/// dem Hinweis **vorn**) darunter – eine Auskunft ist besser als ein Fehler.
pub fn erweiterung(
    name: &str,
    url: &str,
    daten: &Erweiterung,
    roh: &str,
    max_zeichen: usize,
) -> String {
    let mut kopf = name.to_string();
    let mut zusatz: Vec<String> = Vec::new();
    if !daten.typ.is_empty() {
        zusatz.push(daten.typ.clone());
    }
    if !daten.paket.is_empty() {
        zusatz.push(daten.paket.clone());
    }
    zusatz.push(match daten.aktiv {
        Some(true) => "aktiv".to_string(),
        Some(false) => "inaktiv".to_string(),
        None => "aktiv: keine Angabe".to_string(),
    });
    kopf.push_str(&format!(" ({}, {url})", zusatz.join(", ")));
    if !daten.beschreibung.is_empty() {
        kopf.push_str(&format!(" – {}", daten.beschreibung));
    }

    let mut text = format!("BAdI-Implementierung {kopf}");
    let feld = |wert: &str| {
        if wert.is_empty() {
            "(keine Angabe im XML)".to_string()
        } else {
            wert.to_string()
        }
    };
    text.push_str(&format!(
        "\n  BAdI-Definition: {}",
        feld(&daten.badi_definition)
    ));
    let klasse = if daten.klasse_url.is_empty() {
        feld(&daten.klasse)
    } else {
        format!("{} ({})", feld(&daten.klasse), daten.klasse_url)
    };
    text.push_str(&format!("\n  Implementierende Klasse: {klasse}"));
    let filter: Vec<String> = daten
        .filter
        .iter()
        .map(|filter| {
            if filter.name.is_empty() {
                filter.wert.clone()
            } else {
                format!("{} = {}", filter.name, filter.wert)
            }
        })
        .collect();
    if filter.is_empty() {
        text.push_str("\n  Filter: (keine)");
    } else {
        text.push_str(&format!("\n  Filter: {}", filter.join(", ")));
    }

    if daten.unbekannt() {
        let (gekuerzt, weggelassen) = kuerzen(roh, max_zeichen);
        text.push_str("\nDie Antwortform ist unbekannt – keines der Felder war zu erkennen.");
        if let Some(weggelassen) = weggelassen {
            text.push_str(&format!(
                "\nGEKÜRZT: nur {} von {} Zeichen (max_chars={max_zeichen}), {weggelassen} \
                 Zeichen fehlen.",
                gekuerzt.chars().count(),
                roh.chars().count()
            ));
        }
        text.push_str("\nRohtext der Antwort:\n");
        text.push_str(&gekuerzt);
    }

    text.push_str(
        "\nNur lesen: ADT kann eine BAdI-Implementierung nicht ändern – ein POST auf \
         /sap/bc/adt/enhancements/enhoxhb hinterlässt einen leeren TADIR-Eintrag. Anlegen und \
         Ändern geht in der SE19.",
    );
    text
}

/// `abap_table_settings`: die technischen Einstellungen einer Tabelle
/// (Punkt 16).
///
/// Erkennt der Leser die Antwortform nicht, steht der Rohtext (gekürzt, mit
/// dem Hinweis **vorn**) darunter: eine Auskunft ist besser als ein Fehler,
/// und der Agent kann selbst nachsehen, was das System geschickt hat.
pub fn tabelleneinstellungen(
    daten: &Tabelleneinstellungen,
    url: &str,
    roh: &str,
    max_zeichen: usize,
) -> String {
    let leer = |wert: &str| {
        if wert.is_empty() {
            "(keine Angabe im XML)".to_string()
        } else {
            wert.to_string()
        }
    };
    let speicherart = match daten.speicherart.trim().to_ascii_uppercase().as_str() {
        "C" => "Column Store".to_string(),
        "R" => "Row Store".to_string(),
        "" => "nicht festgelegt".to_string(),
        sonst => sonst.to_string(),
    };
    let protokollierung = match daten.protokollierung.trim().to_ascii_lowercase().as_str() {
        "true" | "x" => "an".to_string(),
        "false" => "aus".to_string(),
        "" => "(keine Angabe im XML)".to_string(),
        sonst => sonst.to_string(),
    };
    let mut text = format!(
        "Technische Einstellungen von {} ({url}):\n  Datenart: {}\n  Größenkategorie: {}\n  \
         Pufferung: {}\n  Speicherart: {speicherart}\n  Protokollierung: {protokollierung}",
        daten.name,
        leer(&daten.datenart),
        leer(&daten.groessenkategorie),
        leer(&daten.pufferung)
    );

    if daten.unbekannt() {
        let (gekuerzt, weggelassen) = kuerzen(roh, max_zeichen);
        text.push_str("\nDie Antwortform ist unbekannt – keines der Felder war zu erkennen.");
        if let Some(weggelassen) = weggelassen {
            text.push_str(&format!(
                "\nGEKÜRZT: nur {} von {} Zeichen (max_chars={max_zeichen}), {weggelassen} \
                 Zeichen fehlen.",
                gekuerzt.chars().count(),
                roh.chars().count()
            ));
        }
        text.push_str("\nRohtext der Antwort:\n");
        text.push_str(&gekuerzt);
    }

    text.push_str(
        "\nNur lesen: dieselben Werte stehen in der SE11 unter „Technische Einstellungen“ – \
         ändern lassen sie sich dort (dieses Werkzeug schreibt nicht).",
    );
    text
}

/// `abap_bsp_read`: die Ordnerliste einer UI5-App (Punkt 17).
///
/// Ist die Antwort keine erkennbare Liste, steht der Rohtext (gekürzt, Hinweis
/// **vorn**) darunter.
pub fn bsp_liste(
    app: &str,
    url: &str,
    eintraege: &[String],
    roh: &str,
    max_zeichen: usize,
) -> String {
    let mut text = format!(
        "UI5-BSP-App {app} ({url}, {} Eintrag/Einträge):",
        eintraege.len()
    );
    if eintraege.is_empty() {
        let (gekuerzt, weggelassen) = kuerzen(roh, max_zeichen);
        text.push_str(
            "\nKeine Ordnerliste zu erkennen – die Antwort kam in einer unbekannten Form.",
        );
        if let Some(weggelassen) = weggelassen {
            text.push_str(&format!(
                "\nGEKÜRZT: nur {} von {} Zeichen (max_chars={max_zeichen}), {weggelassen} \
                 Zeichen fehlen.",
                gekuerzt.chars().count(),
                roh.chars().count()
            ));
        }
        text.push_str("\nRohtext der Antwort:\n");
        text.push_str(&gekuerzt);
    } else {
        for eintrag in eintraege {
            text.push_str(&format!("\n  {eintrag}"));
        }
        text.push_str(
            "\nEine Datei lesen: dasselbe Werkzeug mit `path` (Ordner mit `/`, z. B. \
             `webapp/Component.js`).",
        );
    }
    text.push_str("\nNur lesen: der Ablagedienst ist über ADT nur lesbar.");
    text
}

/// `abap_bsp_read`: eine Datei aus einer UI5-App (Punkt 17).
///
/// Der Inhalt wird **nicht** umgeschrieben (eine `.js`- oder `.xml`-Datei ist
/// kein HTML); gekürzt wird mit dem Hinweis **vorn**.
pub fn bsp_datei(app: &str, pfad: &str, url: &str, inhalt: &str, max_zeichen: usize) -> String {
    let (gekuerzt, weggelassen) = kuerzen(inhalt, max_zeichen);
    let mut text = format!(
        "Datei {pfad} aus UI5-BSP-App {app} ({url}, {} Zeichen, {} Zeile(n)):",
        inhalt.chars().count(),
        inhalt.lines().count()
    );
    if let Some(weggelassen) = weggelassen {
        text.push_str(&format!(
            "\nGEKÜRZT: nur {} von {} Zeichen (max_chars={max_zeichen}), {weggelassen} Zeichen \
             fehlen – der Ausschnitt ist unvollständig.",
            gekuerzt.chars().count(),
            inhalt.chars().count()
        ));
    }
    text.push('\n');
    text.push_str(&gekuerzt);
    text
}

/// `abap_adt_get`: ein allgemeiner lesender ADT-Aufruf (Punkt 18).
///
/// Der Kürzungshinweis steht **vorn** und nennt die Gesamtlänge – wer nur den
/// Anfang sieht, soll nicht glauben, das sei die ganze Antwort.
pub fn adt_get(
    pfad: &str,
    abfrage: &[(String, String)],
    inhalt: &str,
    max_zeichen: usize,
) -> String {
    let zusatz: Vec<String> = abfrage
        .iter()
        .map(|(name, wert)| format!("{name}={wert}"))
        .collect();
    let adresse = if zusatz.is_empty() {
        pfad.to_string()
    } else {
        format!("{pfad}?{}", zusatz.join("&"))
    };
    let (gekuerzt, weggelassen) = kuerzen(inhalt, max_zeichen);
    let mut text = format!(
        "GET {adresse} ({} Zeichen, {} Zeile(n)):",
        inhalt.chars().count(),
        inhalt.lines().count()
    );
    if let Some(weggelassen) = weggelassen {
        text.push_str(&format!(
            "\nGEKÜRZT: nur {} von {} Zeichen (max_chars={max_zeichen}), {weggelassen} Zeichen \
             fehlen – die Antwort ist unvollständig.",
            gekuerzt.chars().count(),
            inhalt.chars().count()
        ));
    }
    text.push('\n');
    text.push_str(&gekuerzt);
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adt::daten::{
        AtcBefund, Aufgabe, Auftragsobjekt, Dump, Include, Objekt, Testmethode,
    };
    use crate::systeme::System;

    fn system() -> System {
        System {
            name: "dev-100".into(),
            benutzer: "DEVELOPER".into(),
            url: "https://sap.example.test:44300".into(),
            mandant: "100".into(),
            sprache: "DE".into(),
            passwort: "geheim-4711".into(),
            zertifikat_pruefen: true,
            zertifikat_warnung: None,
            schreiben: false,
            ausfuehren: false,
            ca_zertifikat: None,
            quellordner: None,
            hindernis: None,
        }
    }

    #[test]
    fn status_nennt_die_systeme_ohne_passwort() {
        let text = status(&[system()]);
        assert!(text.starts_with("1 SAP-System(e):"), "{text}");
        assert!(text.contains("dev-100"), "{text}");
        assert!(text.contains("Mandant 100"), "{text}");
        assert!(text.contains("Schreiben aus"), "{text}");
        assert!(text.contains("verifyCertificate: true"), "{text}");
        assert!(!text.contains("geheim-4711"), "{text}");
        assert_eq!(status(&[]), "Kein SAP-System eingerichtet.");
    }

    /// Ein gesperrtes System fällt nicht aus der Liste: es steht mit Grund und
    /// Abhilfe da, die anderen bleiben nutzbar.
    #[test]
    fn status_zeigt_ein_gesperrtes_system_mit_grund_und_abhilfe() {
        let mut gesperrt = system();
        gesperrt.name = "alt-100".into();
        gesperrt.url = "http://10.0.0.5:8000".into();
        gesperrt.hindernis = Some(
            "Die Adresse „http://10.0.0.5:8000“ muss mit https:// beginnen. Ohne Verschlüsselung \
             sind nur 127.0.0.1, localhost und [::1] erlaubt; für einen anderen Host bitte im \
             quiver-Fenster das Feld „Unverschlüsselt erlauben“ einschalten (Standard: aus)."
                .to_string(),
        );

        let text = status(&[system(), gesperrt]);
        assert!(text.starts_with("2 SAP-System(e):"), "{text}");
        assert!(text.contains("dev-100"), "{text}");
        assert!(text.contains("alt-100"), "{text}");
        assert!(text.contains("Gesperrt: Die Adresse"), "{text}");
        assert!(text.contains("So beheben:"), "{text}");
        assert!(text.contains("Unverschlüsselt erlauben"), "{text}");
        assert!(text.contains("1 von 2 System(en) gesperrt"), "{text}");
        assert!(!text.contains("geheim-4711"), "{text}");

        // Ohne gesperrte Systeme bleibt der Zusatz aus.
        assert!(!status(&[system()]).contains("gesperrt –"), "{text}");
    }

    #[test]
    fn status_und_verbindung_warnen_bei_abgeschalteter_pruefung() {
        let mut ungeprueft = system();
        ungeprueft.zertifikat_pruefen = false;
        ungeprueft.zertifikat_warnung = Some(quiver_tools_kern::net::zertifikat_warnung(
            "sap.example.test",
        ));

        let text = status(&[ungeprueft.clone()]);
        assert!(text.contains("verifyCertificate: false"), "{text}");
        assert!(text.contains("Achtung:"), "{text}");
        assert!(text.contains("Abhören"), "{text}");
        assert!(!text.contains("geheim-4711"), "{text}");

        let text = verbindung(&ungeprueft, &[]);
        assert!(text.contains("Anmeldung an dev-100 erfolgreich"), "{text}");
        assert!(text.contains("Achtung:"), "{text}");
        assert!(text.contains("CA-Zertifikat"), "{text}");
        assert!(!text.contains("geheim-4711"), "{text}");
    }

    #[test]
    fn verbindung_und_quelltext_tragen_die_kerndaten() {
        let text = verbindung(&system(), &["Objekte".into(), "Daten".into()]);
        assert!(text.contains("Anmeldung an dev-100 erfolgreich"), "{text}");
        assert!(text.contains("DEVELOPER@"), "{text}");
        assert!(text.contains("ADT-Bereiche (2): Objekte, Daten"), "{text}");
        assert!(!text.contains("geheim-4711"), "{text}");

        let quelle = "REPORT zreport.\nWRITE 'Hallo'.\n";
        let text = quelltext("ZREPORT", "/source/main", quelle, 20);
        assert!(text.contains("2 Zeile(n)"), "{text}");
        assert!(text.contains("Zeichen fehlen"), "{text}");
        // Der Hinweis steht **vorn** – vor dem Quelltext (Vorgabe B3).
        let hinweis = text.find("GEKÜRZT").expect("kein Kürzungshinweis");
        let anfang = text.find("REPORT zreport").expect("kein Quelltext");
        assert!(hinweis < anfang, "{text}");
        assert!(text.contains("allow_shrink"), "{text}");

        let ungekuerzt = quelltext("ZREPORT", "/source/main", quelle, 1000);
        assert!(!ungekuerzt.contains("GEKÜRZT"), "{ungekuerzt}");
        assert!(ungekuerzt.contains("Zeichen):"), "{ungekuerzt}");
    }

    #[test]
    fn ein_include_steht_im_kopf_des_quelltexts() {
        let text = quelltext_teil(
            "ZCL_DEMO",
            Some("testclasses"),
            "/sap/bc/adt/oo/classes/zcl_demo/includes/testclasses",
            "CLASS ltc_demo DEFINITION.",
            1000,
        );
        assert!(text.starts_with("ZCL_DEMO (Include testclasses)"), "{text}");
        assert!(text.contains("1 Zeile(n), 26 Zeichen"), "{text}");
        assert!(text.contains("CLASS ltc_demo DEFINITION."), "{text}");

        let fehlt = kein_include("ZCL_DEMO", "testclasses");
        assert!(
            fehlt.contains("ZCL_DEMO hat kein Include testclasses"),
            "{fehlt}"
        );
        assert!(!fehlt.contains("inactive"), "{fehlt}");
        assert!(fehlt.contains("macros"), "{fehlt}");
    }

    #[test]
    fn suche_und_struktur_sind_knapp() {
        let treffer = vec![Treffer {
            name: "ZCL_DEMO".into(),
            typ: "CLAS/OC".into(),
            paket: "$TMP".into(),
            beschreibung: "Demo".into(),
            uri: "/sap/bc/adt/oo/classes/zcl_demo".into(),
        }];
        let text = suche("ZCL_*", &treffer);
        assert!(text.contains("1 Objekt(e) für „ZCL_*“"), "{text}");
        assert!(
            text.contains("- ZCL_DEMO | type=CLAS/OC | package=$TMP | Demo"),
            "{text}"
        );
        assert_eq!(suche("X", &[]), "Kein Objekt gefunden für „X“.");

        let objekt = Objekt {
            name: "ZCL_DEMO".into(),
            typ: "CLAS/OC".into(),
            beschreibung: "Demo".into(),
            verantwortlich: "DEVELOPER".into(),
            sprache: "DE".into(),
            objekt_url: "/sap/bc/adt/oo/classes/zcl_demo".into(),
            quelltext_url: "/sap/bc/adt/oo/classes/zcl_demo/includes/implementations".into(),
            includes: vec![
                Include {
                    art: "definitions".into(),
                    url: "d".into(),
                },
                Include {
                    art: "main".into(),
                    url: "m".into(),
                },
            ],
            behaelter: None,
            paket: "$TMP".into(),
        };
        let text = objektstruktur(&objekt);
        assert!(text.contains("Name: ZCL_DEMO"), "{text}");
        assert!(text.contains("Includes: definitions, main"), "{text}");
        assert!(text.contains("Quelltext: "), "{text}");
    }

    /// Ein `?` als Typ ist keine Antwort; eigene Bestandteile sind keine
    /// Verwendung und werden gezählt, nicht gezeigt.
    #[test]
    fn verwendungen_ohne_fragezeichen_und_ohne_eigene_bestandteile() {
        let text = verwendungen(
            &[
                Verwendung {
                    name: "ZREPORT".into(),
                    typ: "PROG/P".into(),
                    beschreibung: "Report".into(),
                    uri: "/sap/bc/adt/programs/programs/zreport/source/main".into(),
                },
                Verwendung {
                    name: "/sap/bc/adt/gibtsnicht/x".into(),
                    typ: String::new(),
                    beschreibung: String::new(),
                    uri: "/sap/bc/adt/gibtsnicht/x".into(),
                },
            ],
            3,
        );
        assert!(text.contains("- ZREPORT (PROG/P) – Report"), "{text}");
        assert!(!text.contains('?'), "{text}");
        assert!(
            text.contains("3 eigene(r) Bestandteil(e) des Objekts ausgelassen"),
            "{text}"
        );
        assert!(text.contains("include_self: true"), "{text}");

        let text = verwendungen(&[], 0);
        assert_eq!(text, "Keine Verwendung gefunden.");
    }

    #[test]
    fn ein_paketinhalt_nennt_typ_und_beschreibung() {
        let text = baumknoten(&[
            Baumknoten {
                name: "ZCL_DEMO".into(),
                typ: "CLAS/OC".into(),
                beschreibung: "Demo-Klasse".into(),
                uri: "/sap/bc/adt/oo/classes/zcl_demo".into(),
            },
            Baumknoten {
                name: "ZREPORT".into(),
                typ: "PROG/P".into(),
                beschreibung: String::new(),
                uri: String::new(),
            },
        ]);
        assert!(
            text.contains("- ZCL_DEMO  [CLAS/OC] (Demo-Klasse)"),
            "{text}"
        );
        assert!(text.contains("- ZREPORT  [PROG/P]"), "{text}");
        assert_eq!(baumknoten(&[]), "Keine Objekte im Knoten gefunden.");
    }

    #[test]
    fn eine_tabelle_wird_ausgerichtet() {
        let tabelle = Abfrage {
            spalten: vec!["CARRID".into(), "CONNID".into()],
            zeilen: vec![
                vec!["AA".into(), "17".into()],
                vec!["LH".into(), "0400".into()],
            ],
        };
        let text = abfrage(&tabelle);
        let zeilen: Vec<&str> = text.lines().collect();
        assert_eq!(zeilen[1], "CARRID | CONNID");
        assert_eq!(zeilen[2], "-------+-------");
        assert_eq!(zeilen[3], "AA     | 17");
        assert_eq!(zeilen[4], "LH     | 0400");
        assert!(text.contains("2 Zeile(n)."), "{text}");
        assert_eq!(
            super::abfrage(&Abfrage::default()),
            "Die Abfrage hat keine Zeilen geliefert."
        );
    }

    #[test]
    fn syntax_tests_atc_und_dumps() {
        let text = syntax(&[Syntaxmeldung {
            schwere: "E".into(),
            zeile: Some(12),
            text: "Feld unbekannt".into(),
        }]);
        assert_eq!(text, "1 Meldung(en):\n- [E] Zeile 12: Feld unbekannt");
        assert_eq!(syntax(&[]), "Der Syntax-Check hat nichts zu beanstanden.");

        let klassen = vec![Testklasse {
            name: "LTCL_DEMO".into(),
            risiko: "harmless".into(),
            methoden: vec![
                Testmethode {
                    name: "TEST_GUT".into(),
                    ergebnis: "bestanden".into(),
                    meldungen: Vec::new(),
                },
                Testmethode {
                    name: "TEST_SCHLECHT".into(),
                    ergebnis: "fehlgeschlagen".into(),
                    meldungen: vec!["Erwartet 1, war 2".into()],
                },
            ],
        }];
        let text = unit_tests(&klassen);
        assert!(
            text.starts_with("2 Testmethode(n), 1 fehlgeschlagen."),
            "{text}"
        );
        assert!(
            text.contains("Klasse: LTCL_DEMO (risiko=harmless)"),
            "{text}"
        );
        assert!(text.contains("      Erwartet 1, war 2"), "{text}");

        let befunde = vec![AtcBefund {
            objekt: "ZCL_DEMO".into(),
            typ: "CLAS/OC".into(),
            prio: 1,
            pruefung: "Sicherheit".into(),
            nachricht: "Fehlt".into(),
            zeile: Some(42),
        }];
        let text = atc(&befunde);
        assert!(
            text.contains("- [P1] ZCL_DEMO (CLAS/OC): Sicherheit — Fehlt (Zeile 42)"),
            "{text}"
        );

        let seite = DumpSeite {
            dumps: vec![Dump {
                id: "20260101-120000-1".into(),
                titel: "Runtime Error: PERFORM_NOT_FOUND 01.01.2026".into(),
                zeitpunkt: "2026-01-01 12:00".into(),
                benutzer: "DEVELOPER".into(),
                kategorie: "ABAP runtime error".into(),
                laufzeitfehler: "PERFORM_NOT_FOUND".into(),
                programm: "ZREPORT".into(),
                exception: String::new(),
                text: "Der Text des Auszugs.".into(),
            }],
            weiter: Some("20260101120000".into()),
        };
        let text = dumps(&seite);
        assert!(
            text.contains(
                "- 2026-01-01 12:00 [20260101-120000-1]: PERFORM_NOT_FOUND (ABAP runtime error)"
            ),
            "{text}"
        );
        assert!(
            text.contains("  Benutzer=DEVELOPER · Programm=ZREPORT"),
            "{text}"
        );
        assert!(text.contains("  Text: Der Text des Auszugs."), "{text}");
        // Der Zeiger zum Weiterblättern ist ein Aufrufparameter.
        assert!(text.contains("`from=20260101120000`"), "{text}");

        // Ein langer Dump-Text wird gekürzt.
        let lang = DumpSeite {
            dumps: vec![Dump {
                text: "wort ".repeat(500),
                ..seite.dumps[0].clone()
            }],
            weiter: None,
        };
        let text = dumps(&lang);
        assert!(text.contains("Zeichen mehr)"), "{text}");
        assert!(!text.contains("Weiterblättern"), "{text}");
        assert_eq!(
            dumps(&DumpSeite::default()),
            "Kein Kurzspeicherauszug vorhanden."
        );
    }

    #[test]
    fn ein_dump_kopf_und_sein_text_kommen_als_liste() {
        let kopf = DumpKopf {
            id: "20260101-120000-1".into(),
            titel: "Runtime Error: PERFORM_NOT_FOUND 01.01.2026".into(),
            zeitpunkt: "2026-01-01 12:00".into(),
            benutzer: "DEVELOPER".into(),
            laufzeitfehler: "PERFORM_NOT_FOUND".into(),
            exception: "CX_SY_DYN_CALL_ILLEGAL_TYPE".into(),
            programm: "ZREPORT".into(),
            instanz: "s4hana_XXX_00".into(),
        };
        let text = dump_kopf(&kopf);
        assert!(text.starts_with("Dump: 20260101-120000-1"), "{text}");
        assert!(text.contains("  Zeit: 2026-01-01 12:00"), "{text}");
        assert!(
            text.contains("  Laufzeitfehler: PERFORM_NOT_FOUND"),
            "{text}"
        );
        assert!(
            text.contains("  Exception: CX_SY_DYN_CALL_ILLEGAL_TYPE"),
            "{text}"
        );
        assert!(text.contains("  Programm: ZREPORT"), "{text}");
        assert!(text.contains("  Benutzer: DEVELOPER"), "{text}");
        // Was leer ist, steht nicht da.
        let ohne = DumpKopf {
            exception: String::new(),
            instanz: String::new(),
            ..kopf
        };
        let text = dump_kopf(&ohne);
        assert!(!text.contains("Exception"), "{text}");

        let text = dump_teil("X1", "summary", "Kurztext\nzweite Zeile", 1000);
        assert!(text.contains("Dump X1 – summary:"), "{text}");
        assert!(text.contains("zweite Zeile"), "{text}");
        let text = dump_teil("X1", "formatted", &"zeile ".repeat(100), 40);
        assert!(
            text.contains("Zeichen weggelassen (max_chars=40)"),
            "{text}"
        );
        assert!(dump_teil("X1", "summary", "   ", 10).contains("keinen Text"));
    }

    #[test]
    fn der_rahmen_eines_dump_volltextes_faellt_weg() {
        let text = [
            "----------------------------------------------------------------------------------",
            "|Short Text                                                                       |",
            "|The URL path is not supported.                                                   |",
            "----------------------------------------------------------------------------------",
            "|What happened?                                                                   |",
            "|  Error in line 42                                                                |",
            "----------------------------------------------------------------------------------",
        ]
        .join("\n");
        let ohne = ohne_rahmen(&text);
        let zeilen: Vec<&str> = ohne.lines().collect();
        assert_eq!(zeilen[0], "Short Text");
        assert_eq!(zeilen[1], "The URL path is not supported.");
        assert_eq!(zeilen[2], "What happened?");
        assert_eq!(zeilen[3], "  Error in line 42");
        assert_eq!(zeilen.len(), 4);
    }

    #[test]
    fn traces_transporte_und_textelemente() {
        let traces = vec![Aufzeichnung {
            id: "0001".into(),
            titel: "Trace 1".into(),
            objekt: "ZREPORT".into(),
            zustand: "Aktiv".into(),
            laufzeit: 12.4,
        }];
        let text = aufzeichnungen(&traces);
        assert!(
            text.contains("- Trace 1 (ZREPORT) [Aktiv] 12s — id=0001"),
            "{text}"
        );

        let text = trace_auswertung(
            &[
                Hotspot {
                    beschreibung: "LOOP".into(),
                    aufrufe: 7,
                    brutto: 42.5,
                    anteil: 61.0,
                },
                Hotspot {
                    beschreibung: "SELECT".into(),
                    aufrufe: 3,
                    brutto: 99.0,
                    anteil: 30.0,
                },
            ],
            &[Aussage {
                beschreibung: "CALL METHOD".into(),
                aufrufe: 3,
                brutto: 1.5,
            }],
        );
        // Die Trefferliste ist nach Bruttozeit sortiert.
        let treffer_zeilen: Vec<&str> = text.lines().collect();
        assert!(
            treffer_zeilen
                .iter()
                .position(|zeile| zeile.contains("SELECT"))
                < treffer_zeilen
                    .iter()
                    .position(|zeile| zeile.contains("LOOP")),
            "{text}"
        );

        let auftraege = vec![
            Transport {
                art: "Workbench".into(),
                gruppe: "modifiable".into(),
                ziel: "A4H".into(),
                nummer: "DEVK900123".into(),
                status: "D".into(),
                beschreibung: "Demo".into(),
                inhaber: "DEVELOPER".into(),
            },
            Transport {
                art: "Customizing".into(),
                gruppe: "modifiable".into(),
                ziel: "A4H".into(),
                nummer: "A4HK900001".into(),
                status: "D".into(),
                beschreibung: "Tabellen".into(),
                inhaber: "DEVELOPER".into(),
            },
        ];
        let text = transporte(&auftraege);
        assert!(text.contains("Workbench:"), "{text}");
        assert!(text.contains("Customizing:"), "{text}");
        assert!(text.contains("DEVK900123 [D] Demo"), "{text}");
        // Ohne Aufträge nennt der Hinweis den Weg über E070/E07T.
        let leer = transporte(&[]);
        assert!(leer.contains("Kein Transportauftrag"), "{leer}");
        assert!(leer.contains("E070"), "{leer}");
        assert!(leer.contains("abap_query"), "{leer}");

        let detail = Transportdetail {
            nummer: "DEVK900123".into(),
            beschreibung: "Demo".into(),
            status: "D".into(),
            inhaber: "DEVELOPER".into(),
            objekte: vec![Auftragsobjekt {
                name: "ZCL_DEMO".into(),
                typ: "CLAS/OC".into(),
            }],
            aufgaben: vec![Aufgabe {
                nummer: "DEVK900123".into(),
                beschreibung: "Aufgabe 1".into(),
                objekte: vec![Auftragsobjekt {
                    name: "ZCL_DEMO".into(),
                    typ: "CLAS/OC".into(),
                }],
            }],
        };
        let text = transportdetails(&detail);
        assert!(text.contains("Transport: DEVK900123"), "{text}");
        assert!(text.contains("  - ZCL_DEMO (CLAS/OC)"), "{text}");

        let text = textelemente(
            &[Textelement {
                id: "001".into(),
                text: "Anzahl".into(),
                max_laenge: Some(30),
            }],
            "symbols",
            "ZREPORT",
        );
        assert!(text.contains("- 001 = Anzahl (max 30)"), "{text}");
        assert_eq!(
            textelemente(&[], "symbols", "ZREPORT"),
            "Keine Textelemente der Art „symbols“ für ZREPORT gefunden."
        );
    }

    #[test]
    fn die_schreibenden_antworten_sind_knapp_und_deutlich() {
        let hinweis = schreiben_aus("dev-100");
        assert!(
            hinweis.contains("Schreiben ist für dev-100 aus"),
            "{hinweis}"
        );
        assert!(hinweis.contains("Tools → ABAP"), "{hinweis}");
        assert!(hinweis.contains("‚schreiben‘ einschalten"), "{hinweis}");

        let abgelehnt = namensraum("CL_ABAP_TYPEDESCR");
        assert!(abgelehnt.contains("Kundennamensraum"), "{abgelehnt}");
        assert!(abgelehnt.contains("CL_ABAP_TYPEDESCR"), "{abgelehnt}");
    }

    #[test]
    fn eine_sperre_und_ihre_freigabe_werden_erklaert() {
        let lokal = Sperre {
            handle: "LH4711".into(),
            auftrag: String::new(),
            lokal: true,
        };
        let text = sperre("ZCL_DEMO", "/sap/bc/adt/oo/classes/zcl_demo", &lokal);
        assert!(text.contains("Lock-Handle: LH4711"), "{text}");
        assert!(text.contains("nicht nötig (lokales Objekt)"), "{text}");
        assert!(text.contains("abap_unlock"), "{text}");

        let mit_auftrag = Sperre {
            handle: "LH0815".into(),
            auftrag: "DEVK900123".into(),
            lokal: false,
        };
        let text = sperre("ZCL_DEMO", "/sap/bc/adt/oo/classes/zcl_demo", &mit_auftrag);
        assert!(text.contains("Transport: DEVK900123"), "{text}");

        assert!(entsperrt("ZCL_DEMO", "/x").contains("ist freigegeben"));
    }

    #[test]
    fn geschrieben_nennt_zeichen_und_lock() {
        let text = geschrieben("ZCL_DEMO", 42, true);
        assert_eq!(
            text,
            "Quelltext geschrieben: ZCL_DEMO (42 Zeichen). Lock freigegeben.\nMit abap_activate \
             aktivieren."
        );
        assert!(geschrieben("ZCL_DEMO", 1, false).contains("Lock bleibt"));
    }

    #[test]
    fn ein_include_schreibt_mit_auftrag_und_anlage() {
        let text = geschrieben_teil(&Geschrieben {
            name: "ZCL_DEMO",
            include: Some("testclasses"),
            zeichen: 4711,
            freigegeben: false,
            angelegt: true,
            leer: false,
            funktionsgruppe: None,
            auftrag: Some("DEVK900123"),
        });
        assert!(
            text.contains("Quelltext geschrieben: ZCL_DEMO (Include testclasses) (4711 Zeichen)"),
            "{text}"
        );
        assert!(text.contains("Lock bleibt"), "{text}");
        assert!(text.contains("Transport: DEVK900123"), "{text}");
        assert!(text.contains("wurde angelegt"), "{text}");
        assert!(!text.contains("leer"), "{text}");

        // Ein leerer Quelltext leert das Include – und sagt es.
        let leer = geschrieben_teil(&Geschrieben {
            name: "ZCL_DEMO",
            include: Some("testclasses"),
            zeichen: 0,
            freigegeben: true,
            leer: true,
            ..Geschrieben::default()
        });
        assert!(leer.contains("leer stehen"), "{leer}");
        assert!(leer.contains("nicht löschen"), "{leer}");
    }

    #[test]
    fn eine_aktivierung_zeigt_hoechstens_50_meldungen() {
        let meldung =
            |art: &str, zeile: Option<u32>, text: &str| crate::adt::daten::Aktivierungsmeldung {
                art: art.into(),
                zeile,
                text: text.into(),
            };
        let ergebnis = Aktivierung {
            erfolg: false,
            meldungen: vec![
                meldung("W", Some(1), "Nie gelesen."),
                meldung("E", Some(3), "Nicht erlaubt."),
            ],
            inaktiv: 2,
        };
        let text = aktivierung("ZCL_DEMO", &ergebnis);
        assert!(text.contains("nicht erfolgreich"), "{text}");
        assert!(text.contains("[E] Zeile 3: Nicht erlaubt."), "{text}");
        assert!(text.contains("[W] Zeile 1: Nie gelesen."), "{text}");
        assert!(text.contains("2 Objekt(e) blieben inaktiv"), "{text}");

        let viele = Aktivierung {
            erfolg: true,
            meldungen: (1..=60)
                .map(|nummer| meldung("I", None, &format!("Meldung {nummer}")))
                .collect(),
            inaktiv: 0,
        };
        let text = aktivierung("ZCL_DEMO", &viele);
        assert!(text.starts_with("ZCL_DEMO ist aktiviert."), "{text}");
        assert!(text.contains("Meldungen (60)"), "{text}");
        assert!(text.contains("Meldung 50"), "{text}");
        assert!(!text.contains("Meldung 51"), "{text}");
        assert!(text.contains("10 weitere Meldung(en)"), "{text}");
        assert!(text.contains("[I] ohne Zeile:"), "{text}");
    }

    #[test]
    fn die_antworten_zu_anlegen_und_textelementen_sind_knapp() {
        let text = neues_objekt(
            "CLAS/OC",
            "ZCL_NEU",
            "Z_PAKET",
            "/sap/bc/adt/oo/classes/zcl_neu",
        );
        assert!(
            text.contains("CLAS/OC ZCL_NEU in Z_PAKET angelegt"),
            "{text}"
        );
        assert!(text.contains("/sap/bc/adt/oo/classes/zcl_neu"), "{text}");
        assert!(text.contains("abap_activate"), "{text}");

        let text = textelemente_geschrieben("ZCL_DEMO", "symbols", 3, true);
        assert!(
            text.contains("3 Textelement(e) der Art „symbols“"),
            "{text}"
        );
        assert!(text.contains("Lock freigegeben"), "{text}");
        assert!(textelemente_geschrieben("ZCL_DEMO", "symbols", 1, false).contains("Lock bleibt"));
    }
}
