// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Das Modell eines Diagramms: Beschreibung statt Koordinaten.
//!
//! Ein Agent liefert Knoten, Kanten und Gruppen; wo sie liegen, entscheidet
//! [`crate::layout`]. Alles hier ist reine Datenhaltung mit serde: dieselbe
//! Struktur kommt als JSON herein, wie sie später in den Werkzeugen steht.
//!
//! Die Schlüssel im JSON sind **englisch** (`nodes`, `edges`, `groups`,
//! `direction`, `from`, `to`, `kind`, `title`, `shape`, `color`) – so, wie das
//! JSON-Schema der Werkzeuge sie nennt. Die früheren deutschen Namen nimmt
//! `serde` über `alias` weiter an; geschrieben werden nur die englischen.
//!
//! ```json
//! {
//!   "direction": "down",
//!   "nodes": [
//!     { "id": "start", "text": "Antrag", "shape": "ellipse", "color": "blue" },
//!     { "id": "pruefen", "text": "Prüfung", "shape": "rhombus" }
//!   ],
//!   "edges": [ { "from": "start", "to": "pruefen", "text": "eingereicht" } ],
//!   "groups": [ { "id": "vorgang", "title": "Vorgang" } ]
//! }
//! ```

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::fmt;

/// Höchstzahl Knoten je Diagramm (Aufgabe 16).
pub const MAX_KNOTEN: usize = 300;
/// Höchstzahl Kanten je Diagramm (Aufgabe 16).
pub const MAX_KANTEN: usize = 600;
/// Höchstlänge eines Textes in Zeichen (Knoten, Kante, Gruppe).
pub const MAX_TEXT: usize = 2000;

/// Sucht den Wert, dessen englischer oder deutscher Name passt.
///
/// Groß- und Kleinschreibung sowie Leerzeichen am Rand stören nicht: Agenten
/// schreiben `Rectangle` genauso wie `rectangle`.
fn waehle<T: Copy>(alle: &[T], namen: fn(T) -> [&'static str; 2], gesucht: &str) -> Option<T> {
    let gesucht = gesucht.trim().to_ascii_lowercase();
    alle.iter()
        .copied()
        .find(|wert| namen(*wert).iter().any(|name| *name == gesucht))
}

/// Leserichtung des geschichteten Layouts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Default)]
#[schemars(
    inline,
    description = "Reading direction of the layout: `down` (default) or `right`."
)]
pub enum Richtung {
    /// Schichten von oben nach unten.
    #[serde(rename = "down", alias = "unten")]
    #[schemars(description = "Top to bottom.")]
    #[default]
    Unten,
    /// Schichten von links nach rechts.
    #[serde(rename = "right", alias = "rechts")]
    #[schemars(description = "Left to right.")]
    Rechts,
}

impl Richtung {
    /// Alle Werte, in der Reihenfolge der Dokumentation.
    pub const ALLE: [Richtung; 2] = [Richtung::Unten, Richtung::Rechts];

    /// Name im Modell-JSON (`down`, `right`).
    pub fn name(self) -> &'static str {
        self.namen()[0]
    }

    /// Name und alter deutscher Name (für `serde` und [`Richtung::aus_name`]).
    fn namen(self) -> [&'static str; 2] {
        match self {
            Richtung::Unten => ["down", "unten"],
            Richtung::Rechts => ["right", "rechts"],
        }
    }

    /// Umgekehrter Weg: Name aus dem Modell-JSON, deutsch weiter erlaubt.
    pub fn aus_name(name: &str) -> Option<Richtung> {
        waehle(&Richtung::ALLE, Richtung::namen, name)
    }
}

/// Form eines Knotens. Die Auswahl ist fest; freie Formen gibt es nicht.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Default)]
#[schemars(
    inline,
    description = "Shape of a node: `rectangle`, `rhombus`, `ellipse`, `cylinder` or `note`."
)]
pub enum Form {
    /// Rechteck (Vorgang, Schritt).
    #[serde(rename = "rectangle", alias = "rechteck")]
    #[schemars(description = "Rectangle (step).")]
    #[default]
    Rechteck,
    /// Raute (Entscheidung).
    #[serde(rename = "rhombus", alias = "raute")]
    #[schemars(description = "Rhombus (decision).")]
    Raute,
    /// Ellipse (Start, Ende).
    #[serde(rename = "ellipse")]
    #[schemars(description = "Ellipse (start, end).")]
    Ellipse,
    /// Zylinder (Daten, Speicher).
    #[serde(rename = "cylinder", alias = "zylinder")]
    #[schemars(description = "Cylinder (data, storage).")]
    Zylinder,
    /// Notiz (Kommentar, Merkzettel).
    #[serde(rename = "note", alias = "notiz")]
    #[schemars(description = "Note (comment).")]
    Notiz,
}

impl Form {
    /// Alle Werte, in der Reihenfolge der Dokumentation.
    pub const ALLE: [Form; 5] = [
        Form::Rechteck,
        Form::Raute,
        Form::Ellipse,
        Form::Zylinder,
        Form::Notiz,
    ];

    /// Name im Modell-JSON (`rectangle`, `rhombus`, …).
    pub fn name(self) -> &'static str {
        self.namen()[0]
    }

    /// Name und alter deutscher Name (für `serde` und [`Form::aus_name`]).
    fn namen(self) -> [&'static str; 2] {
        match self {
            Form::Rechteck => ["rectangle", "rechteck"],
            Form::Raute => ["rhombus", "raute"],
            Form::Ellipse => ["ellipse", "ellipse"],
            Form::Zylinder => ["cylinder", "zylinder"],
            Form::Notiz => ["note", "notiz"],
        }
    }

    /// Umgekehrter Weg: Name aus dem Modell-JSON, deutsch weiter erlaubt.
    pub fn aus_name(name: &str) -> Option<Form> {
        waehle(&Form::ALLE, Form::namen, name)
    }
}

/// Art einer Kante.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Default)]
#[schemars(
    inline,
    description = "Kind of edge: `arrow` (default), `line` or `dashed`."
)]
pub enum KanteArt {
    /// Durchgezogene Linie mit Pfeilspitze am Ziel (Ablauf).
    #[serde(rename = "arrow", alias = "pfeil")]
    #[schemars(description = "Solid line with an arrow head at the target.")]
    #[default]
    Pfeil,
    /// Durchgezogene Linie ohne Pfeilspitze (Verbindung).
    #[serde(rename = "line", alias = "linie")]
    #[schemars(description = "Solid line without an arrow head.")]
    Linie,
    /// Gestrichelte Linie mit Pfeilspitze (indirekt, optional).
    #[serde(rename = "dashed", alias = "gestrichelt")]
    #[schemars(description = "Dashed line with an arrow head (indirect, optional).")]
    Gestrichelt,
}

impl KanteArt {
    /// Alle Werte, in der Reihenfolge der Dokumentation.
    pub const ALLE: [KanteArt; 3] = [KanteArt::Pfeil, KanteArt::Linie, KanteArt::Gestrichelt];

    /// Name im Modell-JSON (`arrow`, `line`, `dashed`).
    pub fn name(self) -> &'static str {
        self.namen()[0]
    }

    /// Name und alter deutscher Name (für `serde` und [`KanteArt::aus_name`]).
    fn namen(self) -> [&'static str; 2] {
        match self {
            KanteArt::Pfeil => ["arrow", "pfeil"],
            KanteArt::Linie => ["line", "linie"],
            KanteArt::Gestrichelt => ["dashed", "gestrichelt"],
        }
    }

    /// Hat die Kante eine Pfeilspitze am Ziel?
    pub fn hat_pfeil(self) -> bool {
        matches!(self, KanteArt::Pfeil | KanteArt::Gestrichelt)
    }

    /// Wird die Linie gestrichelt gezeichnet?
    pub fn ist_gestrichelt(self) -> bool {
        matches!(self, KanteArt::Gestrichelt)
    }

    /// Umgekehrter Weg: Name aus dem Modell-JSON, deutsch weiter erlaubt.
    pub fn aus_name(name: &str) -> Option<KanteArt> {
        waehle(&KanteArt::ALLE, KanteArt::namen, name)
    }
}

/// Farbnamen aus fester Liste. Freie Farbwerte gibt es nicht (Aufgabe 16).
///
/// Die konkreten Werte liegen in [`crate::zeichnen::palette`]; hier steht nur
/// der semantische Name, damit Modell, Layout und Werkzeuge dieselbe Sprache
/// sprechen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(
    inline,
    description = "Fill colour from the fixed list: `blue`, `green`, `red`, `yellow`, `grey`,                    `purple`, `orange`, `turquoise`."
)]
pub enum Farbe {
    /// Blau – Hervorhebung, Standard für Schritte.
    #[serde(rename = "blue", alias = "blau")]
    #[schemars(description = "Highlight, default for steps.")]
    Blau,
    /// Grün – Erfolg, Abschluss.
    #[serde(rename = "green", alias = "gruen")]
    #[schemars(description = "Success, completion.")]
    Gruen,
    /// Rot – Warnung, Fehler, Abbruch.
    #[serde(rename = "red", alias = "rot")]
    #[schemars(description = "Warning, error, abort.")]
    Rot,
    /// Gelb – Hinweis, offene Frage.
    #[serde(rename = "yellow", alias = "gelb")]
    #[schemars(description = "Hint, open question.")]
    Gelb,
    /// Grau – neutral, Hintergrund, deaktiviert.
    #[serde(rename = "grey", alias = "grau")]
    #[schemars(description = "Neutral, background, disabled.")]
    Grau,
    /// Violett – Sonderfall.
    #[serde(rename = "purple", alias = "violett")]
    #[schemars(description = "Special case.")]
    Violett,
    /// Orange – Zwischenschritt.
    #[serde(rename = "orange")]
    #[schemars(description = "Intermediate step.")]
    Orange,
    /// Türkis – Daten, Speicher.
    #[serde(rename = "turquoise", alias = "tuerkis")]
    #[schemars(description = "Data, storage.")]
    Tuerkis,
}

impl Farbe {
    /// Alle Werte, in der Reihenfolge der Dokumentation.
    pub const ALLE: [Farbe; 8] = [
        Farbe::Blau,
        Farbe::Gruen,
        Farbe::Rot,
        Farbe::Gelb,
        Farbe::Grau,
        Farbe::Violett,
        Farbe::Orange,
        Farbe::Tuerkis,
    ];

    /// Name im Modell-JSON (`blue`, `green`, …).
    pub fn name(self) -> &'static str {
        self.namen()[0]
    }

    /// Name und alter deutscher Name (für `serde` und [`Farbe::aus_name`]).
    fn namen(self) -> [&'static str; 2] {
        match self {
            Farbe::Blau => ["blue", "blau"],
            Farbe::Gruen => ["green", "gruen"],
            Farbe::Rot => ["red", "rot"],
            Farbe::Gelb => ["yellow", "gelb"],
            Farbe::Grau => ["grey", "grau"],
            Farbe::Violett => ["purple", "violett"],
            Farbe::Orange => ["orange", "orange"],
            Farbe::Tuerkis => ["turquoise", "tuerkis"],
        }
    }

    /// Umgekehrter Weg: Name aus dem Modell-JSON, deutsch weiter erlaubt.
    pub fn aus_name(name: &str) -> Option<Farbe> {
        waehle(&Farbe::ALLE, Farbe::namen, name)
    }
}

/// Ein Knoten: Id, Text, Form, optional Farbe und Gruppe.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(
    inline,
    description = "A node: id, text, shape, optional colour and group."
)]
pub struct Knoten {
    /// Eindeutige Id im Diagramm; Kanten verweisen darauf.
    #[schemars(description = "Unique id inside the diagram; edges refer to it.")]
    pub id: String,
    /// Beschriftung im Knoten (mehrzeilig mit `\n`).
    #[schemars(description = "Label inside the node; line breaks as `\\n`.")]
    pub text: String,
    /// Form; fehlt sie, ist es ein Rechteck.
    #[serde(rename = "shape", alias = "form", default)]
    #[schemars(description = "Shape of the node; default `rectangle`.")]
    pub form: Form,
    /// Füllfarbe aus fester Liste; fehlt sie, ist der Knoten neutral.
    #[serde(
        rename = "color",
        alias = "farbe",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(description = "Fill colour; default none.")]
    pub farbe: Option<Farbe>,
    /// Id einer Gruppe aus [`Diagramm::gruppen`]; fehlt sie, liegt der Knoten frei.
    #[serde(
        rename = "group",
        alias = "gruppe",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(description = "Id of a group from `groups`; default: the node is free.")]
    pub gruppe: Option<String>,
}

impl Knoten {
    /// Neuer Knoten in Rechteckform ohne Farbe und Gruppe.
    pub fn neu(id: impl Into<String>, text: impl Into<String>) -> Knoten {
        Knoten {
            id: id.into(),
            text: text.into(),
            form: Form::Rechteck,
            farbe: None,
            gruppe: None,
        }
    }
}

/// Eine Kante zwischen zwei Knoten.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(inline, description = "An edge between two nodes.")]
pub struct Kante {
    /// Id des Ausgangsknotens.
    #[serde(rename = "from", alias = "von")]
    #[schemars(description = "Id of the source node.")]
    pub von: String,
    /// Id des Zielknotens.
    #[serde(rename = "to", alias = "nach")]
    #[schemars(description = "Id of the target node.")]
    pub nach: String,
    /// Beschriftung an der Kante; fehlt sie, bleibt die Kante nackt.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(description = "Label on the edge; optional.")]
    pub text: Option<String>,
    /// Art der Kante; fehlt sie, ist es ein Pfeil.
    #[serde(rename = "kind", alias = "art", default)]
    #[schemars(description = "Kind of edge; default `arrow`.")]
    pub art: KanteArt,
}

impl Kante {
    /// Neue Kante als Pfeil ohne Text.
    pub fn neu(von: impl Into<String>, nach: impl Into<String>) -> Kante {
        Kante {
            von: von.into(),
            nach: nach.into(),
            text: None,
            art: KanteArt::Pfeil,
        }
    }
}

/// Eine Gruppe: Rahmen um die Knoten, die sie nennen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(
    inline,
    description = "A group: a frame around the nodes that name it."
)]
pub struct Gruppe {
    /// Eindeutige Id; `Knoten::gruppe` verweist darauf.
    #[schemars(description = "Unique id; nodes refer to it via `group`.")]
    pub id: String,
    /// Überschrift des Rahmens.
    #[serde(rename = "title", alias = "titel")]
    #[schemars(description = "Heading of the frame.")]
    pub titel: String,
}

impl Gruppe {
    /// Neue Gruppe mit Titel.
    pub fn neu(id: impl Into<String>, titel: impl Into<String>) -> Gruppe {
        Gruppe {
            id: id.into(),
            titel: titel.into(),
        }
    }
}

/// Ein ganzes Diagramm.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(
    inline,
    description = "A diagram as description, not as coordinates: nodes, edges, groups and the \
                   reading direction of the layout."
)]
pub struct Diagramm {
    /// Leserichtung; fehlt sie, geht es von oben nach unten.
    #[serde(rename = "direction", alias = "richtung", default)]
    #[schemars(description = "Reading direction of the layout; default `down`.")]
    pub richtung: Richtung,
    /// Die Knoten in der Reihenfolge, in der sie angelegt wurden.
    #[serde(rename = "nodes", alias = "knoten")]
    #[schemars(description = "The nodes in the order they were created (at least one).")]
    pub knoten: Vec<Knoten>,
    /// Die Kanten; fehlen sie, gibt es keine.
    #[serde(rename = "edges", alias = "kanten", default)]
    #[schemars(description = "The edges between nodes; may be empty.")]
    pub kanten: Vec<Kante>,
    /// Die Gruppen; fehlen sie, gibt es keine.
    #[serde(rename = "groups", alias = "gruppen", default)]
    #[schemars(description = "Frames around nodes; may be empty.")]
    pub gruppen: Vec<Gruppe>,
}

impl Diagramm {
    /// Ein leeres Diagramm mit der Richtung „unten“.
    pub fn leer() -> Diagramm {
        Diagramm {
            richtung: Richtung::Unten,
            knoten: Vec::new(),
            kanten: Vec::new(),
            gruppen: Vec::new(),
        }
    }

    /// Modell aus JSON lesen (etwa aus einem Werkzeugaufruf).
    ///
    /// Prüft nur die JSON-Form; die inhaltlichen Regeln stehen in [`Diagramm::pruefen`].
    pub fn aus_json(text: &str) -> Result<Diagramm, ModellFehler> {
        serde_json::from_str(text)
            .map_err(|fehler| ModellFehler::neu(format!("Modell ist kein gültiges JSON: {fehler}")))
    }

    /// Modell als JSON schreiben (Gegenstück zu [`Diagramm::aus_json`]).
    pub fn als_json(&self) -> Result<String, ModellFehler> {
        serde_json::to_string(self).map_err(|fehler| {
            ModellFehler::neu(format!("Modell lässt sich nicht schreiben: {fehler}"))
        })
    }

    /// Index des Knotens mit dieser Id.
    pub fn knoten_index(&self, id: &str) -> Option<usize> {
        self.knoten.iter().position(|k| k.id == id)
    }

    /// Gruppe mit dieser Id.
    pub fn gruppe(&self, id: &str) -> Option<&Gruppe> {
        self.gruppen.iter().find(|g| g.id == id)
    }

    /// Prüft das Modell gegen alle Regeln aus Aufgabe 16.
    ///
    /// Gesammelt werden **alle** Verstöße, nicht nur der erste: der Agent soll
    /// seinen Aufruf in einem Zug berichtigen können. Die Meldungen nennen den
    /// Ort (`nodes[2].text`) und was dort falsch ist.
    pub fn pruefen(&self) -> Result<(), ModellFehler> {
        let mut fehler = ModellFehler::leer();

        if self.knoten.len() > MAX_KNOTEN {
            fehler.anhaengen(format!(
                "zu viele Knoten: {} (höchstens {MAX_KNOTEN})",
                self.knoten.len()
            ));
        }
        if self.kanten.len() > MAX_KANTEN {
            fehler.anhaengen(format!(
                "zu viele Kanten: {} (höchstens {MAX_KANTEN})",
                self.kanten.len()
            ));
        }

        for (i, knoten) in self.knoten.iter().enumerate() {
            pruefe_id(&mut fehler, &format!("nodes[{i}].id"), &knoten.id);
            pruefe_text(&mut fehler, &format!("nodes[{i}].text"), &knoten.text);
            if let Some(gruppe) = &knoten.gruppe {
                if self.gruppe(gruppe).is_none() {
                    fehler.anhaengen(format!(
                        "nodes[{i}].group: „{gruppe}“ ist keine Gruppe dieses Diagramms"
                    ));
                }
            }
        }
        for (i, knoten) in self.knoten.iter().enumerate() {
            if let Some(vorher) = self.knoten[..i].iter().position(|k| k.id == knoten.id) {
                if !knoten.id.trim().is_empty() {
                    fehler.anhaengen(format!(
                        "nodes[{i}].id: „{}“ kommt schon in nodes[{vorher}] vor",
                        knoten.id
                    ));
                }
            }
        }

        for (i, gruppe) in self.gruppen.iter().enumerate() {
            pruefe_id(&mut fehler, &format!("groups[{i}].id"), &gruppe.id);
            pruefe_text(&mut fehler, &format!("groups[{i}].title"), &gruppe.titel);
        }
        for (i, gruppe) in self.gruppen.iter().enumerate() {
            if let Some(vorher) = self.gruppen[..i].iter().position(|g| g.id == gruppe.id) {
                if !gruppe.id.trim().is_empty() {
                    fehler.anhaengen(format!(
                        "groups[{i}].id: „{}“ kommt schon in groups[{vorher}] vor",
                        gruppe.id
                    ));
                }
            }
        }

        for (i, kante) in self.kanten.iter().enumerate() {
            if kante.von.trim().is_empty() {
                fehler.anhaengen(format!("edges[{i}].from: id fehlt"));
            } else if self.knoten_index(&kante.von).is_none() {
                fehler.anhaengen(format!(
                    "edges[{i}].from: „{}“ ist kein Knoten dieses Diagramms",
                    kante.von
                ));
            }
            if kante.nach.trim().is_empty() {
                fehler.anhaengen(format!("edges[{i}].to: id fehlt"));
            } else if self.knoten_index(&kante.nach).is_none() {
                fehler.anhaengen(format!(
                    "edges[{i}].to: „{}“ ist kein Knoten dieses Diagramms",
                    kante.nach
                ));
            }
            if kante.von == kante.nach && !kante.von.trim().is_empty() {
                fehler.anhaengen(format!(
                    "edges[{i}]: „{}“ ist mit sich selbst verbunden",
                    kante.von
                ));
            }
            if let Some(text) = &kante.text {
                pruefe_text(&mut fehler, &format!("edges[{i}].text"), text);
            }
        }

        fehler.in_ordnung()
    }
}

fn pruefe_id(fehler: &mut ModellFehler, ort: &str, id: &str) {
    if id.trim().is_empty() {
        fehler.anhaengen(format!("{ort}: id fehlt"));
        return;
    }
    if id.trim() != id {
        fehler.anhaengen(format!("{ort}: „{id}“ hat Leerzeichen am Rand"));
    }
    if hat_steuerzeichen(id) {
        fehler.anhaengen(format!("{ort}: „{id}“ enthält Steuerzeichen"));
    }
}

fn pruefe_text(fehler: &mut ModellFehler, ort: &str, text: &str) {
    let laenge = text.chars().count();
    if laenge > MAX_TEXT {
        fehler.anhaengen(format!("{ort}: {laenge} Zeichen (höchstens {MAX_TEXT})"));
    }
    if text
        .chars()
        .any(|z| z.is_control() && z != '\n' && z != '\t')
    {
        fehler.anhaengen(format!(
            "{ort}: enthält Steuerzeichen – erlaubt sind nur Zeilenumbruch und Tabulator"
        ));
    }
}

fn hat_steuerzeichen(text: &str) -> bool {
    text.chars().any(char::is_control)
}

/// Gesammelte Verstöße gegen die Modellregeln.
///
/// `Display` gibt eine Meldung mit allen Punkten aus; ein Werkzeug kann sie
/// unverändert an den Agenten weiterreichen.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ModellFehler {
    meldungen: Vec<String>,
}

impl ModellFehler {
    /// Ein Fehler mit genau einer Meldung.
    pub fn neu(meldung: impl Into<String>) -> ModellFehler {
        ModellFehler {
            meldungen: vec![meldung.into()],
        }
    }

    /// Ein Fehler ohne Meldungen; [`ModellFehler::in_ordnung`] macht daraus `Ok`.
    pub fn leer() -> ModellFehler {
        ModellFehler {
            meldungen: Vec::new(),
        }
    }

    /// Eine weitere Meldung anhängen.
    pub fn anhaengen(&mut self, meldung: impl Into<String>) {
        self.meldungen.push(meldung.into());
    }

    /// Die einzelnen Meldungen.
    pub fn meldungen(&self) -> &[String] {
        &self.meldungen
    }

    /// `Ok(())`, wenn keine Meldung gesammelt wurde, sonst `Err(self)`.
    pub fn in_ordnung(self) -> Result<(), ModellFehler> {
        if self.meldungen.is_empty() {
            Ok(())
        } else {
            Err(self)
        }
    }
}

impl fmt::Display for ModellFehler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.meldungen.len() {
            0 => write!(f, "Modell ist in Ordnung"),
            1 => write!(f, "Modell ist nicht gültig: {}", self.meldungen[0]),
            _ => {
                writeln!(f, "Modell ist nicht gültig:")?;
                for (i, meldung) in self.meldungen.iter().enumerate() {
                    if i + 1 == self.meldungen.len() {
                        write!(f, "– {meldung}")?;
                    } else {
                        writeln!(f, "– {meldung}")?;
                    }
                }
                Ok(())
            }
        }
    }
}

impl std::error::Error for ModellFehler {}

#[cfg(test)]
mod tests {
    use super::*;

    fn guetes() -> Diagramm {
        let mut diagramm = Diagramm::leer();
        diagramm.knoten = vec![
            Knoten::neu("start", "Antrag"),
            Knoten {
                form: Form::Raute,
                farbe: Some(Farbe::Blau),
                gruppe: Some("vorgang".to_string()),
                ..Knoten::neu("pruefung", "Prüfung")
            },
        ];
        diagramm.kanten = vec![Kante {
            text: Some("eingereicht".to_string()),
            art: KanteArt::Gestrichelt,
            ..Kante::neu("start", "pruefung")
        }];
        diagramm.gruppen = vec![Gruppe::neu("vorgang", "Vorgang")];
        diagramm
    }

    #[test]
    fn gueltiges_modell_kommt_durch() {
        guetes().pruefen().expect("Modell ist gültig");
    }

    #[test]
    fn json_rundlauf() {
        let diagramm = guetes();
        let json = diagramm.als_json().expect("schreiben");
        let zurueck = Diagramm::aus_json(&json).expect("lesen");
        assert_eq!(diagramm, zurueck);
        assert!(json.contains("\"shape\":\"rhombus\""), "{json}");
        assert!(json.contains("\"kind\":\"dashed\""), "{json}");
        assert!(json.contains("\"nodes\""), "{json}");
        assert!(json.contains("\"edges\""), "{json}");
        assert!(json.contains("\"groups\""), "{json}");
        assert!(json.contains("\"direction\""), "{json}");
        assert!(!json.contains("\"knoten\""), "{json}");
    }

    #[test]
    fn deutsche_schluessel_und_werte_kommen_weiter_an() {
        let diagramm = Diagramm::aus_json(
            r#"{"richtung":"rechts",
                "knoten":[{"id":"a","text":"A","form":"raute","farbe":"blau","gruppe":"g"},
                          {"id":"b","text":"B"}],
                "kanten":[{"von":"a","nach":"b","art":"gestrichelt"}],
                "gruppen":[{"id":"g","titel":"G"}]}"#,
        )
        .expect("alte Namen werden angenommen");
        assert_eq!(diagramm.richtung, Richtung::Rechts);
        assert_eq!(diagramm.knoten[0].form, Form::Raute);
        assert_eq!(diagramm.knoten[0].farbe, Some(Farbe::Blau));
        assert_eq!(diagramm.knoten[0].gruppe.as_deref(), Some("g"));
        assert_eq!(diagramm.kanten[0].art, KanteArt::Gestrichelt);
        assert_eq!(diagramm.gruppen[0].titel, "G");
        diagramm.pruefen().expect("Modell ist gültig");
    }

    #[test]
    fn englische_schluessel_und_werte_kommen_an() {
        let diagramm = Diagramm::aus_json(
            r#"{"direction":"right",
                "nodes":[{"id":"a","text":"A","shape":"rhombus","color":"blue","group":"g"},
                         {"id":"b","text":"B"}],
                "edges":[{"from":"a","to":"b","kind":"dashed","text":"weiter"}],
                "groups":[{"id":"g","title":"G"}]}"#,
        )
        .expect("englische Namen werden angenommen");
        assert_eq!(diagramm.richtung, Richtung::Rechts);
        assert_eq!(diagramm.knoten[0].form, Form::Raute);
        assert_eq!(diagramm.knoten[0].farbe, Some(Farbe::Blau));
        assert_eq!(diagramm.kanten[0].art, KanteArt::Gestrichelt);
        assert_eq!(diagramm.gruppen[0].titel, "G");
        diagramm.pruefen().expect("Modell ist gültig");
    }

    #[test]
    fn fehlendes_json_ist_eine_meldung() {
        let fehler = Diagramm::aus_json("{").expect_err("kein JSON");
        assert!(fehler.to_string().contains("kein gültiges JSON"));
    }

    #[test]
    fn doppelte_knoten_ids_werden_gemeldet() {
        let mut diagramm = guetes();
        diagramm.knoten.push(Knoten::neu("start", "nochmal"));
        let fehler = diagramm.pruefen().expect_err("doppelt");
        assert!(
            fehler
                .meldungen()
                .iter()
                .any(|m| m.contains("nodes[2].id") && m.contains("nodes[0]")),
            "{fehler}"
        );
    }

    #[test]
    fn leere_ids_werden_gemeldet() {
        let mut diagramm = Diagramm::leer();
        diagramm.knoten = vec![Knoten::neu("", "ohne Id")];
        let fehler = diagramm.pruefen().expect_err("leer");
        assert!(fehler.meldungen()[0].contains("nodes[0].id: id fehlt"));
    }

    #[test]
    fn unbekannte_kantenenden_werden_gemeldet() {
        let mut diagramm = Diagramm::leer();
        diagramm.knoten = vec![Knoten::neu("a", "A")];
        diagramm.kanten = vec![Kante::neu("a", "gibtsnicht")];
        let fehler = diagramm.pruefen().expect_err("unbekannt");
        assert!(
            fehler
                .meldungen()
                .iter()
                .any(|m| m.contains("edges[0].to") && m.contains("gibtsnicht")),
            "{fehler}"
        );
    }

    #[test]
    fn selbstverbindung_und_unbekannte_gruppe_werden_gemeldet() {
        let mut diagramm = Diagramm::leer();
        diagramm.knoten = vec![Knoten {
            gruppe: Some("fehlt".to_string()),
            ..Knoten::neu("a", "A")
        }];
        diagramm.kanten = vec![Kante::neu("a", "a")];
        let fehler = diagramm.pruefen().expect_err("zwei Verstöße");
        assert_eq!(fehler.meldungen().len(), 2, "{fehler}");
        assert!(fehler.to_string().contains("nodes[0].group"));
    }

    #[test]
    fn grenzen_werden_geprueft() {
        let mut diagramm = Diagramm::leer();
        diagramm.knoten = (0..=MAX_KNOTEN)
            .map(|i| Knoten::neu(format!("k{i}"), "x"))
            .collect();
        let fehler = diagramm.pruefen().expect_err("zu viele Knoten");
        assert!(fehler.to_string().contains("zu viele Knoten"));

        let mut diagramm = Diagramm::leer();
        diagramm.knoten = vec![Knoten::neu("a", "ä".repeat(MAX_TEXT + 1))];
        let fehler = diagramm.pruefen().expect_err("zu langer Text");
        assert!(fehler.to_string().contains("höchstens 2000"));

        let mut diagramm = Diagramm::leer();
        diagramm.knoten = vec![Knoten::neu("a", "A"), Knoten::neu("b", "B")];
        diagramm.kanten = (0..=MAX_KANTEN).map(|_| Kante::neu("a", "b")).collect();
        let fehler = diagramm.pruefen().expect_err("zu viele Kanten");
        assert!(fehler.to_string().contains("zu viele Kanten"));
    }

    #[test]
    fn steuerzeichen_und_leerzeichen_am_rand_sind_verboten() {
        let mut diagramm = Diagramm::leer();
        diagramm.knoten = vec![Knoten::neu(" a", "A"), Knoten::neu("b", "Zeile\u{0}Null")];
        let fehler = diagramm.pruefen().expect_err("verboten");
        assert!(
            fehler.to_string().contains("Leerzeichen am Rand"),
            "{fehler}"
        );
        assert!(fehler.to_string().contains("Steuerzeichen"), "{fehler}");
    }

    #[test]
    fn namen_der_werte_sind_stabil() {
        assert_eq!(Form::aus_name("cylinder"), Some(Form::Zylinder));
        assert_eq!(Farbe::aus_name("turquoise"), Some(Farbe::Tuerkis));
        assert_eq!(KanteArt::aus_name("line"), Some(KanteArt::Linie));
        assert_eq!(Richtung::aus_name("right"), Some(Richtung::Rechts));
        assert_eq!(Form::aus_name("Kreis"), None);
        // Die alten deutschen Namen gelten weiter.
        assert_eq!(Form::aus_name("zylinder"), Some(Form::Zylinder));
        assert_eq!(Farbe::aus_name("tuerkis"), Some(Farbe::Tuerkis));
        assert_eq!(KanteArt::aus_name("linie"), Some(KanteArt::Linie));
        assert_eq!(Richtung::aus_name("rechts"), Some(Richtung::Rechts));
        // Und die Ausgabe nennt nur die englischen.
        assert_eq!(Form::Zylinder.name(), "cylinder");
        assert_eq!(Farbe::Grau.name(), "grey");
        assert_eq!(KanteArt::Gestrichelt.name(), "dashed");
        assert_eq!(Richtung::Unten.name(), "down");
        assert_eq!(Farbe::ALLE.len(), 8);
        assert!(KanteArt::Gestrichelt.hat_pfeil());
        assert!(!KanteArt::Linie.hat_pfeil());
        assert!(KanteArt::Gestrichelt.ist_gestrichelt());
    }
}
