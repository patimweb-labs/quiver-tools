// SPDX-License-Identifier: MIT
// Copyright (C) 2026 Patrick Weppelmann

//! Der HTTP-Client unter rmcp: er setzt bei **jeder** Anfrage ein gültiges
//! Token ein.
//!
//! rmcp merkt sich das Token sonst beim Verbinden. Nach rund einer Stunde ist es
//! abgelaufen, und wer dann neu verbindet, verliert die MCP-Sitzung – beim
//! Authoring-Server hängt daran das verbundene Semantikmodell. Deshalb wechselt
//! hier nur das Token, die Sitzung (`Mcp-Session-Id`) bleibt.
//!
//! Lehnt der Server ein Token mit `401` ab, wird es verworfen, erneuert und die
//! Anfrage **einmal** wiederholt. Das ist auch bei ändernden Aufrufen richtig:
//! ein `401` heißt, dass der Server sie nicht ausgeführt hat.

use std::collections::HashMap;
use std::future::Future;
use std::sync::Arc;

use futures::stream::BoxStream;
use http::{HeaderName, HeaderValue};
use m365_anmeldung::{Anmeldung as _, Token};
use rmcp::model::ClientJsonRpcMessage;
use rmcp::transport::streamable_http_client::{
    AuthRequiredError, StreamableHttpClient, StreamableHttpError, StreamableHttpPostResponse,
    StreamableHttpResponseLimits,
};
use sse_stream::{Error as SseError, Sse};

use crate::anmeldung::Anmeldung;

type Fehler = StreamableHttpError<reqwest13::Error>;
type Koepfe = HashMap<HeaderName, HeaderValue>;

/// Der HTTP-Client mit Anmeldung.
#[derive(Clone)]
pub struct MitAnmeldung {
    http: reqwest13::Client,
    anmeldung: Anmeldung,
}

impl MitAnmeldung {
    /// Keine Weiterleitungen: das Token erreicht nur die eingestellte Adresse.
    pub fn neu(anmeldung: Anmeldung) -> Result<MitAnmeldung, String> {
        let http = reqwest13::Client::builder()
            .redirect(reqwest13::redirect::Policy::none())
            .connect_timeout(std::time::Duration::from_secs(15))
            .user_agent(concat!("quiver-powerbi/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|fehler| fehler.to_string())?;
        Ok(MitAnmeldung { http, anmeldung })
    }

    async fn token(&self) -> Result<String, Fehler> {
        match self.anmeldung.access_token().await {
            Ok(Token::Bereit(token)) => Ok(token),
            // Genauer sagt es der Vermittler, der vor jedem Aufruf selbst fragt.
            Ok(Token::WartetAufBrowser) | Err(_) => Err(StreamableHttpError::AuthRequired(
                AuthRequiredError::new("nicht angemeldet".to_string()),
            )),
        }
    }

    async fn mit_token<T, F, Fut>(&self, anfrage: F) -> Result<T, Fehler>
    where
        F: Fn(String) -> Fut,
        Fut: Future<Output = Result<T, Fehler>>,
    {
        match anfrage(self.token().await?).await {
            Err(StreamableHttpError::AuthRequired(_)) => {
                tracing::info!("Token abgelehnt – erneuern und einmal wiederholen");
                self.anmeldung.verwerfen();
                anfrage(self.token().await?).await
            }
            ergebnis => ergebnis,
        }
    }
}

impl StreamableHttpClient for MitAnmeldung {
    type Error = reqwest13::Error;

    async fn post_message(
        &self,
        uri: Arc<str>,
        message: ClientJsonRpcMessage,
        session_id: Option<Arc<str>>,
        auth_header: Option<String>,
        custom_headers: Koepfe,
    ) -> Result<StreamableHttpPostResponse, Fehler> {
        self.post_message_with_response_limits(
            uri,
            message,
            session_id,
            auth_header,
            custom_headers,
            StreamableHttpResponseLimits::default(),
        )
        .await
    }

    async fn post_message_with_response_limits(
        &self,
        uri: Arc<str>,
        message: ClientJsonRpcMessage,
        session_id: Option<Arc<str>>,
        _auth_header: Option<String>,
        custom_headers: Koepfe,
        limits: StreamableHttpResponseLimits,
    ) -> Result<StreamableHttpPostResponse, Fehler> {
        self.mit_token(|token| {
            self.http.post_message_with_response_limits(
                uri.clone(),
                message.clone(),
                session_id.clone(),
                Some(token),
                custom_headers.clone(),
                limits,
            )
        })
        .await
    }

    async fn delete_session(
        &self,
        uri: Arc<str>,
        session_id: Arc<str>,
        _auth_header: Option<String>,
        custom_headers: Koepfe,
    ) -> Result<(), Fehler> {
        self.mit_token(|token| {
            self.http.delete_session(
                uri.clone(),
                session_id.clone(),
                Some(token),
                custom_headers.clone(),
            )
        })
        .await
    }

    async fn get_stream(
        &self,
        uri: Arc<str>,
        session_id: Option<Arc<str>>,
        last_event_id: Option<String>,
        auth_header: Option<String>,
        custom_headers: Koepfe,
    ) -> Result<BoxStream<'static, Result<Sse, SseError>>, Fehler> {
        self.get_stream_with_max_sse_event_size(
            uri,
            session_id,
            last_event_id,
            auth_header,
            custom_headers,
            StreamableHttpResponseLimits::default().max_sse_event_size,
        )
        .await
    }

    async fn get_stream_with_max_sse_event_size(
        &self,
        uri: Arc<str>,
        session_id: Option<Arc<str>>,
        last_event_id: Option<String>,
        _auth_header: Option<String>,
        custom_headers: Koepfe,
        max_sse_event_size: usize,
    ) -> Result<BoxStream<'static, Result<Sse, SseError>>, Fehler> {
        self.mit_token(|token| {
            self.http.get_stream_with_max_sse_event_size(
                uri.clone(),
                session_id.clone(),
                last_event_id.clone(),
                Some(token),
                custom_headers.clone(),
                max_sse_event_size,
            )
        })
        .await
    }
}
