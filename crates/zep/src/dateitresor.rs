// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Geheimnisse in einer eigenen, verschlüsselten Datei – ohne Schlüsselbund
//! des Betriebssystems.
//!
//! Warum nicht der Schlüsselbund: macOS fragt nach jedem neuen Build erneut
//! nach („Immer erlauben“), und unter Linux gibt es ihn je nach Distribution
//! gar nicht. Die Datei verhält sich überall gleich.
//!
//! Zwei Betriebsarten:
//!
//! - **Mit Schlüssel vom Client** (so startet quiver das Tool): der Schlüssel
//!   kommt über stdin (siehe `quiver_tools_kern::schluessel`), die Daten liegen
//!   unter `<QUIVER_TOOL_DATA>/tresor/tresor.json`. Eine Schlüsseldatei
//!   daneben gibt es **nicht**.
//! - **Ohne Client** (Tool allein gestartet, Entwicklung): `tresor.schluessel`
//!   mit 32 zufälligen Bytes (0600) neben `tresor.json`.
//!
//! In beiden Fällen ist `tresor.json` `{"version":1,"nonce":…,"daten":…}`: die
//! Schlüssel/Wert-Liste als JSON, verschlüsselt mit XChaCha20-Poly1305 (0600).
//!
//! Was das schützt – und was nicht: Wer den Benutzer-Account hat, kann die
//! Datei lesen; dagegen hilft nur ein Passwort beim Start. Die Verschlüsselung
//! verhindert, dass beim versehentlichen Lesen der Datei (`cat`, `grep`, ein
//! Agent, eine Sicherung nur von `tresor.json`) Klartext herauskommt.
//!
//! Mehrere Prozesse dürfen gleichzeitig schreiben: jede Änderung liest die
//! Datei unter einer Dateisperre neu, ändert einen Wert und ersetzt die Datei
//! atomar (schreiben, dann umbenennen).

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine as _;
use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{Key, XChaCha20Poly1305, XNonce};
use quiver_tools_kern::schluessel::Schluessel;
use rand::RngCore;

/// Woher der Schlüssel kommt.
enum Herkunft {
    /// `tresor.schluessel` im Ordner (Tool allein gestartet).
    Datei,
    /// Der Schlüssel vom Client (Vertrag „Schlüssel vom Client“).
    Client(Schluessel),
    /// Der Client hat einen Schlüssel angekündigt, er war aber nicht lesbar.
    /// Jede Ablage-Aktion meldet das, statt mit einem falschen Schlüssel zu
    /// arbeiten.
    Unlesbar(String),
}

impl Herkunft {
    fn name(&self) -> &'static str {
        match self {
            Herkunft::Datei => "datei",
            Herkunft::Client(_) => "client",
            Herkunft::Unlesbar(_) => "unlesbar",
        }
    }
}

/// Ein Tresor in einem Ordner.
pub struct DateiTresor {
    ordner: PathBuf,
    herkunft: Herkunft,
}

impl std::fmt::Debug for DateiTresor {
    /// Nie Werte, nur der Ordner und die Art des Schlüssels.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DateiTresor")
            .field("ordner", &self.ordner)
            .field("schluessel", &self.herkunft.name())
            .finish_non_exhaustive()
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Huelle {
    version: u32,
    nonce: String,
    daten: String,
}

impl DateiTresor {
    /// Ein Tresor im Ordner `ordner`, verschlüsselt mit der Schlüsseldatei
    /// daneben (wird bei Bedarf angelegt).
    pub fn im_ordner(ordner: impl Into<PathBuf>) -> Self {
        Self {
            ordner: ordner.into(),
            herkunft: Herkunft::Datei,
        }
    }

    /// Ein Tresor im Ordner `ordner`, verschlüsselt mit dem Schlüssel vom
    /// Client (keine Schlüsseldatei daneben).
    pub fn mit_client_schluessel(ordner: impl Into<PathBuf>, schluessel: Schluessel) -> Self {
        Self {
            ordner: ordner.into(),
            herkunft: Herkunft::Client(schluessel),
        }
    }

    /// Ein Tresor, dessen Schlüssel sich nicht lesen ließ. Er legt nichts an
    /// und meldet bei jedem Zugriff denselben Grund.
    pub fn unlesbar(ordner: impl Into<PathBuf>, grund: String) -> Self {
        Self {
            ordner: ordner.into(),
            herkunft: Herkunft::Unlesbar(grund),
        }
    }

    /// Der Ordner des Tresors.
    pub fn ordner(&self) -> &Path {
        &self.ordner
    }

    /// Kommt der Schlüssel vom Client?
    pub fn mit_client_schluessel_verschluesselt(&self) -> bool {
        matches!(self.herkunft, Herkunft::Client(_))
    }

    pub fn lesen(&self, schluessel: &str) -> anyhow::Result<Option<String>> {
        let _sperre = self.sperren()?;
        Ok(self.laden()?.get(schluessel).cloned())
    }

    pub fn schreiben(&self, schluessel: &str, wert: &str) -> anyhow::Result<()> {
        let _sperre = self.sperren()?;
        let mut werte = self.laden()?;
        werte.insert(schluessel.to_string(), wert.to_string());
        self.speichern(&werte)
    }

    pub fn loeschen(&self, schluessel: &str) -> anyhow::Result<()> {
        let _sperre = self.sperren()?;
        let mut werte = self.laden()?;
        if werte.remove(schluessel).is_some() {
            self.speichern(&werte)?;
        }
        Ok(())
    }

    /// Einmaliger Umzug: liegt am alten Ort noch ein Tresor (Dateischlüssel und
    /// Werte) und hier noch nichts, wird er entschlüsselt, hier verschlüsselt
    /// abgelegt, zurückgelesen und erst dann am alten Ort gelöscht.
    ///
    /// Schlägt etwas fehl, bleibt der alte Tresor unangetastet; der Aufrufer
    /// warnt und arbeitet mit einem leeren neuen Tresor weiter.
    pub fn umzug_aus(&self, alt: &Path) -> Result<bool, String> {
        // Am neuen Ort liegt schon etwas: nichts anfassen.
        if self.ordner.join("tresor.json").exists() {
            return Ok(false);
        }
        // Am alten Ort gibt es nichts umzuziehen.
        if !alt.join("tresor.json").exists() {
            return Ok(false);
        }
        if alt == self.ordner {
            return Ok(false);
        }

        let alter = DateiTresor::im_ordner(alt);
        let werte = {
            let _sperre = alter
                .sperren()
                .map_err(|fehler| format!("Der alte Tresor ließ sich nicht sperren: {fehler}"))?;
            alter
                .laden()
                .map_err(|fehler| format!("Der alte Tresor ließ sich nicht lesen: {fehler}"))?
        };

        {
            let _sperre = self
                .sperren()
                .map_err(|fehler| format!("Der neue Tresor ließ sich nicht sperren: {fehler}"))?;
            self.speichern(&werte)
                .map_err(|fehler| format!("Der neue Tresor ließ sich nicht schreiben: {fehler}"))?;
            let zurueck = self.laden().map_err(|fehler| {
                format!("Der neue Tresor ließ sich nicht zurücklesen: {fehler}")
            })?;
            if zurueck != werte {
                return Err(
                    "Der neue Tresor enthält nach dem Schreiben nicht dieselben Werte.".to_string(),
                );
            }
        }

        // Erst jetzt: alt weg (Schlüssel, Werte, Sperre, Ordner).
        for name in ["tresor.json", "tresor.schluessel", "tresor.sperre"] {
            let _ = fs::remove_file(alt.join(name));
        }
        let _ = fs::remove_dir(alt);
        Ok(true)
    }

    // ------------------------------------------------------------ innen

    fn ordner_anlegen(&self) -> anyhow::Result<()> {
        // Ohne lesbaren Schlüssel wird nichts angelegt: das Programm beendet
        // sich ohnehin gleich mit dem Grund.
        if let Herkunft::Unlesbar(grund) = &self.herkunft {
            return Err(anyhow::anyhow!("{grund}"));
        }
        fs::create_dir_all(&self.ordner)?;
        rechte(&self.ordner, 0o700);
        Ok(())
    }

    /// Eine Sperre über alle Prozesse (`tresor.sperre`), solange der Wert lebt.
    fn sperren(&self) -> anyhow::Result<File> {
        self.ordner_anlegen()?;
        let datei = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.ordner.join("tresor.sperre"))?;
        datei.lock()?;
        Ok(datei)
    }

    /// Der Schlüssel: vom Client oder aus der Datei daneben.
    fn schluessel(&self) -> anyhow::Result<[u8; 32]> {
        match &self.herkunft {
            Herkunft::Client(schluessel) => Ok(*schluessel.bytes()),
            Herkunft::Unlesbar(grund) => Err(anyhow::anyhow!("{grund}")),
            Herkunft::Datei => self.schluessel_aus_datei(),
        }
    }

    fn schluessel_aus_datei(&self) -> anyhow::Result<[u8; 32]> {
        let pfad = self.ordner.join("tresor.schluessel");
        match fs::read(&pfad) {
            Ok(bytes) => bytes
                .try_into()
                .map_err(|_| anyhow::anyhow!("{} ist beschädigt", pfad.display())),
            Err(fehler) if fehler.kind() == std::io::ErrorKind::NotFound => {
                // Ein Tresor **ohne** Schlüssel wird nie stillschweigend mit
                // einem neuen Schlüssel überschrieben: die Werte wären sonst
                // endgültig verloren, ohne dass es jemand merkt (Härtung
                // Paket 4, wie mcp-quiver). Beide Dateien bleiben unberührt.
                if self.ordner.join("tresor.json").exists() {
                    return Err(anyhow::anyhow!(
                        "Der Schlüssel des Tresors fehlt ({}). Die Tresor-Datei bleibt unberührt \
                         – bitte im quiver-Fenster unter Tools den Eintrag erneut anmelden oder \
                         die Datei tresor.schluessel aus einer Sicherung zurückspielen.",
                        pfad.display()
                    ));
                }
                let mut neu = [0u8; 32];
                rand::rng().fill_bytes(&mut neu);
                schreiben_atomar(&pfad, &neu)?;
                Ok(neu)
            }
            Err(fehler) => Err(fehler.into()),
        }
    }

    fn laden(&self) -> anyhow::Result<BTreeMap<String, String>> {
        let pfad = self.ordner.join("tresor.json");
        let text = match fs::read_to_string(&pfad) {
            Ok(text) => text,
            Err(fehler) if fehler.kind() == std::io::ErrorKind::NotFound => {
                return Ok(BTreeMap::new())
            }
            Err(fehler) => return Err(fehler.into()),
        };
        let huelle: Huelle = serde_json::from_str(&text)
            .map_err(|_| anyhow::anyhow!("{} ist beschädigt", pfad.display()))?;
        let nonce = B64
            .decode(&huelle.nonce)
            .ok()
            .filter(|nonce| nonce.len() == 24)
            .ok_or_else(|| anyhow::anyhow!("{} ist beschädigt", pfad.display()))?;
        let daten = B64
            .decode(&huelle.daten)
            .map_err(|_| anyhow::anyhow!("{} ist beschädigt", pfad.display()))?;
        let schluessel = self.schluessel()?;
        let entschluesselt = XChaCha20Poly1305::new(Key::from_slice(&schluessel))
            .decrypt(XNonce::from_slice(&nonce), daten.as_ref());
        let klar = match entschluesselt {
            Ok(klar) => klar,
            Err(_) => {
                // Passt der Schlüssel nicht zur Datei, wird sie beiseitegelegt
                // und mit leerem Tresor weitergearbeitet – neu anmelden statt
                // abstürzen, nie löschen. Das gilt für den Schlüssel vom
                // Client; mit Dateischlüssel bleibt es beim klaren Fehler.
                if matches!(self.herkunft, Herkunft::Client(_)) {
                    self.beiseitelegen(&pfad);
                    return Ok(BTreeMap::new());
                }
                return Err(anyhow::anyhow!(
                    "{} lässt sich nicht entschlüsseln (passt tresor.schluessel?)",
                    pfad.display()
                ));
            }
        };
        serde_json::from_slice(&klar)
            .map_err(|_| anyhow::anyhow!("{} ist beschädigt", pfad.display()))
    }

    /// Eine nicht entschlüsselbare Datei umbenennen (`tresor.json.unlesbar-<UTC>`)
    /// und warnen. Nie löschen, nie abstürzen.
    fn beiseitelegen(&self, pfad: &Path) {
        let ziel = pfad.with_file_name(format!(
            "tresor.json.unlesbar-{}",
            jiff::Timestamp::now().strftime("%Y%m%dT%H%M%SZ")
        ));
        match fs::rename(pfad, &ziel) {
            Ok(()) => eprintln!(
                "Warnung: Die Tresor-Datei passt nicht zum Schlüssel des Clients und liegt jetzt \
                 als {} – bitte im quiver-Fenster erneut anmelden.",
                ziel.display()
            ),
            Err(fehler) => eprintln!(
                "Warnung: Die Tresor-Datei {} passt nicht zum Schlüssel des Clients und ließ sich \
                 nicht beiseitelegen ({fehler}) – bitte im quiver-Fenster erneut anmelden.",
                pfad.display()
            ),
        }
    }

    fn speichern(&self, werte: &BTreeMap<String, String>) -> anyhow::Result<()> {
        let schluessel = self.schluessel()?;
        let mut nonce = [0u8; 24];
        rand::rng().fill_bytes(&mut nonce);
        let klar = serde_json::to_vec(werte)?;
        let daten = XChaCha20Poly1305::new(Key::from_slice(&schluessel))
            .encrypt(XNonce::from_slice(&nonce), klar.as_ref())
            .map_err(|_| anyhow::anyhow!("Verschlüsseln fehlgeschlagen"))?;
        let huelle = Huelle {
            version: 1,
            nonce: B64.encode(nonce),
            daten: B64.encode(daten),
        };
        schreiben_atomar(
            &self.ordner.join("tresor.json"),
            serde_json::to_string(&huelle)?.as_bytes(),
        )
    }
}

/// Erst in eine temporäre Datei (0600), dann umbenennen – nie halb geschrieben.
fn schreiben_atomar(pfad: &Path, inhalt: &[u8]) -> anyhow::Result<()> {
    let mut zwischen = pfad.as_os_str().to_owned();
    zwischen.push(format!(".{}.neu", std::process::id()));
    let zwischen = PathBuf::from(zwischen);
    {
        let mut optionen = OpenOptions::new();
        optionen.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            optionen.mode(0o600);
        }
        let mut datei = optionen.open(&zwischen)?;
        datei.write_all(inhalt)?;
        datei.sync_all()?;
    }
    fs::rename(&zwischen, pfad)?;
    rechte(pfad, 0o600);
    Ok(())
}

/// Nur der Benutzer: Unix 0700/0600, Windows eine DACL nur für den Benutzer.
fn rechte(pfad: &Path, modus: u32) {
    if let Err(fehler) = quiver_tools_kern::rechte::setzen(pfad, modus) {
        eprintln!(
            "Warnung: Rechte von {} nicht setzbar: {fehler}",
            pfad.display()
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GEHEIM: &str = "streng-geheim-4711";

    fn client_schluessel() -> Schluessel {
        Schluessel::aus_hex(&"ab".repeat(32)).unwrap()
    }

    #[test]
    fn rundlauf_und_kein_klartext_auf_der_platte() {
        let ordner = tempfile::tempdir().unwrap();
        let tresor = DateiTresor::im_ordner(ordner.path().join("t"));
        assert_eq!(tresor.lesen("a").unwrap(), None);
        tresor.schreiben("a", GEHEIM).unwrap();
        tresor.schreiben("b", "zwei").unwrap();
        assert_eq!(tresor.lesen("a").unwrap().as_deref(), Some(GEHEIM));

        // Ein zweiter Tresor auf demselben Ordner (anderer Prozess) sieht es.
        let zweiter = DateiTresor::im_ordner(ordner.path().join("t"));
        assert_eq!(zweiter.lesen("b").unwrap().as_deref(), Some("zwei"));

        let roh = fs::read_to_string(ordner.path().join("t/tresor.json")).unwrap();
        assert!(!roh.contains("streng-geheim"), "Klartext in der Datei");
        assert!(!roh.contains("\"a\""), "Schlüsselnamen im Klartext");

        tresor.loeschen("a").unwrap();
        assert_eq!(zweiter.lesen("a").unwrap(), None);
        tresor.loeschen("gibt-es-nicht").unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn nur_der_benutzer_darf_lesen() {
        use std::os::unix::fs::PermissionsExt;
        let ordner = tempfile::tempdir().unwrap();
        let tresor = DateiTresor::im_ordner(ordner.path().join("t"));
        tresor.schreiben("a", "x").unwrap();
        for (datei, soll) in [
            ("", 0o700),
            ("tresor.json", 0o600),
            ("tresor.schluessel", 0o600),
        ] {
            let modus = fs::metadata(ordner.path().join("t").join(datei))
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(modus, soll, "{datei}");
        }
    }

    #[test]
    fn ein_fehlender_schluessel_wird_gemeldet_und_nichts_angelegt() {
        let ordner = tempfile::tempdir().unwrap();
        let tresor = DateiTresor::im_ordner(ordner.path());
        tresor.schreiben("a", GEHEIM).unwrap();

        // Der Schlüssel verschwindet (Sicherung zurückgespielt, Platte getauscht).
        let schluessel = ordner.path().join("tresor.schluessel");
        fs::remove_file(&schluessel).unwrap();
        let daten = fs::read(ordner.path().join("tresor.json")).unwrap();

        let fehler = tresor.lesen("a").unwrap_err().to_string();
        assert!(fehler.contains("Schlüssel"), "{fehler}");
        assert!(fehler.contains("unberührt"), "{fehler}");
        assert!(fehler.contains("quiver-Fenster"), "{fehler}");
        assert!(!fehler.contains(GEHEIM));

        // Nie ein neuer Schlüssel, nie eine geänderte Datei.
        assert!(!schluessel.exists(), "es wurde ein neuer Schlüssel erzeugt");
        assert_eq!(fs::read(ordner.path().join("tresor.json")).unwrap(), daten);
    }

    #[test]
    fn ein_falscher_schluessel_wird_gemeldet_ohne_inhalt() {
        let ordner = tempfile::tempdir().unwrap();
        let tresor = DateiTresor::im_ordner(ordner.path());
        tresor.schreiben("a", GEHEIM).unwrap();
        fs::write(ordner.path().join("tresor.schluessel"), [7u8; 32]).unwrap();
        let fehler = tresor.lesen("a").unwrap_err().to_string();
        assert!(fehler.contains("entschlüsseln"), "{fehler}");
        assert!(!fehler.contains("streng-geheim"));
    }

    #[test]
    fn gleichzeitige_schreiber_verlieren_nichts() {
        let ordner = tempfile::tempdir().unwrap();
        let pfad = ordner.path().to_path_buf();
        let faeden: Vec<_> = (0..8)
            .map(|nummer| {
                let pfad = pfad.clone();
                std::thread::spawn(move || {
                    let tresor = DateiTresor::im_ordner(pfad);
                    for runde in 0..10 {
                        tresor.schreiben(&format!("{nummer}-{runde}"), "x").unwrap();
                    }
                })
            })
            .collect();
        for faden in faeden {
            faden.join().unwrap();
        }
        let tresor = DateiTresor::im_ordner(pfad);
        for nummer in 0..8 {
            for runde in 0..10 {
                assert!(tresor
                    .lesen(&format!("{nummer}-{runde}"))
                    .unwrap()
                    .is_some());
            }
        }
    }

    // ------------------------------------------------- Schlüssel vom Client

    #[test]
    fn mit_client_schluessel_rundlauf_ohne_schluesseldatei() {
        let ordner = tempfile::tempdir().unwrap();
        let tresor =
            DateiTresor::mit_client_schluessel(ordner.path().join("t"), client_schluessel());
        assert_eq!(tresor.lesen("a").unwrap(), None);
        tresor.schreiben("a", GEHEIM).unwrap();
        assert_eq!(tresor.lesen("a").unwrap().as_deref(), Some(GEHEIM));

        // Ein zweiter Tresor mit demselben Schlüssel liest dasselbe.
        let zweiter =
            DateiTresor::mit_client_schluessel(ordner.path().join("t"), client_schluessel());
        assert_eq!(zweiter.lesen("a").unwrap().as_deref(), Some(GEHEIM));

        assert!(
            !ordner.path().join("t/tresor.schluessel").exists(),
            "mit dem Schlüssel vom Client entsteht keine Schlüsseldatei"
        );
        let roh = fs::read_to_string(ordner.path().join("t/tresor.json")).unwrap();
        assert!(!roh.contains("streng-geheim"), "Klartext in der Datei");
    }

    #[test]
    fn ein_falscher_client_schluessel_legt_die_datei_beiseite_und_arbeitet_leer_weiter() {
        let ordner = tempfile::tempdir().unwrap();
        let ordner = ordner.path().join("t");
        DateiTresor::mit_client_schluessel(&ordner, client_schluessel())
            .schreiben("a", GEHEIM)
            .unwrap();
        let vorher = fs::read(ordner.join("tresor.json")).unwrap();

        let fremd = Schluessel::aus_hex(&"cd".repeat(32)).unwrap();
        let tresor = DateiTresor::mit_client_schluessel(&ordner, fremd);
        // Kein Absturz, leerer Tresor.
        assert_eq!(tresor.lesen("a").unwrap(), None);

        let beiseite: Vec<_> = fs::read_dir(&ordner)
            .unwrap()
            .flatten()
            .map(|eintrag| eintrag.file_name().to_string_lossy().to_string())
            .filter(|name| name.starts_with("tresor.json.unlesbar-"))
            .collect();
        assert_eq!(
            beiseite.len(),
            1,
            "die alte Datei liegt beiseite: {beiseite:?}"
        );
        assert_eq!(
            fs::read(ordner.join(&beiseite[0])).unwrap(),
            vorher,
            "die beiseitegelegte Datei ist unverändert"
        );
        assert!(
            !ordner.join("tresor.json").exists(),
            "die alte Datei wurde nicht gelöscht, sondern umbenannt"
        );
    }

    #[test]
    fn ein_unlesbarer_schluessel_meldet_sich_und_legt_nichts_an() {
        let ordner = tempfile::tempdir().unwrap();
        let tresor =
            DateiTresor::unlesbar(ordner.path().join("t"), "Der Schlüssel fehlt.".to_string());
        let fehler = tresor.lesen("a").unwrap_err().to_string();
        assert!(fehler.contains("Schlüssel fehlt"), "{fehler}");
        assert!(!ordner.path().join("t").exists(), "es wurde etwas angelegt");
    }

    #[test]
    fn umzug_aus_dem_alten_ordner_uebernimmt_die_werte_und_loescht_alt() {
        let temp = tempfile::tempdir().unwrap();
        let alt = temp.path().join("alt/tresor");
        let alter = DateiTresor::im_ordner(&alt);
        alter.schreiben("a", GEHEIM).unwrap();
        alter.schreiben("b", "zwei").unwrap();
        assert!(alt.join("tresor.schluessel").exists());

        let neu =
            DateiTresor::mit_client_schluessel(temp.path().join("neu/tresor"), client_schluessel());
        assert!(neu.umzug_aus(&alt).unwrap(), "der Umzug hat stattgefunden");

        assert_eq!(neu.lesen("a").unwrap().as_deref(), Some(GEHEIM));
        assert_eq!(neu.lesen("b").unwrap().as_deref(), Some("zwei"));
        assert!(!alt.join("tresor.json").exists(), "der alte Tresor ist weg");
        assert!(!alt.join("tresor.schluessel").exists());
        assert!(!alt.exists(), "der alte Ordner ist weg");
        assert!(!neu.ordner().join("tresor.schluessel").exists());
    }

    #[test]
    fn ein_kaputter_alter_tresor_bleibt_liegen_und_der_neue_ist_leer() {
        let temp = tempfile::tempdir().unwrap();
        let alt = temp.path().join("alt/tresor");
        DateiTresor::im_ordner(&alt).schreiben("a", GEHEIM).unwrap();
        // Der Schlüssel des alten Tresors fehlt.
        fs::remove_file(alt.join("tresor.schluessel")).unwrap();
        let daten = fs::read(alt.join("tresor.json")).unwrap();

        let neu =
            DateiTresor::mit_client_schluessel(temp.path().join("neu/tresor"), client_schluessel());
        let fehler = neu.umzug_aus(&alt).unwrap_err();
        assert!(
            fehler.contains("nicht lesen") || fehler.contains("Schlüssel"),
            "{fehler}"
        );
        assert!(!fehler.contains(GEHEIM));

        // Alt bleibt unangetastet, neu bleibt leer.
        assert_eq!(fs::read(alt.join("tresor.json")).unwrap(), daten);
        assert_eq!(neu.lesen("a").unwrap(), None);
    }

    #[test]
    fn ein_umzug_ueberschreibt_einen_vorhandenen_neuen_tresor_nicht() {
        let temp = tempfile::tempdir().unwrap();
        let alt = temp.path().join("alt/tresor");
        DateiTresor::im_ordner(&alt).schreiben("a", "alt").unwrap();

        let neu =
            DateiTresor::mit_client_schluessel(temp.path().join("neu/tresor"), client_schluessel());
        neu.schreiben("a", "neu").unwrap();
        assert!(!neu.umzug_aus(&alt).unwrap(), "nichts umgezogen");
        assert_eq!(neu.lesen("a").unwrap().as_deref(), Some("neu"));
        assert!(alt.join("tresor.json").exists(), "der alte bleibt liegen");
    }
}
