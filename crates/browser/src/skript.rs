// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Aus Schritten wird Code: Playwright (TypeScript bzw. Node) oder Selenium
//! (Python), jeweils als **Test** (mit Prüfungen) oder als **Skript** (mit
//! Parametern, etwa für wiederkehrende Konfiguration).
//!
//! Selektoren: der erste eindeutige Kandidat in der Reihenfolge, die zum
//! Werkzeug passt; ist keiner eindeutig, steht ein `TODO` im Code und ein
//! Hinweis in der Antwort. Geheimes kommt immer aus der Umgebung.

use std::collections::BTreeMap;

use crate::aufzeichnung::{kennung, Pruefung, Schritt, Selektor, Wert, Ziel};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Playwright,
    Selenium,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Art {
    Test,
    Skript,
}

/// Das Ergebnis.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ausgabe {
    pub dateiname: String,
    pub code: String,
    /// Für den Agenten: was zu tun bleibt.
    pub hinweise: Vec<String>,
    /// Parameter (nur `Art::Skript`): Name → Vorgabe.
    pub parameter: BTreeMap<String, String>,
    /// Umgebungsvariablen für Geheimes.
    pub umgebung: Vec<String>,
}

/// Code erzeugen.
pub fn erzeugen(format: Format, art: Art, name: &str, schritte: &[Schritt]) -> Ausgabe {
    let mut sammler = Sammler::neu(art);
    sammler.parameter_sammeln(schritte);
    match format {
        Format::Playwright => playwright(&mut sammler, name, schritte),
        Format::Selenium => selenium(&mut sammler, name, schritte),
    }
}

/// Was beim Erzeugen anfällt.
struct Sammler {
    art: Art,
    hinweise: Vec<String>,
    /// Feld-Beschreibung (Index des Schritts) → Parametername.
    zuordnung: BTreeMap<usize, String>,
    parameter: BTreeMap<String, String>,
    umgebung: Vec<String>,
}

impl Sammler {
    fn neu(art: Art) -> Sammler {
        Sammler {
            art,
            hinweise: Vec::new(),
            zuordnung: BTreeMap::new(),
            parameter: BTreeMap::new(),
            umgebung: Vec::new(),
        }
    }

    /// Jeder getippte Text wird im Skript zum Parameter.
    fn parameter_sammeln(&mut self, schritte: &[Schritt]) {
        for (i, schritt) in schritte.iter().enumerate() {
            match schritt {
                Schritt::Fuellen {
                    ziel,
                    wert: Wert::Text { text },
                    ..
                } if self.art == Art::Skript => {
                    let basis = kennung(ziel.as_ref().map(|z| z.name.as_str()).unwrap_or("text"));
                    let name = frei(&basis, |n| self.parameter.contains_key(n));
                    self.parameter.insert(name.clone(), text.clone());
                    self.zuordnung.insert(i, name);
                }
                Schritt::Fuellen {
                    wert: Wert::Geheim { variable },
                    ..
                } if !self.umgebung.contains(variable) => {
                    self.umgebung.push(variable.clone());
                }
                _ => {}
            }
        }
        if !self.umgebung.is_empty() {
            self.hinweise.push(format!(
                "Geheime Werte kommen aus der Umgebung: {} – vor dem Lauf setzen.",
                self.umgebung.join(", ")
            ));
        }
    }

    /// Den passenden Selektor wählen; ohne eindeutigen ein Hinweis.
    fn waehlen<'a>(
        &mut self,
        ziel: &'a Ziel,
        reihenfolge: &dyn Fn(&Selektor) -> u8,
    ) -> Option<&'a Selektor> {
        let mut liste: Vec<&Selektor> = ziel.selektoren.iter().collect();
        liste.sort_by_key(|s| reihenfolge(s));
        let gewaehlt = liste
            .iter()
            .copied()
            .find(|s| s.eindeutig())
            .or_else(|| liste.first().copied());
        if gewaehlt.is_none_or(|s| !s.eindeutig()) {
            self.hinweise.push(format!(
                "Für {} gibt es keinen eindeutigen Selektor – im Code mit TODO markiert.",
                ziel.beschreibung()
            ));
        }
        gewaehlt
    }
}

/// Ein freier Name: `name`, sonst `name_2`, `name_3` …
fn frei(basis: &str, belegt: impl Fn(&str) -> bool) -> String {
    if !belegt(basis) {
        return basis.to_string();
    }
    (2..)
        .map(|i| format!("{basis}_{i}"))
        .find(|n| !belegt(n))
        .expect("unendlich viele Namen")
}

/// Ein String-Literal für JS/TS und Python (JSON ist in beiden gültig).
fn lit(text: &str) -> String {
    serde_json::to_string(text).expect("String")
}

// ------------------------------------------------------------- Playwright

/// Rollen, die Playwright als ARIA-Rolle kennt.
const PW_ROLLEN: &[&str] = &[
    "alert",
    "article",
    "banner",
    "button",
    "cell",
    "checkbox",
    "columnheader",
    "combobox",
    "complementary",
    "contentinfo",
    "dialog",
    "form",
    "grid",
    "gridcell",
    "group",
    "heading",
    "img",
    "link",
    "list",
    "listbox",
    "listitem",
    "main",
    "menu",
    "menuitem",
    "menuitemcheckbox",
    "menuitemradio",
    "navigation",
    "option",
    "paragraph",
    "progressbar",
    "radio",
    "region",
    "row",
    "searchbox",
    "separator",
    "slider",
    "spinbutton",
    "switch",
    "tab",
    "table",
    "tabpanel",
    "textbox",
    "tooltip",
    "tree",
    "treeitem",
];

fn pw_rolle(rolle: &str) -> Option<&str> {
    let rolle = if rolle == "image" { "img" } else { rolle };
    PW_ROLLEN.iter().copied().find(|r| *r == rolle)
}

fn pw_reihenfolge(s: &Selektor) -> u8 {
    match s {
        Selektor::Testid { .. } => 0,
        Selektor::Rolle { rolle, .. } if pw_rolle(rolle).is_some() => 1,
        Selektor::Label { .. } => 2,
        Selektor::Platzhalter { .. } => 3,
        Selektor::Text { .. } => 4,
        Selektor::Css { .. } => 5,
        Selektor::Rolle { .. } => 9,
    }
}

fn pw_locator(s: &Selektor) -> String {
    match s {
        Selektor::Testid { attribut, wert, .. } if attribut == "data-testid" => {
            format!("page.getByTestId({})", lit(wert))
        }
        Selektor::Testid { attribut, wert, .. } => {
            format!(
                "page.locator({})",
                lit(&format!("[{attribut}={}]", lit(wert)))
            )
        }
        Selektor::Rolle { rolle, name, .. } => format!(
            "page.getByRole({}, {{ name: {}, exact: true }})",
            lit(pw_rolle(rolle).unwrap_or(rolle)),
            lit(name)
        ),
        Selektor::Label { wert, .. } => {
            format!("page.getByLabel({}, {{ exact: true }})", lit(wert))
        }
        Selektor::Platzhalter { wert, .. } => {
            format!("page.getByPlaceholder({}, {{ exact: true }})", lit(wert))
        }
        Selektor::Text { wert, .. } => format!("page.getByText({}, {{ exact: true }})", lit(wert)),
        Selektor::Css { wert, .. } => format!("page.locator({})", lit(wert)),
    }
}

/// Ziel als Locator-Ausdruck, mit TODO, wenn er nicht eindeutig ist.
fn pw_ziel(s: &mut Sammler, ziel: &Ziel) -> (String, Option<String>) {
    match s.waehlen(ziel, &pw_reihenfolge) {
        Some(sel) if sel.eindeutig() => (pw_locator(sel), None),
        Some(sel) => (
            format!("{}.first()", pw_locator(sel)),
            Some(format!(
                "// TODO: Selektor für {} nicht eindeutig",
                ziel.beschreibung()
            )),
        ),
        None => (
            "page.locator(\"TODO\")".into(),
            Some(format!(
                "// TODO: kein Selektor für {}",
                ziel.beschreibung()
            )),
        ),
    }
}

/// Tastenkürzel in Playwright-Schreibweise (`Mod` → `ControlOrMeta`).
pub fn pw_taste(kuerzel: &str) -> String {
    kuerzel
        .split('+')
        .map(|teil| match teil.trim().to_ascii_lowercase().as_str() {
            "mod" => "ControlOrMeta".to_string(),
            "ctrl" | "control" | "strg" => "Control".into(),
            "cmd" | "meta" | "command" => "Meta".into(),
            "alt" | "option" => "Alt".into(),
            "shift" | "umschalt" => "Shift".into(),
            "esc" | "escape" => "Escape".into(),
            "entf" | "delete" => "Delete".into(),
            "pos1" | "home" => "Home".into(),
            "ende" | "end" => "End".into(),
            "leer" | "space" => "Space".into(),
            "enter" => "Enter".into(),
            "tab" => "Tab".into(),
            "backspace" => "Backspace".into(),
            "up" | "arrowup" => "ArrowUp".into(),
            "down" | "arrowdown" => "ArrowDown".into(),
            "left" | "arrowleft" => "ArrowLeft".into(),
            "right" | "arrowright" => "ArrowRight".into(),
            "pageup" => "PageUp".into(),
            "pagedown" => "PageDown".into(),
            _ => teil.trim().to_string(),
        })
        .collect::<Vec<_>>()
        .join("+")
}

fn pw_wert(s: &Sammler, i: usize, wert: &Wert) -> String {
    match wert {
        Wert::Geheim { variable } => format!("process.env.{variable} ?? \"\""),
        Wert::Text { text } => match s.zuordnung.get(&i) {
            Some(name) => format!("p.{name}"),
            None => lit(text),
        },
    }
}

fn playwright(s: &mut Sammler, name: &str, schritte: &[Schritt]) -> Ausgabe {
    let mut zeilen: Vec<String> = Vec::new();
    for (i, schritt) in schritte.iter().enumerate() {
        pw_schritt(s, i, schritt, &mut zeilen);
    }
    let einzug = "  ";
    let koerper: String = zeilen
        .iter()
        .map(|z| {
            if z.is_empty() {
                "\n".to_string()
            } else {
                format!("{einzug}{z}\n")
            }
        })
        .collect();
    let slug = kennung(name);
    let (dateiname, code) = match s.art {
        Art::Test => {
            let datei = format!("{}.spec.ts", slug.replace('_', "-"));
            let code = format!(
                "// {name} – aufgezeichnet mit quiver-browser.\n\
                 // Aufruf: npx playwright test {datei}\n\
                 import {{ test, expect }} from \"@playwright/test\";\n\n\
                 test({titel}, async ({{ page }}) => {{\n{koerper}}});\n",
                titel = lit(name),
            );
            (datei, code)
        }
        Art::Skript => {
            let datei = format!("{}.mjs", slug.replace('_', "-"));
            let aufruf: String = s.parameter.keys().map(|n| format!(" [--{n} …]")).collect();
            let optionen: String = s
                .parameter
                .iter()
                .map(|(n, v)| format!("    {n}: {{ type: \"string\", default: {} }},\n", lit(v)))
                .collect();
            let umgebung: String = s
                .umgebung
                .iter()
                .map(|v| {
                    format!(
                        "if (!process.env.{v}) throw new Error(\"Umgebungsvariable {v} fehlt.\");\n"
                    )
                })
                .collect();
            (
                datei.clone(),
                format!(
                    "// {name} – aufgezeichnet mit quiver-browser.\n\
                     // Aufruf: node {datei}{aufruf}\n\
                     // Braucht: npm install playwright && npx playwright install chromium\n\
                     import {{ parseArgs }} from \"node:util\";\n\
                     import {{ chromium }} from \"playwright\";\n\n\
                     const {{ values: p }} = parseArgs({{\n  options: {{\n{optionen}  }},\n}});\n\
                     {umgebung}\n\
                     const browser = await chromium.launch({{ headless: false }});\n\
                     const page = await browser.newPage();\n\
                     try {{\n{koerper}}} finally {{\n  await browser.close();\n}}\n"
                ),
            )
        }
    };
    Ausgabe {
        dateiname,
        code,
        hinweise: s.hinweise.clone(),
        parameter: s.parameter.clone(),
        umgebung: s.umgebung.clone(),
    }
}

fn pw_schritt(s: &mut Sammler, i: usize, schritt: &Schritt, zeilen: &mut Vec<String>) {
    let mit = |s: &mut Sammler, ziel: &Ziel, aufruf: &str, zeilen: &mut Vec<String>| {
        let (locator, todo) = pw_ziel(s, ziel);
        zeilen.extend(todo);
        zeilen.push(format!("await {locator}{aufruf};"));
    };
    match schritt {
        Schritt::Oeffnen { url } => zeilen.push(format!("await page.goto({});", lit(url))),
        Schritt::Klicken {
            ziel,
            anzahl,
            knopf,
        } => {
            let aufruf = match (anzahl, knopf.as_str()) {
                (2, _) => ".dblclick()".to_string(),
                (_, "rechts") => ".click({ button: \"right\" })".into(),
                (_, "mitte") => ".click({ button: \"middle\" })".into(),
                _ => ".click()".into(),
            };
            mit(s, ziel, &aufruf, zeilen);
        }
        Schritt::Fuellen {
            ziel,
            wert,
            ersetzen,
            absenden,
        } => {
            let v = pw_wert(s, i, wert);
            match ziel {
                Some(ziel) => {
                    let (locator, todo) = pw_ziel(s, ziel);
                    zeilen.extend(todo);
                    let leer = matches!(wert, Wert::Text { text } if text.is_empty());
                    if !leer {
                        let methode = if *ersetzen {
                            "fill"
                        } else {
                            "pressSequentially"
                        };
                        zeilen.push(format!("await {locator}.{methode}({v});"));
                    }
                    if *absenden {
                        zeilen.push(format!("await {locator}.press(\"Enter\");"));
                    }
                }
                None => {
                    zeilen.push(format!("await page.keyboard.type({v});"));
                    if *absenden {
                        zeilen.push("await page.keyboard.press(\"Enter\");".into());
                    }
                }
            }
        }
        Schritt::Auswaehlen { ziel, werte } => {
            let labels: Vec<String> = werte
                .iter()
                .map(|w| format!("{{ label: {} }}", lit(w)))
                .collect();
            let arg = if labels.len() == 1 {
                labels[0].clone()
            } else {
                format!("[{}]", labels.join(", "))
            };
            mit(s, ziel, &format!(".selectOption({arg})"), zeilen);
        }
        Schritt::Haken { ziel, an } => mit(s, ziel, &format!(".setChecked({an})"), zeilen),
        Schritt::Taste { taste, wiederholen } => {
            let druck = format!("await page.keyboard.press({});", lit(&pw_taste(taste)));
            if *wiederholen > 1 {
                zeilen.push(format!("for (let i = 0; i < {wiederholen}; i++) {druck}"));
            } else {
                zeilen.push(druck);
            }
        }
        Schritt::Pruefen { pruefung } => pw_pruefung(s, pruefung, zeilen),
        Schritt::Abschnitt { name } => {
            zeilen.push(String::new());
            zeilen.push(format!("// --- {name} ---"));
        }
    }
}

fn pw_pruefung(s: &mut Sammler, pruefung: &Pruefung, zeilen: &mut Vec<String>) {
    let test = s.art == Art::Test;
    match pruefung {
        Pruefung::TextSichtbar { text } => zeilen.push(if test {
            format!(
                "await expect(page.getByText({}).first()).toBeVisible();",
                lit(text)
            )
        } else {
            format!("await page.getByText({}).first().waitFor();", lit(text))
        }),
        Pruefung::Url { enthaelt } => zeilen.push(if test {
            format!("expect(page.url()).toContain({});", lit(enthaelt))
        } else {
            format!(
                "if (!page.url().includes({0})) throw new Error(\"Adresse enthält nicht \" + {0});",
                lit(enthaelt)
            )
        }),
        Pruefung::Titel { enthaelt } => zeilen.push(if test {
            format!("expect(await page.title()).toContain({});", lit(enthaelt))
        } else {
            format!("// Prüfung: Titel enthält {}", lit(enthaelt))
        }),
        Pruefung::Wert { ziel, wert } => {
            let (locator, todo) = pw_ziel(s, ziel);
            zeilen.extend(todo);
            zeilen.push(if test {
                format!("await expect({locator}).toHaveValue({});", lit(wert))
            } else {
                format!(
                    "// Prüfung: {} hat den Wert {}",
                    ziel.beschreibung(),
                    lit(wert)
                )
            });
        }
        Pruefung::Sichtbar { ziel } => {
            let (locator, todo) = pw_ziel(s, ziel);
            zeilen.extend(todo);
            zeilen.push(if test {
                format!("await expect({locator}).toBeVisible();")
            } else {
                format!("await {locator}.waitFor();")
            });
        }
        Pruefung::Angehakt { ziel, an } => {
            let (locator, todo) = pw_ziel(s, ziel);
            zeilen.extend(todo);
            let nicht = if *an { "" } else { "not." };
            zeilen.push(if test {
                format!("await expect({locator}).{nicht}toBeChecked();")
            } else {
                format!(
                    "// Prüfung: {} ist {}angehakt",
                    ziel.beschreibung(),
                    if *an { "" } else { "nicht " }
                )
            });
        }
    }
}

// --------------------------------------------------------------- Selenium

fn se_reihenfolge(s: &Selektor) -> u8 {
    match s {
        Selektor::Testid { .. } => 0,
        Selektor::Css { wert, .. } if css_stark(wert) => 1,
        Selektor::Rolle { .. } => 2,
        Selektor::Label { .. } => 3,
        Selektor::Platzhalter { .. } => 4,
        Selektor::Text { .. } => 5,
        Selektor::Css { .. } => 6,
    }
}

/// Ein CSS-Selektor, der nicht vom Aufbau der Seite abhängt.
fn css_stark(css: &str) -> bool {
    (css.starts_with('#') && !css.contains(' ')) || css.contains("[name=")
}

/// Ein XPath-Literal (mit `concat`, wenn beide Anführungszeichen vorkommen).
pub fn xpath_lit(text: &str) -> String {
    if !text.contains('"') {
        format!("\"{text}\"")
    } else if !text.contains('\'') {
        format!("'{text}'")
    } else {
        let teile: Vec<String> = text
            .split('"')
            .map(|t| format!("\"{t}\""))
            .collect::<Vec<_>>();
        format!("concat({})", teile.join(", '\"', "))
    }
}

/// Ein Selektor als `(By.X, "…")`.
fn se_by(s: &Selektor) -> String {
    let css = |wert: &str| format!("By.CSS_SELECTOR, {}", lit(wert));
    let xpath = |wert: String| format!("By.XPATH, {}", lit(&wert));
    match s {
        Selektor::Testid { attribut, wert, .. } => css(&format!("[{attribut}={}]", lit(wert))),
        Selektor::Css { wert, .. } => css(wert),
        Selektor::Platzhalter { wert, .. } => css(&format!("[placeholder={}]", lit(wert))),
        Selektor::Label { wert, .. } => xpath(feld_xpath(wert)),
        Selektor::Text { wert, .. } => {
            let n = xpath_lit(wert);
            xpath(format!(
                "//*[normalize-space(.)={n} and not(.//*[normalize-space(.)={n}])]"
            ))
        }
        Selektor::Rolle { rolle, name, .. } => {
            let n = xpath_lit(name);
            xpath(match rolle.as_str() {
                "button" => format!(
                    "//*[(self::button or @role='button' or (self::input and (@type='submit' or \
                     @type='button' or @type='reset'))) and (normalize-space(.)={n} or \
                     @aria-label={n} or @value={n} or @title={n})]"
                ),
                "link" => format!("//a[normalize-space(.)={n} or @aria-label={n} or @title={n}]"),
                "heading" => format!(
                    "//*[(self::h1 or self::h2 or self::h3 or self::h4 or self::h5 or self::h6 \
                     or @role='heading') and normalize-space(.)={n}]"
                ),
                "textbox" | "combobox" | "checkbox" | "radio" | "slider" | "searchbox"
                | "spinbutton" => feld_xpath(name),
                andere => format!(
                    "//*[@role={} and (normalize-space(.)={n} or @aria-label={n})]",
                    xpath_lit(andere)
                ),
            })
        }
    }
}

/// Ein Formularfeld über seine Beschriftung.
fn feld_xpath(name: &str) -> String {
    let n = xpath_lit(name);
    format!(
        "//*[self::input or self::select or self::textarea][@id=//label[normalize-space(.)={n}]/@for \
         or ancestor::label[contains(normalize-space(.), {n})] or @aria-label={n} or @placeholder={n} \
         or @title={n}]"
    )
}

fn se_ziel(s: &mut Sammler, ziel: &Ziel) -> (String, Option<String>) {
    match s.waehlen(ziel, &se_reihenfolge) {
        Some(sel) if sel.eindeutig() => (se_by(sel), None),
        Some(sel) => (
            se_by(sel),
            Some(format!(
                "# TODO: Selektor für {} nicht eindeutig",
                ziel.beschreibung()
            )),
        ),
        None => (
            "By.CSS_SELECTOR, \"TODO\"".into(),
            Some(format!("# TODO: kein Selektor für {}", ziel.beschreibung())),
        ),
    }
}

/// Tastenkürzel als Selenium-ActionChain.
pub fn se_taste(kuerzel: &str) -> String {
    let teile: Vec<&str> = kuerzel
        .split('+')
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .collect();
    let Some((letzte, modifier)) = teile.split_last() else {
        return "pass".into();
    };
    let taste = |name: &str| -> String {
        match name.to_ascii_lowercase().as_str() {
            "enter" => "Keys.ENTER".into(),
            "tab" => "Keys.TAB".into(),
            "esc" | "escape" => "Keys.ESCAPE".into(),
            "backspace" => "Keys.BACKSPACE".into(),
            "delete" | "entf" => "Keys.DELETE".into(),
            "space" | "leer" => "Keys.SPACE".into(),
            "up" | "arrowup" => "Keys.ARROW_UP".into(),
            "down" | "arrowdown" => "Keys.ARROW_DOWN".into(),
            "left" | "arrowleft" => "Keys.ARROW_LEFT".into(),
            "right" | "arrowright" => "Keys.ARROW_RIGHT".into(),
            "home" | "pos1" => "Keys.HOME".into(),
            "end" | "ende" => "Keys.END".into(),
            "pageup" => "Keys.PAGE_UP".into(),
            "pagedown" => "Keys.PAGE_DOWN".into(),
            f if f.len() <= 3 && f.starts_with('f') && f[1..].parse::<u8>().is_ok() => {
                format!("Keys.{}", f.to_ascii_uppercase())
            }
            _ => lit(name),
        }
    };
    let mods: Vec<String> = modifier
        .iter()
        .map(|m| match m.to_ascii_lowercase().as_str() {
            "mod" => "MOD".to_string(),
            "ctrl" | "control" | "strg" => "Keys.CONTROL".into(),
            "cmd" | "meta" | "command" => "Keys.COMMAND".into(),
            "alt" | "option" => "Keys.ALT".into(),
            _ => "Keys.SHIFT".into(),
        })
        .collect();
    let mut kette = String::from("ActionChains(driver)");
    for m in &mods {
        kette.push_str(&format!(".key_down({m})"));
    }
    kette.push_str(&format!(".send_keys({})", taste(letzte)));
    for m in mods.iter().rev() {
        kette.push_str(&format!(".key_up({m})"));
    }
    kette.push_str(".perform()");
    kette
}

fn se_wert(s: &Sammler, i: usize, wert: &Wert) -> String {
    match wert {
        Wert::Geheim { variable } => format!("os.environ[{}]", lit(variable)),
        Wert::Text { text } => match s.zuordnung.get(&i) {
            Some(name) => format!("args.{name}"),
            None => lit(text),
        },
    }
}

fn selenium(s: &mut Sammler, name: &str, schritte: &[Schritt]) -> Ausgabe {
    let mut zeilen: Vec<String> = Vec::new();
    for (i, schritt) in schritte.iter().enumerate() {
        se_schritt(s, i, schritt, &mut zeilen);
    }
    if zeilen.iter().all(|z| z.is_empty() || z.starts_with('#')) {
        zeilen.push("pass".into());
    }
    let slug = kennung(name);
    let einzug = if s.art == Art::Test {
        "    "
    } else {
        "        "
    };
    let koerper: String = zeilen
        .iter()
        .map(|z| {
            if z.is_empty() {
                "\n".to_string()
            } else {
                format!("{einzug}{z}\n")
            }
        })
        .collect();
    let kopf = format!(
        "\"\"\"{name} – aufgezeichnet mit quiver-browser.\"\"\"\n\
         import argparse\n\
         import os\n\
         import sys\n\n\
         import pytest\n\
         from selenium import webdriver\n\
         from selenium.webdriver.common.action_chains import ActionChains\n\
         from selenium.webdriver.common.by import By\n\
         from selenium.webdriver.common.keys import Keys\n\
         from selenium.webdriver.support import expected_conditions as EC\n\
         from selenium.webdriver.support.ui import Select, WebDriverWait\n\n\
         WARTEN = 10\n\
         MOD = Keys.COMMAND if sys.platform == \"darwin\" else Keys.CONTROL\n\n\n\
         def finde(driver, by, wert):\n    \
             return WebDriverWait(driver, WARTEN).until(EC.element_to_be_clickable((by, wert)))\n\n\n\
         def sichtbar(driver, by, wert):\n    \
             return WebDriverWait(driver, WARTEN).until(EC.visibility_of_element_located((by, wert)))\n\n\n"
    );
    let (dateiname, code) = match s.art {
        Art::Test => {
            let kopf = kopf.replace("import argparse\n", "");
            (
                format!("test_{slug}.py"),
                format!(
                    "{kopf}@pytest.fixture\n\
                     def driver():\n    \
                         d = webdriver.Chrome()\n    \
                         yield d\n    \
                         d.quit()\n\n\n\
                     def test_{slug}(driver):\n{koerper}"
                ),
            )
        }
        Art::Skript => {
            let kopf = kopf.replace("import pytest\n", "");
            let argumente: String = s
                .parameter
                .iter()
                .map(|(n, v)| format!("    parser.add_argument(\"--{n}\", default={})\n", lit(v)))
                .collect();
            let umgebung: String = s
                .umgebung
                .iter()
                .map(|v| {
                    format!(
                        "    if {0} not in os.environ:\n        sys.exit(\"Umgebungsvariable {1} fehlt.\")\n",
                        lit(v),
                        v
                    )
                })
                .collect();
            (
                format!("{slug}.py"),
                format!(
                    "{kopf}def main():\n    \
                         parser = argparse.ArgumentParser(description={titel})\n\
                     {argumente}    \
                         args = parser.parse_args()\n\
                     {umgebung}    \
                         driver = webdriver.Chrome()\n    \
                         try:\n{koerper}    \
                         finally:\n        \
                             driver.quit()\n\n\n\
                     if __name__ == \"__main__\":\n    \
                         main()\n",
                    titel = lit(name),
                ),
            )
        }
    };
    Ausgabe {
        dateiname,
        code,
        hinweise: s.hinweise.clone(),
        parameter: s.parameter.clone(),
        umgebung: s.umgebung.clone(),
    }
}

fn se_schritt(s: &mut Sammler, i: usize, schritt: &Schritt, zeilen: &mut Vec<String>) {
    match schritt {
        Schritt::Oeffnen { url } => zeilen.push(format!("driver.get({})", lit(url))),
        Schritt::Klicken {
            ziel,
            anzahl,
            knopf,
        } => {
            let (by, todo) = se_ziel(s, ziel);
            zeilen.extend(todo);
            zeilen.push(match (anzahl, knopf.as_str()) {
                (2, _) => {
                    format!("ActionChains(driver).double_click(finde(driver, {by})).perform()")
                }
                (_, "rechts") => {
                    format!("ActionChains(driver).context_click(finde(driver, {by})).perform()")
                }
                _ => format!("finde(driver, {by}).click()"),
            });
        }
        Schritt::Fuellen {
            ziel,
            wert,
            ersetzen,
            absenden,
        } => {
            let v = se_wert(s, i, wert);
            let leer = matches!(wert, Wert::Text { text } if text.is_empty());
            match ziel {
                Some(ziel) => {
                    let (by, todo) = se_ziel(s, ziel);
                    zeilen.extend(todo);
                    zeilen.push(format!("feld = finde(driver, {by})"));
                    if *ersetzen {
                        zeilen.push("feld.clear()".into());
                    }
                    if !leer {
                        zeilen.push(format!("feld.send_keys({v})"));
                    }
                    if *absenden {
                        zeilen.push("feld.send_keys(Keys.ENTER)".into());
                    }
                }
                None => {
                    if !leer {
                        zeilen.push(format!("ActionChains(driver).send_keys({v}).perform()"));
                    }
                    if *absenden {
                        zeilen.push("ActionChains(driver).send_keys(Keys.ENTER).perform()".into());
                    }
                }
            }
        }
        Schritt::Auswaehlen { ziel, werte } => {
            let (by, todo) = se_ziel(s, ziel);
            zeilen.extend(todo);
            zeilen.push(format!("liste = Select(finde(driver, {by}))"));
            for wert in werte {
                zeilen.push(format!("liste.select_by_visible_text({})", lit(wert)));
            }
        }
        Schritt::Haken { ziel, an } => {
            let (by, todo) = se_ziel(s, ziel);
            zeilen.extend(todo);
            zeilen.push(format!("kaestchen = finde(driver, {by})"));
            zeilen.push(format!(
                "if kaestchen.is_selected() != {}:",
                if *an { "True" } else { "False" }
            ));
            zeilen.push("    kaestchen.click()".into());
        }
        Schritt::Taste { taste, wiederholen } => {
            let kette = se_taste(taste);
            if *wiederholen > 1 {
                zeilen.push(format!("for _ in range({wiederholen}):"));
                zeilen.push(format!("    {kette}"));
            } else {
                zeilen.push(kette);
            }
        }
        Schritt::Pruefen { pruefung } => se_pruefung(s, pruefung, zeilen),
        Schritt::Abschnitt { name } => {
            zeilen.push(String::new());
            zeilen.push(format!("# --- {name} ---"));
        }
    }
}

fn se_pruefung(s: &mut Sammler, pruefung: &Pruefung, zeilen: &mut Vec<String>) {
    let test = s.art == Art::Test;
    match pruefung {
        // Warten statt sofort prüfen: im Test wie im Skript (ein Text kommt
        // oft erst nach der Antwort des Servers).
        Pruefung::TextSichtbar { text } => zeilen.push(format!(
            "WebDriverWait(driver, WARTEN).until(lambda d: {} in d.find_element(By.TAG_NAME, \"body\").text)",
            lit(text)
        )),
        Pruefung::Url { enthaelt } => zeilen.push(if test {
            format!("assert {} in driver.current_url", lit(enthaelt))
        } else {
            format!("WebDriverWait(driver, WARTEN).until(EC.url_contains({}))", lit(enthaelt))
        }),
        Pruefung::Titel { enthaelt } => zeilen.push(if test {
            format!("assert {} in driver.title", lit(enthaelt))
        } else {
            format!("WebDriverWait(driver, WARTEN).until(EC.title_contains({}))", lit(enthaelt))
        }),
        Pruefung::Wert { ziel, wert } => {
            let (by, todo) = se_ziel(s, ziel);
            zeilen.extend(todo);
            zeilen.push(if test {
                format!("assert sichtbar(driver, {by}).get_attribute(\"value\") == {}", lit(wert))
            } else {
                format!("# Prüfung: {} hat den Wert {}", ziel.beschreibung(), lit(wert))
            });
        }
        Pruefung::Sichtbar { ziel } => {
            let (by, todo) = se_ziel(s, ziel);
            zeilen.extend(todo);
            zeilen.push(format!("sichtbar(driver, {by})"));
        }
        Pruefung::Angehakt { ziel, an } => {
            let (by, todo) = se_ziel(s, ziel);
            zeilen.extend(todo);
            zeilen.push(if test {
                format!(
                    "assert finde(driver, {by}).is_selected() is {}",
                    if *an { "True" } else { "False" }
                )
            } else {
                format!("# Prüfung: {} ist {}angehakt", ziel.beschreibung(), if *an { "" } else { "nicht " })
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feld(name: &str, geheim: bool) -> Ziel {
        Ziel {
            rolle: "textbox".into(),
            name: name.into(),
            geheim,
            tag: "input".into(),
            typ: if geheim {
                "password".into()
            } else {
                String::new()
            },
            selektoren: vec![
                Selektor::Rolle {
                    rolle: "textbox".into(),
                    name: name.into(),
                    eindeutig: true,
                },
                Selektor::Label {
                    wert: name.into(),
                    eindeutig: true,
                },
            ],
        }
    }

    fn knopf(name: &str) -> Ziel {
        Ziel {
            rolle: "button".into(),
            name: name.into(),
            tag: "button".into(),
            selektoren: vec![
                Selektor::Testid {
                    attribut: "data-testid".into(),
                    wert: "senden".into(),
                    eindeutig: true,
                },
                Selektor::Rolle {
                    rolle: "button".into(),
                    name: name.into(),
                    eindeutig: true,
                },
            ],
            ..Ziel::default()
        }
    }

    fn ablauf() -> Vec<Schritt> {
        vec![
            Schritt::Oeffnen {
                url: "https://example.com/login".into(),
            },
            Schritt::Fuellen {
                ziel: Some(feld("E-Mail", false)),
                wert: Wert::Text {
                    text: "kim@example.com".into(),
                },
                ersetzen: true,
                absenden: false,
            },
            Schritt::Fuellen {
                ziel: Some(feld("Passwort", true)),
                wert: Wert::Geheim {
                    variable: "PASSWORT".into(),
                },
                ersetzen: true,
                absenden: false,
            },
            Schritt::Klicken {
                ziel: knopf("Anmelden"),
                anzahl: 1,
                knopf: "links".into(),
            },
            Schritt::Pruefen {
                pruefung: Pruefung::TextSichtbar {
                    text: "Willkommen".into(),
                },
            },
        ]
    }

    #[test]
    fn pruefung_wert_nimmt_den_wert_der_auswahlliste() {
        // Aufgezeichnet wird der beobachtete DOM-Wert ("prt"), nicht die
        // Beschriftung ("Porto") – `toHaveValue` vergleicht den Wert.
        let combobox = Ziel {
            rolle: "combobox".into(),
            name: "Reiseziel".into(),
            tag: "select".into(),
            selektoren: vec![Selektor::Label {
                wert: "Reiseziel".into(),
                eindeutig: true,
            }],
            ..Ziel::default()
        };
        let a = erzeugen(
            Format::Playwright,
            Art::Test,
            "Ziel geprüft",
            &[Schritt::Pruefen {
                pruefung: Pruefung::Wert {
                    ziel: combobox,
                    wert: "prt".into(),
                },
            }],
        );
        assert!(
            a.code.contains(
                "await expect(page.getByLabel(\"Reiseziel\", { exact: true })).toHaveValue(\"prt\");"
            ),
            "{}",
            a.code
        );
    }

    #[test]
    fn playwright_test() {
        let a = erzeugen(Format::Playwright, Art::Test, "Anmelden klappt", &ablauf());
        assert_eq!(a.dateiname, "anmelden-klappt.spec.ts");
        let c = &a.code;
        assert!(
            c.contains("import { test, expect } from \"@playwright/test\";"),
            "{c}"
        );
        assert!(c.contains("await page.goto(\"https://example.com/login\");"));
        assert!(c.contains("await page.getByRole(\"textbox\", { name: \"E-Mail\", exact: true }).fill(\"kim@example.com\");"));
        assert!(c.contains(".fill(process.env.PASSWORT ?? \"\");"));
        assert!(
            c.contains("await page.getByTestId(\"senden\").click();"),
            "testid vor Rolle"
        );
        assert!(c.contains("await expect(page.getByText(\"Willkommen\").first()).toBeVisible();"));
        assert_eq!(a.umgebung, vec!["PASSWORT"]);
        assert!(a.parameter.is_empty(), "ein Test hat keine Parameter");
    }

    #[test]
    fn playwright_skript_mit_parametern() {
        let a = erzeugen(Format::Playwright, Art::Skript, "BTP Subaccount", &ablauf());
        assert_eq!(a.dateiname, "btp-subaccount.mjs");
        assert_eq!(
            a.parameter.get("e_mail").map(String::as_str),
            Some("kim@example.com")
        );
        assert!(
            a.code
                .contains("e_mail: { type: \"string\", default: \"kim@example.com\" },"),
            "{}",
            a.code
        );
        assert!(a.code.contains(".fill(p.e_mail);"));
        assert!(a.code.contains("if (!process.env.PASSWORT) throw"));
        assert!(a
            .code
            .contains("await page.getByText(\"Willkommen\").first().waitFor();"));
    }

    #[test]
    fn selenium_test() {
        let a = erzeugen(Format::Selenium, Art::Test, "Anmelden klappt", &ablauf());
        assert_eq!(a.dateiname, "test_anmelden_klappt.py");
        let c = &a.code;
        assert!(c.contains("def test_anmelden_klappt(driver):"), "{c}");
        assert!(c.contains("    driver.get(\"https://example.com/login\")"));
        assert!(c.contains("    feld.send_keys(os.environ[\"PASSWORT\"])"));
        assert!(c.contains(
            "    finde(driver, By.CSS_SELECTOR, \"[data-testid=\\\"senden\\\"]\").click()"
        ));
        assert!(!c.contains("argparse"));
    }

    #[test]
    fn selenium_skript() {
        let a = erzeugen(Format::Selenium, Art::Skript, "BTP Subaccount", &ablauf());
        assert_eq!(a.dateiname, "btp_subaccount.py");
        assert!(
            a.code
                .contains("parser.add_argument(\"--e_mail\", default=\"kim@example.com\")"),
            "{}",
            a.code
        );
        assert!(a.code.contains("        feld.send_keys(args.e_mail)"));
        assert!(a.code.contains("if __name__ == \"__main__\":"));
        assert!(!a.code.contains("import pytest"));
    }

    #[test]
    fn ohne_eindeutigen_selektor_kommt_ein_todo() {
        let mut ziel = knopf("Weiter");
        for s in &mut ziel.selektoren {
            if let Selektor::Testid { eindeutig, .. } | Selektor::Rolle { eindeutig, .. } = s {
                *eindeutig = false;
            }
        }
        let schritte = vec![Schritt::Klicken {
            ziel,
            anzahl: 1,
            knopf: "links".into(),
        }];
        let a = erzeugen(Format::Playwright, Art::Test, "x", &schritte);
        assert!(a
            .code
            .contains("// TODO: Selektor für button „Weiter“ nicht eindeutig"));
        assert!(a.code.contains(".first().click()"));
        assert_eq!(a.hinweise.len(), 1);
    }

    #[test]
    fn tasten() {
        assert_eq!(pw_taste("Mod+Shift+a"), "ControlOrMeta+Shift+a");
        assert_eq!(pw_taste("esc"), "Escape");
        assert_eq!(
            se_taste("Mod+a"),
            "ActionChains(driver).key_down(MOD).send_keys(\"a\").key_up(MOD).perform()"
        );
        assert_eq!(
            se_taste("Enter"),
            "ActionChains(driver).send_keys(Keys.ENTER).perform()"
        );
    }

    #[test]
    fn xpath_mit_beiden_anfuehrungszeichen() {
        assert_eq!(xpath_lit("a"), "\"a\"");
        assert_eq!(xpath_lit("sag \"hi\""), "'sag \"hi\"'");
        assert_eq!(
            xpath_lit("it's \"x\""),
            "concat(\"it's \", '\"', \"x\", '\"', \"\")"
        );
    }

    #[test]
    fn der_erzeugte_python_code_ist_gueltig() {
        // Nur wenn python3 da ist (CI-Linux, macOS); sonst nichts zu prüfen.
        let Ok(ausgabe) = std::process::Command::new("python3")
            .arg("--version")
            .output()
        else {
            return;
        };
        if !ausgabe.status.success() {
            return;
        }
        for art in [Art::Test, Art::Skript] {
            let a = erzeugen(Format::Selenium, art, "Prüfung „x“", &ablauf());
            let ordner = tempfile::tempdir().unwrap();
            let datei = ordner.path().join(&a.dateiname);
            std::fs::write(&datei, &a.code).unwrap();
            let ok = std::process::Command::new("python3")
                .args(["-m", "py_compile"])
                .arg(&datei)
                .status()
                .unwrap();
            assert!(ok.success(), "{}", a.code);
        }
    }

    #[test]
    fn der_erzeugte_js_code_ist_gueltig() {
        let Ok(ausgabe) = std::process::Command::new("node").arg("--version").output() else {
            return;
        };
        if !ausgabe.status.success() {
            return;
        }
        let a = erzeugen(Format::Playwright, Art::Skript, "x", &ablauf());
        let ordner = tempfile::tempdir().unwrap();
        let datei = ordner.path().join(&a.dateiname);
        std::fs::write(&datei, &a.code).unwrap();
        let ok = std::process::Command::new("node")
            .arg("--check")
            .arg(&datei)
            .status()
            .unwrap();
        assert!(ok.success(), "{}", a.code);
    }
}
