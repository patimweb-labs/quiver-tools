// SPDX-License-Identifier: GPL-3.0-or-later
//
// Portierung von Blender Lab `blender_mcp` (Blender Authors), GPL-3.0-or-later.

//! `quiver-blender`: MCP über stdio, `eintrag` für mcp-quiver, `testen`.
//!
//! Die `main` bleibt zwei Zeilen – den Rest entscheidet der Kern (ADR 0001).

use quiver_blender::{starten, Blender, BlenderServer};

#[tokio::main]
async fn main() -> std::process::ExitCode {
    starten(Blender, BlenderServer::neu).await
}
