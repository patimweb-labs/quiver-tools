# Testbühne

Drei gewöhnliche Seiten ohne Build, ohne Netz — eine Bühne für `quiver-browser`.
Sie sehen aus wie eine echte Website (Formular, Übersicht, Detailseite), damit
Screenshots und Overlay zeigen, was der Agent wirklich tut, und damit sich
Seitenwechsel, Vorbelegung und Prüfungen aufnehmen lassen.

```bash
python3 -m http.server 8765 --directory crates/browser/tests/seite
# dann: http://127.0.0.1:8765/            (Formular)
#       http://127.0.0.1:8765/angebote/   (Übersicht)
#       http://127.0.0.1:8765/reise/?ziel=osl
```

## Was wo liegt

| Seite | Prüft |
| --- | --- |
| `index.html` | Formular: `textbox` (text, email, **2× password** → `[Wert verborgen]`, tel, number), `combobox` einfach und **mehrfach**, `date`, `time`, `slider`, `radiogroup`, 3× `checkbox`, `textarea`, `contenteditable`, `file`, readonly, disabled, `hidden`, Feld mit `aria-invalid`; `details`/`summary`, `<dialog>` + `alert`/`confirm`/`prompt`; Nachladen nach 1,2 s (`browser_warten`); Tastendruck-Anzeige und `Mod+K` (`browser_taste`); `role=switch`, `tablist`/`tab`/`tabpanel`; Tabelle; Scrollkasten (`browser_scrollen`); Konsole und `fetch` (`browser_konsole`, `browser_netzwerk`) |
| `angebote/index.html` | Live-Filter und Sortierung (bestätigt, dass `hidden` gegen `display:grid` gewinnt), sechs Karten mit eindeutigen Linknamen (`Details zu Porto`), `?sortierung=` aus der Adresse |
| `reise/index.html` | `?ziel=` aus der Adresse, Termin-Auswahl, Rückweg ins Formular mit `?ziel=…&termin=…` — Vorbelegung dort prüfbar (`browser_pruefen art=wert`) |

`angebot.json` liefert dem Knopf „Anfrage senden“ im Baustein *Konsole und
Netzwerk* eine echte 200-Antwort.

## Regeln für Änderungen

- Die **Reihenfolge der ersten Felder** nicht ändern: Testskripte greifen über
  die Marken des Baums auf `"Name"`, `"E-Mail"`, `"Passwort"`, `"Reiseziel"`,
  `"AGB gelesen"`, `"Anfrage senden"` zu — in genau dieser Reihenfolge und als
  erster Treffer.
- Nach dem Absenden erscheint `Danke, <Name>!` — darauf prüfen Tests.
- Neuer Text in einem `<label>` wird Teil des zugänglichen Namens. Zusätze
  deshalb **außerhalb** des Labels (`.kopfzeile-feld`) oder über
  `aria-labelledby` am Feld.
- Farben und Maße nur über die Tokens in `stil.css`.
