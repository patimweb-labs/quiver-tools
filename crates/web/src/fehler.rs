// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Was beim Lesen und Suchen schiefgeht – jeder Text sagt, was weiterhilft.
//! Kein Text enthält einen Schlüssel: der Brave-Schlüssel steht nur in einer
//! Kopfzeile, nie in einer Adresse.

use std::net::IpAddr;

/// Fehler von `quiver-web`; die Texte sind englisch wie alle Antworten.
#[derive(Debug, thiserror::Error)]
pub enum Fehler {
    #[error("{0}")]
    Adresse(String),
    #[error(
        "„{0}“ is on the block list of this quiver entry. The user can change the list in the \
         quiver window (field „Gesperrte Seiten“)."
    )]
    Gesperrt(String),
    #[error(
        "„{host}“ resolves to the internal address {ip}. quiver-web only reads the public web. \
         If the user wants intranet pages, they can switch on „Interne Adressen erlauben“ in \
         the quiver window."
    )]
    Intern { host: String, ip: IpAddr },
    #[error("The host name „{0}“ could not be resolved.")]
    Aufloesen(String),
    #[error("The request failed: {0}")]
    Netz(String),
    #[error("The server answered with HTTP {status}{grund}.")]
    Status { status: u16, grund: String },
    #[error("More than {0} redirects – stopped.")]
    ZuVieleUmleitungen(usize),
    #[error("The response is larger than {0} MB and is not read.")]
    ZuGross(u64),
    #[error(
        "The content type „{0}“ is not text, HTML or PDF and cannot be read. Images, audio, \
         video and archives are out of scope."
    )]
    Binaer(String),
    #[error("The PDF could not be read as text: {0}")]
    Pdf(String),
    #[error("{0}")]
    Suche(String),
}
