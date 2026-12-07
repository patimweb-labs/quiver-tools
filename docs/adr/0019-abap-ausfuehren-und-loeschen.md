// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

# ADR 0019 – Eigener Schalter für Codeausführung, belegtes Löschen

**Datum:** 2026-12-07
**Status:** entschieden
**Berührt:** [ADR 0006](0006-abap-schreiben.md) (Schreibschutz), [ADR 0014](0014-haertung-paket-4.md)

## Zusammenhang

Paket A2 bringt zwei Werkzeuge, die sich nicht in das bisherige Bild fügen:
`abap_classrun` führt **fremden Code** aus, und `abap_delete` **vernichtet**
Daten. Beide sind über ADT erprobt, beide sind gefährlicher als „Quelltext
schreiben“, und für beide fehlte die Schutzregel.

Der naheliegende Weg wäre, beide an den vorhandenen Schalter „Schreiben
erlauben“ (`write`, Standard aus) zu hängen. Das ist für das Löschen richtig –
es ist eine Änderung wie Schreiben und Aktivieren. Für einen Klassenlauf ist es
falsch: `write` steht in genau den Systemen aus, in denen ein Helferlauf am
nützlichsten ist (Übersetzungen, Textpool, Pflegeviews lesen), und es steht in
den Systemen an, in denen niemand fremden Code sehen will. Die beiden Rechte
sind nicht dieselben.

Beim Löschen kam die zweite Frage: Woran erkennt das Werkzeug, dass ein
`DELETE` mit `HTTP 200` wirklich gelöscht hat? In A4H beantwortet SAP das nicht
immer ehrlich – ein `200` kann ein Objekt zurücklassen, das noch in `TADIR`
steht.

## Entscheidung

**1. Ein eigener Schalter „Ausführen erlauben“ je System** (`ausfuehren` →
`ABAP_EXECUTE`, English `execute`), Standard **aus**, gelesen mit derselben
Strenge wie `write` (`schalter_aus`: nur ein ausdrückliches „an“ gilt, ein
fehlendes Feld bleibt aus). Er hängt ausdrücklich **nicht** an `write`:

- `abap_classrun` läuft nur mit `execute`.
- Er prüft **nur** den Kundennamensraum (`Z*`, `Y*`, `/…/`) – und zwar ohne
  Anfrage.
- Er fragt vorher `/sap/bc/adt/discovery`, ob das System `…/oo/classrun`
  überhaupt anbietet; antwortet das Dokument nicht, ist die Core-Discovery die
  Rückfallebene. Fehlt der Dienst, sagt die Antwort das, statt mitten im Lauf mit
  `404` zu enden.
- Ein Dump während des Laufs (HTTP 500 mit HTML-Seite) kommt als
  Laufzeitfehler mit Hinweis auf `abap_dumps` – die Portalseite wird nicht
  durchgereicht.

**2. `abap_delete` hängt an `write`** und belegt sein Ergebnis:

1. Sperre in der stateful Sitzung (`POST …?_action=LOCK`).
2. Quelltext vorher **einmal** lesen und als `backup` mitgeben (Standard an).
3. `DELETE <objektUrl>?lockHandle=…&corrNr=…`.
4. `TADIR` lesen: erst `DELFLAG = 'X'` **oder** ein fehlender Eintrag gilt als
   gelöscht. Alles andere ist ein Fehler mit dem Text, was `TADIR` noch führt.
5. Scheitert das `DELETE`, geht die selbst geholte Sperre zurück (wie
   `finally` in der Vorlage). Gelingt es, **vergisst** die Sitzung die Sperre:
   SAP gibt sie mit dem Objekt frei, ein `UNLOCK` danach wäre ein Fehler.

**3. ENHO wird nicht gelöscht.** ADT kann eine BAdI-Implementierung nicht
ändern oder löschen, und ein Anlegeversuch hinterlässt einen leeren
`TADIR`-Eintrag. `abap_delete` lehnt ENHO **vor** jeder Anfrage ab und verweist
auf die SE19.

## Begründung

- **Zwei Rechte, zwei Schalter.** „Quelltext schreiben“ und „beliebigen Code
  ausführen“ sind verschieden: das eine ändert ein Objekt, das andere kann alles
  ändern, was der Benutzer darf. Wer nur lesen und rechnen will – Übersetzungen,
  Textpool, Pflegeviews – soll den Lauf erlauben können, ohne das Schreiben
  freizugeben. Und wer das Schreiben erlaubt, hat damit keinen Freibrief für
  fremden Code unterschrieben.
- **Standard aus, im Zweifel aus.** Ein fehlendes Feld, ein Tippfehler im Wert,
  ein alter Client ohne das Feld: alles bleibt aus. Auf einem Produktivsystem ist
  „nichts gesagt“ die sichere Antwort.
- **Der Lauf ist nicht lesend.** Er trägt `destructiveHint`, und seine
  Beschreibung sagt, dass er Daten ändern kann. Ein Agent, der das liest, fragt
  vorher.
- **Erst nachsehen, dann laufen.** Ein `404` mitten im Lauf sieht aus wie ein
  Fehler des Werkzeugs; der Blick ins Discovery-Dokument macht daraus eine
  Auskunft über das System.
- **Ein `200` ist kein Beweis.** Löschen ist endgültig; die Bestätigung aus
  `TADIR` kostet einen Aufruf und ist die einzige unabhängige Quelle. Ohne sie
  müsste der Agent raten, ob das Objekt weg ist.
- **Sichern vor dem Löschen.** ADT hat keinen Papierkorb. Der Quelltext ist das
  Einzige, was nach dem Löschen noch existiert – er gehört in die Antwort und
  nicht in ein Log.
- **ENHO gar nicht erst anfassen.** Ein abgelehnter `DELETE` hinterlässt nichts;
  ein Anlegeversuch hinterlässt einen leeren `TADIR`-Eintrag, den niemand mehr
  aufräumt.

## Preis

- **Ein Feld mehr im Eintrag.** `execute` ist ein neuer Name im
  Bibliothekseintrag (`crates/kern/tests/eintrag_namen.rs`); der Client muss ihn
  anlegen, ein bestehender Wert geht nicht verloren (neuer Name, kein Umzug).
  Ein Benutzer, der vorher `write` für Läufe nutzte, muss den neuen Schalter
  zusätzlich einschalten – das ist die Absicht, aber es ist Arbeit.
- **Zwei Schalter zu erklären.** Status und Profil nennen jetzt beide
  (`Schreiben an|aus · Ausführen an|aus`); wer sie verwechselt, bekommt eine
  Antwort, die den richtigen nennt.
- **Das Backup ist nur der Hauptquelltext.** Bei einer Klasse sichert
  `abap_delete` den `sourceUri` (meist `…/includes/implementations`), **nicht**
  `definitions`, `implementations` und `testclasses` einzeln. Wer sie behalten
  will, liest sie vorher mit `abap_read` und `include`.
- **`TADIR` über die Datenvorschau.** Die Prüfung ist ein `SELECT` auf `TADIR`
  über `/datapreview/ddic` – auf einem System, das die Datenvorschau für
  `TADIR` sperrt, meldet das Werkzeug einen Fehler, obwohl gelöscht wurde. Die
  Antwort nennt dann `abap_table` als Weg.
- **Nur gegen die Attrappe geprüft.** Ob `DELETE` mit `200` oder `204` antwortet
  und ob `TADIR` auf einem Produktivsystem lesbar ist, zeigt erst ein echtes
  System (siehe `docs/offen.md`).

## Folgen

- `System::ausfuehren`/`ausfuehren_erlaubt`, Feld `execute` in
  `crate::werkzeug`, `format::ausfuehren_aus`, `server::ausfuehren_erlaubt` und
  `server::klassenlauf`.
- `Methode::Delete` im ADT-Client (bisher nur `GET`, `POST`, `PUT`).
- Neue reine Funktionen: `daten::discovery_hat`, `format::klassenlauf`,
  `format::geloescht`.
- Die Attrappe kennt `/sap/bc/adt/discovery` (mit und ohne Klassenlauf),
  `/sap/bc/adt/oo/classrun/<KLASSE>` (Ausgabe, leere Ausgabe, Dump-Seite),
  `DELETE` (nur mit der Sperre der eigenen Sitzung, gibt sie frei) und `TADIR`
  mit drei Ständen (`DELFLAG = 'X'`, kein Eintrag, Eintrag ohne Flag).
- Tests: Feld und Schalter in `werkzeug`/`systeme`/`ende_zu_ende`, sechs Fälle
  für den Lauf, sieben für das Löschen, zwei im Kindprozess (Schalter getrennt,
  Löschen ohne doppeltes Entsperren).
