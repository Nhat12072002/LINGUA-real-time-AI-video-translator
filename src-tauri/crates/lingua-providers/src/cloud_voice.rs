//! What the cloud voices have in common: safe addresses, keys and streamed audio.

use crate::contract::{ConnectionConfig, SpeechStream};
use crate::http::Http;
use lingua_audio::dsp::stretch::Stretcher;
use lingua_audio::dsp::wav::pcm16_to_f32;
use lingua_types::{AppError, AppResult, ErrorCode};
use reqwest::header::HeaderValue;
use reqwest::{Response, Url};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

/// The key as a header value that debug output never shows.
pub(crate) fn key_header(config: &ConnectionConfig) -> AppResult<HeaderValue> {
    let mut value = HeaderValue::from_str(config.require_key()?.expose()).map_err(|_| {
        AppError::new(
            ErrorCode::InvalidApiKey,
            format!("The API key of {} contains characters that no key has.", config.connection.name),
        )
        .with_hint("Copy the key again and paste only the key.")
    })?;
    value.set_sensitive(true);
    Ok(value)
}

/// The address of the server. Plain http would show the key to the network, so
/// it is accepted only for this computer.
pub(crate) fn safe_endpoint(config: &ConnectionConfig, default: &str) -> AppResult<Url> {
    let url = Url::parse(&config.endpoint(default)).ok();
    url.filter(|u| match u.host_str() {
        Some(host) => u.scheme() == "https" || (u.scheme() == "http" && matches!(host, "localhost" | "127.0.0.1")),
        None => false,
    })
    .ok_or_else(|| {
        AppError::new(ErrorCode::InvalidInput, format!("The address of {} is not usable.", config.connection.name))
            .with_hint(format!("Enter an address that starts with https://, for example {default}."))
    })
}

/// True when there is something to pronounce.
pub(crate) fn is_speakable(text: &str) -> bool {
    text.chars().any(char::is_alphanumeric)
}

/// Turns a download of raw 16-bit mono PCM into a [`SpeechStream`]. Returns with
/// the first audio. `tempo` is the part of the speed that the service cannot do itself.
pub(crate) async fn stream_pcm(
    http: Http,
    response: Response,
    rate: u32,
    tempo: f32,
    cancel: &CancellationToken,
) -> AppResult<SpeechStream> {
    let provider = http.provider().to_owned();
    let stretcher = Stretcher::new(rate, tempo);
    let mut download = PcmDownload { http, response, half_sample: None, stretcher, complete: false };
    let first = download.next(cancel).await?.ok_or_else(|| {
        AppError::new(ErrorCode::InvalidResponse, format!("{provider} returned no audio for this line."))
            .with_hint("The voice may not speak the language of the text. Choose another voice.")
    })?;

    let (tx, chunks) = mpsc::channel(SpeechStream::CAPACITY);
    let _ = tx.try_send(Ok(first));
    let cancel = cancel.clone();
    tokio::spawn(async move {
        loop {
            // Leaving the task drops the response, and that ends the download.
            let next = tokio::select! {
                biased;
                _ = tx.closed() => return,
                next = download.next(&cancel) => next,
            };
            let Some(item) = next.transpose() else { return };
            let last = item.is_err();
            if tx.send(item).await.is_err() || last {
                return;
            }
        }
    });
    Ok(SpeechStream { rate, chunks })
}

struct PcmDownload {
    http: Http,
    response: Response,
    /// First byte of a sample whose second byte is in the next chunk.
    half_sample: Option<u8>,
    stretcher: Stretcher,
    complete: bool,
}

impl PcmDownload {
    /// The next audio, never empty, or `None` at the end.
    async fn next(&mut self, cancel: &CancellationToken) -> AppResult<Option<Vec<f32>>> {
        while !self.complete {
            let mut audio = vec![];
            match self.http.next_chunk(&mut self.response, cancel).await? {
                Some(bytes) => self.decode(&bytes, &mut audio),
                None => {
                    self.complete = true;
                    self.stretcher.finish(&mut audio);
                }
            }
            if !audio.is_empty() {
                return Ok(Some(audio));
            }
        }
        Ok(None)
    }

    fn decode(&mut self, bytes: &[u8], audio: &mut Vec<f32>) {
        let mut pcm: Vec<u8> = self.half_sample.take().into_iter().chain(bytes.iter().copied()).collect();
        if pcm.len() % 2 == 1 {
            self.half_sample = pcm.pop();
        }
        let mut samples = Vec::with_capacity(pcm.len() / 2);
        pcm16_to_f32(&pcm, &mut samples);
        self.stretcher.push(&samples, audio);
    }
}

#[cfg(test)]
pub(crate) mod testing {
    use super::*;
    use crate::http::shared_client;
    use lingua_types::{Connection, ConnectionStatus, ProviderKind, Secret, ServiceModels};

    /// A connection to a test server.
    pub fn config(kind: ProviderKind, endpoint: &str) -> ConnectionConfig {
        ConnectionConfig {
            connection: Connection {
                id: "account".into(),
                kind,
                name: "My voices".into(),
                endpoint: Some(endpoint.into()),
                region: None,
                timeout_ms: 2_000,
                max_retries: 0,
                models: ServiceModels::default(),
                has_key: true,
                builtin: false,
                status: ConnectionStatus::Unknown,
                status_message: None,
                checked_at: None,
            },
            key: Some(Secret::new("test-key")),
            client: shared_client().unwrap(),
        }
    }

    /// Little-endian 16-bit samples.
    pub fn pcm(samples: &[i16]) -> Vec<u8> {
        samples.iter().flat_map(|s| s.to_le_bytes()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::testing::{config, pcm};
    use super::*;
    use crate::http::shared_client;
    use lingua_types::{ProviderKind, Secret};
    use reqwest::Method;
    use std::time::Duration;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{TcpListener, TcpStream};
    use tokio::time::timeout;

    /// Starts a server for one request. wiremock cannot decide where chunks end.
    async fn server<F: Future<Output = ()> + Send + 'static>(
        answer: impl FnOnce(TcpStream) -> F + Send + 'static,
    ) -> (String, tokio::task::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        let task = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = vec![];
            while !request.ends_with(b"\r\n\r\n") {
                request.push(socket.read_u8().await.unwrap());
            }
            socket.write_all(b"HTTP/1.1 200 OK\r\ntransfer-encoding: chunked\r\n\r\n").await.unwrap();
            answer(socket).await;
        });
        (url, task)
    }

    async fn chunk(socket: &mut TcpStream, bytes: &[u8]) -> std::io::Result<()> {
        socket.write_all(format!("{:x}\r\n", bytes.len()).as_bytes()).await?;
        socket.write_all(bytes).await?;
        socket.write_all(b"\r\n").await?;
        // Lets the client see this chunk on its own.
        tokio::time::sleep(Duration::from_millis(5)).await;
        Ok(())
    }

    async fn open(url: &str, tempo: f32, cancel: &CancellationToken) -> AppResult<SpeechStream> {
        let http = Http::new(shared_client().unwrap(), "TestVoice", 2_000, 0);
        let response = http.send(Method::GET, url, cancel, |r| r).await?;
        stream_pcm(http, response, 24_000, tempo, cancel).await
    }

    #[tokio::test]
    async fn samples_survive_chunks_that_end_in_the_middle_of_a_sample() {
        let samples: Vec<i16> = (0..40).map(|n| n * 801 - 16_000).collect();
        let bytes = pcm(&samples);
        let (url, _task) = server(|mut socket| async move {
            let mut rest = &bytes[..];
            for size in [1, 1, 3, 2, 5, 1, 7, 60] {
                chunk(&mut socket, &rest[..size]).await.unwrap();
                rest = &rest[size..];
            }
            assert!(rest.is_empty());
            socket.write_all(b"0\r\n\r\n").await.unwrap();
        })
        .await;
        let (audio, rate) = open(&url, 1.0, &CancellationToken::new()).await.unwrap().collect().await.unwrap();
        let expected: Vec<f32> = samples.iter().map(|s| *s as f32 / 32_768.0).collect();
        assert_eq!((audio, rate), (expected, 24_000));
    }

    #[tokio::test]
    async fn the_first_audio_is_there_before_the_download_ends() {
        let (go_on, wait) = tokio::sync::oneshot::channel();
        let (url, _task) = server(|mut socket| async move {
            chunk(&mut socket, &pcm(&[1, 2])).await.unwrap();
            wait.await.unwrap();
            chunk(&mut socket, &pcm(&[3])).await.unwrap();
            socket.write_all(b"0\r\n\r\n").await.unwrap();
        })
        .await;
        let mut stream = open(&url, 1.0, &CancellationToken::new()).await.unwrap();
        assert_eq!(stream.chunks.recv().await.unwrap().unwrap().len(), 2);
        go_on.send(()).unwrap();
        assert_eq!(stream.chunks.recv().await.unwrap().unwrap().len(), 1);
        assert!(stream.chunks.recv().await.is_none());
    }

    #[tokio::test]
    async fn dropping_the_receiver_stops_the_download() {
        let (url, task) = server(|mut socket| async move {
            chunk(&mut socket, &pcm(&[1])).await.unwrap();
            // Ends only when the client closes the connection.
            assert!(socket.read_u8().await.is_err());
        })
        .await;
        let stream = open(&url, 1.0, &CancellationToken::new()).await.unwrap();
        drop(stream);
        timeout(Duration::from_secs(1), task).await.expect("the download went on").unwrap();
    }

    #[tokio::test]
    async fn cancelling_ends_a_running_stream() {
        let (url, _task) = server(|mut socket| async move {
            chunk(&mut socket, &pcm(&[1])).await.unwrap();
            std::future::pending::<()>().await;
        })
        .await;
        let cancel = CancellationToken::new();
        let mut stream = open(&url, 1.0, &cancel).await.unwrap();
        assert!(stream.chunks.recv().await.unwrap().is_ok());
        cancel.cancel();
        assert!(stream.chunks.recv().await.unwrap().unwrap_err().is_cancelled());
        assert!(stream.chunks.recv().await.is_none());
    }

    #[tokio::test]
    async fn a_connection_that_breaks_is_an_error_and_not_a_short_line() {
        let (url, _task) = server(|mut socket| async move { chunk(&mut socket, &pcm(&[1, 2])).await.unwrap() }).await;
        let mut stream = open(&url, 1.0, &CancellationToken::new()).await.unwrap();
        assert!(stream.chunks.recv().await.unwrap().is_ok());
        assert_eq!(stream.chunks.recv().await.unwrap().unwrap_err().code, ErrorCode::ProviderFailed);
        assert!(stream.chunks.recv().await.is_none());
    }

    #[tokio::test]
    async fn an_answer_without_audio_is_an_error() {
        let (url, _task) = server(|mut socket| async move { socket.write_all(b"0\r\n\r\n").await.unwrap() }).await;
        let error = open(&url, 1.0, &CancellationToken::new()).await.err().unwrap();
        assert_eq!(error.code, ErrorCode::InvalidResponse);
    }

    #[tokio::test]
    async fn the_missing_speed_is_added_to_the_audio() {
        let (url, _task) = server(|mut socket| async move {
            chunk(&mut socket, &pcm(&[1000; 24_000])).await.unwrap();
            socket.write_all(b"0\r\n\r\n").await.unwrap();
        })
        .await;
        let (audio, _) = open(&url, 1.5, &CancellationToken::new()).await.unwrap().collect().await.unwrap();
        assert!((14_500..17_500).contains(&audio.len()), "{}", audio.len());
    }

    #[test]
    fn a_key_never_travels_without_encryption() {
        for (address, accepted) in [
            ("https://voices.example.com/", true),
            ("http://localhost:5000", true),
            ("http://voices.example.com", false),
            ("voices.example.com", false),
            ("file:///c:/voices", false),
        ] {
            let result = safe_endpoint(&config(ProviderKind::ElevenLabs, address), "https://example.com");
            assert_eq!(result.is_ok(), accepted, "{address}");
        }
    }

    #[test]
    fn a_damaged_key_is_reported_without_showing_it() {
        let mut config = config(ProviderKind::ElevenLabs, "https://example.com");
        assert!(!format!("{:?}", key_header(&config).unwrap()).contains("test-key"));
        config.key = Some(Secret::new("first line\nsecond line"));
        let error = key_header(&config).unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidApiKey);
        assert!(!format!("{error:?}").contains("second line"));
    }
}
