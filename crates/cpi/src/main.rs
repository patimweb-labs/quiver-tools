// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

#[tokio::main]
async fn main() -> std::process::ExitCode {
    quiver_sap::start(quiver_sap::Sap::Cpi).await
}
