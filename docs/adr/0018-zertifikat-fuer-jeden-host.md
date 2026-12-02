// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

# ADR 0018 – Zertifikatsprüfung für jeden Host abschaltbar

**Datum:** 2026-12-02
**Status:** entschieden
**Berührt:** [ADR 0014](0014-haertung-paket-4.md) (Nachtrag zu Entscheidung 2)

## Zusammenhang

ADR 0014 hat die Zertifikatsprüfung gehärtet: abschalten nur auf dem Loopback,
für jeden anderen Host bleibt die Prüfung an, sonst hilft nur ein eigenes
CA-Zertifikat. Das war gegen ein stilles Wegschalten gedacht – hat aber einen
Fall übersehen, der im Alltag vorkommt.

Ein Kollege verbindet sich mit dem ABAP-Tool zu einem Kundensystem, dessen
Zertifikat von einer **internen CA des Kunden** ausgestellt ist. Diese CA liegt
nicht im Zertifikatsspeicher seines Rechners (und darf es auch nicht), und eine
PEM-Datei hat er nicht zur Hand. Er schaltet „Serverzertifikat prüfen“ aus – und
nichts ändert sich: die Prüfung bleibt an, das Werkzeug kommt nicht durch, und
der Grund steht nur in einem Warntext, den er nicht liest.

## Entscheidung

`pruefen == false` heißt wieder **für jeden Host** ungeprüft. Ein eigenes
CA-Zertifikat geht weiterhin vor: es ist die bessere Antwort und wird zuerst
gewertet.

- **Loopback** (`127.0.0.1`, `localhost`, `[::1]`): ungeprüft, **ohne** Warnung.
  Dort ist es Alltag – Attrappe, lokale Brücke (z. B. Proton Bridge).
- **Jeder andere Host:** ungeprüft, mit **einer** Warnung je Prozess im Log und
  auf stderr. Der Text nennt den Host, den Preis und den Ausweg:

  > Zertifikatsprüfung für {host} ist abgeschaltet. Die Verbindung ist nicht
  > gegen Abhören geschützt; Passwörter und Daten können mitgelesen werden.
  > Besser: Feld „CA-Zertifikat“.

- **Sichtbar in der Antwort**, nicht nur im Log: Status und Profil tragen je
  Zugang `verifyCertificate: true|false`, bei `false` zusätzlich den Warntext;
  der Verbindungstest (`abap_test_connection`, `quiver-email testen`) gibt ihn
  im Ergebnis mit.

`kern::net` bleibt die einzige Stelle mit dieser Regel
(`Zertifikat::Aus`, `zertifikat`, `zertifikat_warnung`, `zertifikat_zeile`).
Die Feldnamen ändern sich nicht (`verify_certificate`, gespeicherte Werte
bleiben gültig), nur die Feldbeschreibung sagt jetzt die Wahrheit.

## Begründung

- **Der Benutzer entscheidet über seinen Zugang.** Er kennt das Kundensystem,
  er trägt die Adresse und das Passwort ein, und er sitzt vor den Folgen. Eine
  Regel, die ihm diese Entscheidung wegnimmt, verhindert legitime Arbeit,
  ohne Sicherheit zu gewinnen: das CA-Zertifikat ist der einzige wirkliche
  Schutz, und den kann er jederzeit eintragen.
- **Die Warnung ist der Preis, nicht die Strafe.** Wer den Schalter absichtlich
  ausschaltet, soll wissen, was er tut – und die Warnung bleibt sichtbar, statt
  in einem Log zu verschwinden, das er nie öffnet.
- **`https` bleibt Pflicht.** „Ungeprüft“ heißt: das Zertifikat wird nicht
  geprüft, die Verbindung ist aber weiterhin TLS-verschlüsselt. Der Angreifer
  muss aktiv in der Leitung sitzen (Maschinist), nicht nur mitlesen.
- **Ein Weg für alle Tools.** Dieselbe Funktion, derselbe Text, dieselbe Zeile
  in jedem Status – ein Agent und ein Mensch lesen überall `verifyCertificate`.

## Preis

- **Abhören ist möglich.** Ohne Prüfung akzeptiert der Client jedes Zertifikat;
  wer den Verkehr umleiten kann, liest Passwörter, Tokens und Daten mit. Das ist
  bei einem Kundensystem mit interner CA ein bewusst eingegangenes Risiko.
- **Ein Hostname-Tippfehler bleibt unentdeckt.** Ohne Prüfung fällt auch nicht
  auf, dass die Adresse auf einen falschen Server zeigt.
- **Ein stiller Rückfall ist möglich.** Wer den Schalter einmal abschaltet, sieht
  danach nur noch `verifyCertificate: false` – die Warnung erscheint einmal je
  Prozess, nicht bei jedem Aufruf.

## Folgen

- `Zertifikat::AusLoopback` heißt jetzt `Zertifikat::Aus`; `zertifikat` gibt
  `Aus` samt Warntext zurück, wenn `pruefen == false` und der Host kein
  Loopback ist.
- Status und Profil von `abap`, `confluence`, `devops`, `jira`, `zephyr`,
  `outline` und `email` nennen `verifyCertificate`; neu ist
  `kern::mcp::profile_antwort_mit` für den Zusatz aus dem Werkzeug.
- Die Feldbeschreibung von „Serverzertifikat prüfen“ (ABAP) und „Zertifikat
  prüfen“ (E-Mail) nennt den Preis des Abschaltens und empfiehlt das
  CA-Zertifikat.
- Tests: `kern::net` prüft alle vier Fälle (echter Host, Loopback, CA, an);
  `abap` und `email` drehen ihre bisherigen Erwartungen um; ein Rundlauf gegen
  ein selbstsigniertes Zertifikat auf einem Nicht-Loopback-Namen fehlt, weil die
  Attrappen `http` sprechen und kein Zertifikatserzeuger Abhängigkeit ist.
