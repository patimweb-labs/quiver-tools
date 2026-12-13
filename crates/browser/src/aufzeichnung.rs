// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Die Aufzeichnung einer Sitzung (Aufgabe 40, Paket B4).
//!
//! Jede Aktion, die etwas bewirkt, wird zu einem [`Schritt`] – im Speicher
//! dieses Prozesses, nie in einer Datei, höchstens [`MAX_SCHRITTE`] (die
//! ältesten fallen heraus). Was in ein geheimes Feld getippt wurde, steht nie
//! darin: der Schritt trägt nur den Namen einer Umgebungsvariablen.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// So viele Schritte behält eine Sitzung.
pub const MAX_SCHRITTE: usize = 500;

/// Ein Weg, ein Element wiederzufinden (aus `lib/selektor.js`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "art", rename_all = "snake_case")]
pub enum Selektor {
    Testid {
        attribut: String,
        wert: String,
        #[serde(default)]
        eindeutig: bool,
    },
    Rolle {
        rolle: String,
        name: String,
        #[serde(default)]
        eindeutig: bool,
    },
    Label {
        wert: String,
        #[serde(default)]
        eindeutig: bool,
    },
    Platzhalter {
        wert: String,
        #[serde(default)]
        eindeutig: bool,
    },
    Text {
        wert: String,
        #[serde(default)]
        eindeutig: bool,
    },
    Css {
        wert: String,
        #[serde(default)]
        eindeutig: bool,
    },
}

impl Selektor {
    pub fn eindeutig(&self) -> bool {
        match self {
            Selektor::Testid { eindeutig, .. }
            | Selektor::Rolle { eindeutig, .. }
            | Selektor::Label { eindeutig, .. }
            | Selektor::Platzhalter { eindeutig, .. }
            | Selektor::Text { eindeutig, .. }
            | Selektor::Css { eindeutig, .. } => *eindeutig,
        }
    }
}

/// Das Ziel einer Aktion, wie die Erweiterung es beschreibt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Ziel {
    #[serde(default)]
    pub rolle: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub geheim: bool,
    #[serde(default)]
    pub tag: String,
    #[serde(default)]
    pub typ: String,
    #[serde(default)]
    pub selektoren: Vec<Selektor>,
}

impl Ziel {
    /// Kurz für Kommentare und Hinweise.
    pub fn beschreibung(&self) -> String {
        if self.name.is_empty() {
            format!("{} <{}>", self.rolle, self.tag)
        } else {
            format!("{} „{}“", self.rolle, self.name)
        }
    }
}

/// Ein getippter Wert.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "art", rename_all = "snake_case")]
pub enum Wert {
    Text {
        text: String,
    },
    /// Nie der Inhalt, nur woher er im Skript kommt.
    Geheim {
        variable: String,
    },
}

/// Eine Prüfung (wird im Test zu `expect`/`assert`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "art", rename_all = "snake_case")]
pub enum Pruefung {
    TextSichtbar { text: String },
    Url { enthaelt: String },
    Titel { enthaelt: String },
    Wert { ziel: Ziel, wert: String },
    Sichtbar { ziel: Ziel },
    Angehakt { ziel: Ziel, an: bool },
}

/// Ein aufgezeichneter Schritt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "art", rename_all = "snake_case")]
pub enum Schritt {
    Oeffnen {
        url: String,
    },
    Klicken {
        ziel: Ziel,
        anzahl: u8,
        knopf: String,
    },
    Fuellen {
        ziel: Option<Ziel>,
        wert: Wert,
        ersetzen: bool,
        absenden: bool,
    },
    Auswaehlen {
        ziel: Ziel,
        werte: Vec<String>,
    },
    Haken {
        ziel: Ziel,
        an: bool,
    },
    Taste {
        taste: String,
        wiederholen: u32,
    },
    Pruefen {
        pruefung: Pruefung,
    },
    Abschnitt {
        name: String,
    },
}

/// Die Schritte einer Sitzung.
#[derive(Debug, Default)]
pub struct Aufzeichnung {
    schritte: VecDeque<Schritt>,
    /// Wie viele vorne herausgefallen sind.
    verloren: usize,
}

impl Aufzeichnung {
    pub fn neu() -> Aufzeichnung {
        Aufzeichnung::default()
    }

    pub fn anhaengen(&mut self, schritt: Schritt) {
        // Zweimal dieselbe Adresse hintereinander ist ein Schritt.
        if let (Some(Schritt::Oeffnen { url: alt }), Schritt::Oeffnen { url: neu }) =
            (self.schritte.back(), &schritt)
        {
            if alt == neu {
                return;
            }
        }
        self.schritte.push_back(schritt);
        while self.schritte.len() > MAX_SCHRITTE {
            self.schritte.pop_front();
            self.verloren += 1;
        }
    }

    pub fn leeren(&mut self) {
        self.schritte.clear();
        self.verloren = 0;
    }

    pub fn alle(&self) -> Vec<Schritt> {
        self.schritte.iter().cloned().collect()
    }

    pub fn verloren(&self) -> usize {
        self.verloren
    }

    /// Die Schritte ab dem letzten Abschnitt `name` (ohne Name: ab dem
    /// letzten Abschnitt überhaupt, ohne Abschnitt: alle).
    pub fn ab(&self, name: Option<&str>) -> Result<Vec<Schritt>, String> {
        let start = self.schritte.iter().rposition(|schritt| match schritt {
            Schritt::Abschnitt { name: n } => name.is_none_or(|gesucht| n == gesucht),
            _ => false,
        });
        match (start, name) {
            (None, Some(gesucht)) => Err(format!("Keinen Abschnitt „{gesucht}“ aufgezeichnet.")),
            (None, None) => Ok(self.alle()),
            (Some(i), _) => Ok(self.schritte.iter().skip(i).cloned().collect()),
        }
    }
}

/// Aus einer Antwort der Erweiterung einen Schritt machen.
///
/// `getippt` ist der Text, den der Agent geschickt hat – der MCP-Prozess
/// kennt ihn, die Erweiterung schickt ihn nicht zurück. Ist das Ziel geheim,
/// wird daraus eine Umgebungsvariable.
pub fn schritt_aus(antwort: &Value, getippt: Option<&str>) -> Option<Schritt> {
    let roh = antwort.get("schritt")?;
    let art = roh.get("art")?.as_str()?;
    let ziel = |wert: Option<&Value>| -> Option<Ziel> {
        wert.filter(|w| !w.is_null())
            .and_then(|w| serde_json::from_value(w.clone()).ok())
    };
    let text = |name: &str| {
        roh.get(name)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    };
    match art {
        "oeffnen" => Some(Schritt::Oeffnen { url: text("url") }),
        "klicken" => Some(Schritt::Klicken {
            ziel: ziel(roh.get("ziel"))?,
            anzahl: roh
                .get("anzahl")
                .and_then(Value::as_u64)
                .unwrap_or(1)
                .min(3) as u8,
            knopf: roh
                .get("knopf")
                .and_then(Value::as_str)
                .unwrap_or("links")
                .to_string(),
        }),
        "fuellen" => {
            let ziel = ziel(roh.get("ziel"));
            let getippt = getippt.unwrap_or("");
            let absenden = roh
                .get("absenden")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            if getippt.is_empty() && !absenden {
                return None;
            }
            let wert = if ziel.as_ref().is_some_and(|z| z.geheim) {
                Wert::Geheim {
                    variable: variable(ziel.as_ref().map(|z| z.name.as_str()).unwrap_or("")),
                }
            } else {
                Wert::Text {
                    text: getippt.to_string(),
                }
            };
            Some(Schritt::Fuellen {
                ziel,
                wert,
                ersetzen: roh
                    .get("ersetzen")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                absenden,
            })
        }
        "auswaehlen" => Some(Schritt::Auswaehlen {
            ziel: ziel(roh.get("ziel"))?,
            werte: roh
                .get("werte")
                .and_then(Value::as_array)
                .map(|liste| {
                    liste
                        .iter()
                        .filter_map(|w| w.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default(),
        }),
        "haken" => Some(Schritt::Haken {
            ziel: ziel(roh.get("ziel"))?,
            an: roh.get("an").and_then(Value::as_bool).unwrap_or(true),
        }),
        "taste" => Some(Schritt::Taste {
            taste: text("taste"),
            wiederholen: roh
                .get("wiederholen")
                .and_then(Value::as_u64)
                .unwrap_or(1)
                .clamp(1, 50) as u32,
        }),
        "pruefen" => {
            let p = roh.get("pruefung")?;
            let erwartet = p
                .get("erwartet")
                .map(|w| match w {
                    Value::String(s) => s.clone(),
                    andere => andere.to_string(),
                })
                .unwrap_or_default();
            let pruefung = match p.get("art")?.as_str()? {
                "text_sichtbar" => Pruefung::TextSichtbar { text: erwartet },
                "url" => Pruefung::Url { enthaelt: erwartet },
                "titel" => Pruefung::Titel { enthaelt: erwartet },
                "wert" => {
                    let ziel = ziel(p.get("ziel"))?;
                    if ziel.geheim {
                        // Ein geheimer Wert gehört nicht in einen Test.
                        return None;
                    }
                    Pruefung::Wert {
                        ziel,
                        wert: erwartet,
                    }
                }
                "sichtbar" => Pruefung::Sichtbar {
                    ziel: ziel(p.get("ziel"))?,
                },
                "angehakt" => Pruefung::Angehakt {
                    ziel: ziel(p.get("ziel"))?,
                    an: erwartet != "false",
                },
                _ => return None,
            };
            Some(Schritt::Pruefen { pruefung })
        }
        _ => None,
    }
}

/// Name einer Umgebungsvariablen aus dem Feldnamen: `Passwort` → `PASSWORT`.
pub fn variable(feld: &str) -> String {
    let teil = kennung(feld).to_ascii_uppercase();
    if teil.is_empty() || teil == "WERT" {
        "GEHEIMNIS".into()
    } else {
        teil
    }
}

/// Ein Bezeichner aus beliebigem Text: ASCII-Kleinbuchstaben, Ziffern, `_`.
pub fn kennung(text: &str) -> String {
    let mut aus = String::new();
    for zeichen in text.chars() {
        let ersatz = match zeichen {
            'ä' | 'Ä' => "ae",
            'ö' | 'Ö' => "oe",
            'ü' | 'Ü' => "ue",
            'ß' => "ss",
            z if z.is_ascii_alphanumeric() => {
                aus.push(z.to_ascii_lowercase());
                continue;
            }
            _ => "_",
        };
        aus.push_str(ersatz);
    }
    let mut sauber = String::new();
    for teil in aus.split('_').filter(|t| !t.is_empty()) {
        if !sauber.is_empty() {
            sauber.push('_');
        }
        sauber.push_str(teil);
    }
    let sauber: String = sauber.chars().take(40).collect();
    let sauber = sauber.trim_end_matches('_').to_string();
    if sauber.is_empty() {
        "wert".into()
    } else if sauber.starts_with(|z: char| z.is_ascii_digit()) {
        format!("wert_{sauber}")
    } else {
        sauber
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ziel_json(name: &str, geheim: bool) -> Value {
        json!({
            "rolle": "textbox", "name": name, "geheim": geheim, "tag": "input", "typ": "",
            "selektoren": [{"art": "rolle", "rolle": "textbox", "name": name, "eindeutig": true}]
        })
    }

    #[test]
    fn geheimes_wird_nie_aufgezeichnet() {
        let antwort = json!({"schritt": {"art": "fuellen", "ziel": ziel_json("Passwort", true), "ersetzen": true}});
        let schritt = schritt_aus(&antwort, Some("hunter2")).unwrap();
        let text = serde_json::to_string(&schritt).unwrap();
        assert!(!text.contains("hunter2"), "{text}");
        assert!(
            matches!(schritt, Schritt::Fuellen { wert: Wert::Geheim { ref variable }, .. } if variable == "PASSWORT")
        );
    }

    #[test]
    fn normaler_text_bleibt() {
        let antwort = json!({"schritt": {"art": "fuellen", "ziel": ziel_json("Name", false)}});
        assert!(matches!(
            schritt_aus(&antwort, Some("Kim")),
            Some(Schritt::Fuellen { wert: Wert::Text { ref text }, .. }) if text == "Kim"
        ));
        assert_eq!(schritt_aus(&antwort, Some("")), None, "nichts getippt");
    }

    #[test]
    fn ein_klick_ins_leere_ist_kein_schritt() {
        assert_eq!(
            schritt_aus(&json!({"schritt": {"art": "klicken", "ziel": null}}), None),
            None
        );
    }

    #[test]
    fn hoechstens_500_schritte() {
        let mut a = Aufzeichnung::neu();
        for i in 0..(MAX_SCHRITTE + 7) {
            a.anhaengen(Schritt::Oeffnen {
                url: format!("https://x/{i}"),
            });
        }
        assert_eq!(a.alle().len(), MAX_SCHRITTE);
        assert_eq!(a.verloren(), 7);
    }

    #[test]
    fn ab_dem_letzten_abschnitt() {
        let mut a = Aufzeichnung::neu();
        a.anhaengen(Schritt::Oeffnen {
            url: "https://a".into(),
        });
        a.anhaengen(Schritt::Oeffnen {
            url: "https://a".into(),
        });
        assert_eq!(a.alle().len(), 1, "doppelt hintereinander zählt einmal");
        a.anhaengen(Schritt::Abschnitt {
            name: "login".into(),
        });
        a.anhaengen(Schritt::Oeffnen {
            url: "https://b".into(),
        });
        assert_eq!(a.ab(None).unwrap().len(), 2);
        assert_eq!(a.ab(Some("login")).unwrap().len(), 2);
        assert!(a.ab(Some("fehlt")).is_err());
    }

    #[test]
    fn kennungen() {
        assert_eq!(kennung("E-Mail-Adresse *"), "e_mail_adresse");
        assert_eq!(kennung("Größe"), "groesse");
        assert_eq!(kennung("1. Wunsch"), "wert_1_wunsch");
        assert_eq!(kennung("***"), "wert");
        assert_eq!(variable("Passwort"), "PASSWORT");
        assert_eq!(variable(""), "GEHEIMNIS");
    }
}
