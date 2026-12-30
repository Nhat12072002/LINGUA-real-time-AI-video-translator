//! Turns downloaded audio into samples while it arrives. Network packets end
//! anywhere, so every decoder keeps what it cannot use yet.

use crate::contract::SpeechStream;
use crate::http::Http;
use base64::Engine;
use lingua_audio::dsp::wav;
use lingua_types::{AppError, AppResult, ErrorCode};
use reqwest::Response;
use reqwest::header::CONTENT_TYPE;
use serde::Deserialize;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

/// Raw audio of OpenAI, and by convention of compatible servers.
pub const PCM_RATE: u32 = 24_000;
/// A real WAV header has less than 100 bytes, unless it carries long comments.
const MAX_HEADER: usize = 64 * 1024;

/// Reads the audio of `response`. Returns when the first samples exist. The rest
/// is downloaded in the background until the receiver is dropped.
pub async fn play(
    http: &Http,
    mut response: Response,
    mut decoder: Decoder,
    cancel: &CancellationToken,
) -> AppResult<SpeechStream> {
    if let Decoder::Unknown(_) = decoder {
        check_mime(http, &response)?;
    }
    let mut first = vec![];
    while first.is_empty() {
        match http.next_chunk(&mut response, cancel).await? {
            Some(bytes) => decoder.feed(&bytes, &mut first).map_err(|e| name_provider(http, e))?,
            None => {
                decoder.finish(&mut first).map_err(|e| name_provider(http, e))?;
                if first.is_empty() {
                    return Err(name_provider(http, unusable("no audio")));
                }
                return Ok(SpeechStream::complete(first, decoder.rate()));
            }
        }
    }
    let rate = decoder.rate();
    let (tx, chunks) = mpsc::channel(SpeechStream::CAPACITY);
    let _ = tx.try_send(Ok(first));
    tokio::spawn(download(http.clone(), response, decoder, tx, cancel.clone()));
    Ok(SpeechStream { rate, chunks })
}

async fn download(
    http: Http,
    mut response: Response,
    mut decoder: Decoder,
    tx: mpsc::Sender<AppResult<Vec<f32>>>,
    cancel: CancellationToken,
) {
    let mut open = true;
    while open {
        let received = tokio::select! {
            _ = tx.closed() => return,
            r = http.next_chunk(&mut response, &cancel) => r,
        };
        let mut samples = vec![];
        let result = match received {
            Ok(Some(bytes)) => decoder.feed(&bytes, &mut samples),
            Ok(None) => {
                open = false;
                decoder.finish(&mut samples)
            }
            Err(e) => Err(e),
        };
        let messages =
            [(!samples.is_empty()).then_some(Ok(samples)), result.err().map(|e| Err(name_provider(&http, e)))];
        for message in messages.into_iter().flatten() {
            open &= message.is_ok();
            tokio::select! {
                // Nobody has to read the rest after a cancellation.
                _ = cancel.cancelled() => {
                    let _ = tx.try_send(Err(AppError::cancelled()));
                    return;
                }
                sent = tx.send(message) => if sent.is_err() { return },
            }
        }
    }
}

fn unusable(what: &str) -> AppError {
    AppError::new(ErrorCode::InvalidResponse, what)
}

/// The decoders do not know who sent the audio.
fn name_provider(http: &Http, error: AppError) -> AppError {
    if error.code != ErrorCode::InvalidResponse {
        return error;
    }
    AppError::new(ErrorCode::InvalidResponse, format!("{} sent no usable speech.", http.provider()))
        .with_hint(format!("Check the voice model and the voice. ({})", error.message))
}

fn check_mime(http: &Http, response: &Response) -> AppResult<()> {
    let mime = response.headers().get(CONTENT_TYPE).and_then(|m| m.to_str().ok()).unwrap_or_default();
    match ["mpeg", "mp3", "ogg", "opus", "aac", "flac", "json", "html"].iter().find(|bad| mime.contains(*bad)) {
        Some(_) => Err(name_provider(http, unusable(&format!("the format is {mime}")))),
        None => Ok(()),
    }
}

pub enum Decoder {
    /// Raw 16-bit samples at [`PCM_RATE`].
    Pcm(Pcm),
    /// A WAV file, or raw samples from a server that ignores the requested format.
    Unknown(Vec<u8>),
    Wav(Wav),
    /// Raw samples in base64 inside the events of a chat answer.
    Events(Events),
}

impl Decoder {
    pub fn pcm() -> Self {
        Self::Pcm(Pcm::default())
    }

    pub fn unknown() -> Self {
        Self::Unknown(vec![])
    }

    pub fn events() -> Self {
        Self::Events(Events::default())
    }

    /// Valid as soon as samples have come out.
    fn rate(&self) -> u32 {
        match self {
            Self::Wav(w) => w.rate,
            _ => PCM_RATE,
        }
    }

    fn feed(&mut self, bytes: &[u8], out: &mut Vec<f32>) -> AppResult<()> {
        match self {
            Self::Pcm(pcm) => pcm.feed(bytes, out),
            Self::Wav(wav) => return wav.feed(bytes, out),
            Self::Events(events) => return events.feed(bytes, out),
            Self::Unknown(start) => {
                start.extend_from_slice(bytes);
                if start.len() >= 4 {
                    let start = std::mem::take(start);
                    *self = match &start[..4] {
                        b"RIFF" => Self::Wav(Wav::default()),
                        [b'I', b'D', b'3', _] | b"OggS" | b"fLaC" => return Err(unusable("a compressed format")),
                        _ => Self::pcm(),
                    };
                    return self.feed(&start, out);
                }
            }
        }
        Ok(())
    }

    fn finish(&mut self, out: &mut Vec<f32>) -> AppResult<()> {
        match self {
            Self::Events(events) => events.feed(b"\n", out),
            Self::Wav(wav) if !wav.in_data => Err(unusable("the WAV file has no audio")),
            // Too short to be a file.
            Self::Unknown(start) => {
                Pcm::default().feed(start, out);
                Ok(())
            }
            _ => Ok(()),
        }
    }
}

#[derive(Default)]
pub struct Pcm {
    /// First half of a sample whose second half is in the next packet.
    half: Option<u8>,
}

impl Pcm {
    fn feed(&mut self, bytes: &[u8], out: &mut Vec<f32>) {
        let mut bytes = bytes;
        if let (Some(low), Some((high, rest))) = (self.half, bytes.split_first()) {
            wav::pcm16_to_f32(&[low, *high], out);
            self.half = None;
            bytes = rest;
        }
        wav::pcm16_to_f32(bytes, out);
        if bytes.len() % 2 == 1 {
            self.half = bytes.last().copied();
        }
    }
}

/// Decodes a WAV file of any sample format piece by piece.
#[derive(Default)]
pub struct Wav {
    /// The header first, then only bytes that do not make a whole frame yet.
    pending: Vec<u8>,
    /// Everything before the samples, repeated in front of every piece.
    header: Vec<u8>,
    in_data: bool,
    frame: usize,
    /// Audio bytes that are still missing. Comments may follow the audio.
    left: usize,
    rate: u32,
}

impl Wav {
    fn feed(&mut self, bytes: &[u8], out: &mut Vec<f32>) -> AppResult<()> {
        self.pending.extend_from_slice(bytes);
        if !self.in_data && !self.read_header()? {
            return Ok(());
        }
        let ready = self.pending.len().min(self.left) / self.frame * self.frame;
        if ready == 0 {
            return Ok(());
        }
        let mut piece = self.header.clone();
        piece.extend_from_slice(&(ready as u32).to_le_bytes());
        piece.extend(self.pending.drain(..ready));
        self.left -= ready;
        let (samples, rate) = wav::decode(&piece)?;
        self.rate = rate;
        out.extend(samples);
        Ok(())
    }

    /// True when the samples begin at the start of `pending`.
    fn read_header(&mut self) -> AppResult<bool> {
        let mut at = 12;
        while let Some(chunk) = self.pending.get(at..at + 8) {
            let size = u32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]) as usize;
            if chunk.starts_with(b"data") {
                if self.frame == 0 {
                    return Err(unusable("the WAV file does not name its format"));
                }
                // Servers that stream do not know the size yet and send zero or the maximum.
                self.left = if size == 0 { usize::MAX } else { size };
                self.header = self.pending.drain(..at + 8).collect();
                self.header.truncate(at + 4);
                self.in_data = true;
                return Ok(true);
            }
            if chunk.starts_with(b"fmt ") {
                let Some(align) = self.pending.get(at + 20..at + 22) else { return Ok(false) };
                self.frame = u16::from_le_bytes([align[0], align[1]]) as usize;
            }
            at += 8 + size + (size & 1);
            if at > MAX_HEADER {
                return Err(unusable("the WAV header is too long"));
            }
        }
        Ok(false)
    }
}

/// Cuts the pieces of an answer into server-sent events.
#[derive(Default)]
pub struct EventReader {
    line: Vec<u8>,
}

impl EventReader {
    /// What comes instead of an event at the end of an answer.
    pub const DONE: &[u8] = b"[DONE]";

    /// Hands over the data of every event that is complete.
    pub fn feed(&mut self, bytes: &[u8], mut take: impl FnMut(&[u8]) -> AppResult<()>) -> AppResult<()> {
        for byte in bytes {
            if *byte != b'\n' {
                self.line.push(*byte);
                continue;
            }
            let line = std::mem::take(&mut self.line);
            if let Some(data) = line.strip_prefix(b"data:") {
                take(data.trim_ascii())?;
            }
        }
        Ok(())
    }
}

/// The events of a chat answer with audio.
#[derive(Default)]
pub struct Events {
    reader: EventReader,
    pcm: Pcm,
}

#[derive(Deserialize)]
struct Event {
    #[serde(default)]
    choices: Vec<EventChoice>,
    error: Option<serde_json::Value>,
}

#[derive(Deserialize)]
struct EventChoice {
    delta: Option<Delta>,
}

#[derive(Deserialize)]
struct Delta {
    audio: Option<AudioDelta>,
}

#[derive(Deserialize)]
struct AudioDelta {
    data: Option<String>,
}

impl Events {
    fn feed(&mut self, bytes: &[u8], out: &mut Vec<f32>) -> AppResult<()> {
        let Self { reader, pcm } = self;
        reader.feed(bytes, |data| Self::event(data, pcm, out))
    }

    fn event(data: &[u8], pcm: &mut Pcm, out: &mut Vec<f32>) -> AppResult<()> {
        if data == EventReader::DONE {
            return Ok(());
        }
        let event: Event = serde_json::from_slice(data).map_err(|_| unusable("a part of the answer is damaged"))?;
        if let Some(error) = event.error {
            let message = error.get("message").and_then(|m| m.as_str()).unwrap_or("the service stopped");
            return Err(unusable(message));
        }
        let pieces = event.choices.into_iter().filter_map(|c| c.delta?.audio?.data);
        for piece in pieces {
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(piece.trim())
                .map_err(|_| unusable("the audio is damaged"))?;
            pcm.feed(&bytes, out);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::shared_client;
    use std::time::Duration;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{TcpListener, TcpStream};

    fn ramp(count: usize) -> Vec<f32> {
        (0..count).map(|i| (i as i16 * 7 - 300) as f32 / 32_768.0).collect()
    }

    fn pcm_bytes(samples: &[f32]) -> Vec<u8> {
        samples.iter().flat_map(|s| ((s * 32_768.0) as i16).to_le_bytes()).collect()
    }

    /// Feeds pieces of every awkward size.
    fn decode_in_pieces(new: fn() -> Decoder, bytes: &[u8]) -> Vec<(Vec<f32>, u32)> {
        [1, 2, 3, 7, 45, bytes.len()]
            .into_iter()
            .map(|size| {
                let (mut decoder, mut out) = (new(), vec![]);
                bytes.chunks(size).for_each(|c| decoder.feed(c, &mut out).unwrap());
                decoder.finish(&mut out).unwrap();
                (out, decoder.rate())
            })
            .collect()
    }

    fn wav_file(samples: &[f32], rate: u32, size: Option<u32>, tail: &[u8]) -> Vec<u8> {
        let mut file = wav::encode(&[], rate);
        file.extend(pcm_bytes(samples));
        file[40..44].copy_from_slice(&size.unwrap_or(samples.len() as u32 * 2).to_le_bytes());
        file.extend_from_slice(tail);
        file
    }

    #[test]
    fn raw_samples_survive_every_packet_size() {
        let samples = ramp(100);
        for new in [Decoder::pcm as fn() -> Decoder, Decoder::unknown] {
            for (out, rate) in decode_in_pieces(new, &pcm_bytes(&samples)) {
                assert_eq!((out, rate), (samples.clone(), PCM_RATE));
            }
        }
    }

    #[test]
    fn wav_files_survive_every_packet_size() {
        let samples = ramp(100);
        for file in [
            wav_file(&samples, 22_050, None, b"LIST\x04\0\0\0abcd"),
            wav_file(&samples, 22_050, Some(0), b""),
            wav_file(&samples, 22_050, Some(u32::MAX), b""),
        ] {
            for (out, rate) in decode_in_pieces(Decoder::unknown, &file) {
                assert_eq!((out, rate), (samples.clone(), 22_050));
            }
        }
    }

    #[test]
    fn stereo_float_files_become_mono() {
        let mut file = wav::encode(&[], 48_000);
        file[20] = 3;
        file[22] = 2;
        file[32] = 8;
        file[34] = 32;
        file[40..44].fill(0xFF);
        for (left, right) in [(0.5f32, 0.25f32), (-0.5, 0.0)] {
            file.extend(left.to_le_bytes());
            file.extend(right.to_le_bytes());
        }
        for (out, rate) in decode_in_pieces(Decoder::unknown, &file) {
            assert_eq!((out, rate), (vec![0.375, -0.25], 48_000));
        }
    }

    #[test]
    fn chat_events_survive_every_packet_size() {
        let samples = ramp(9);
        let bytes = pcm_bytes(&samples);
        let encode = |b: &[u8]| base64::engine::general_purpose::STANDARD.encode(b);
        // The first piece ends in the middle of a sample. The last event has no line end.
        let text = format!(
            "data: {{\"choices\":[{{\"delta\":{{\"role\":\"assistant\",\"audio\":{{\"id\":\"a\",\"transcript\":\"Xin\"}}}}}}]}}\r\n\r\n\
             : ping\n\
             data: {{\"choices\":[{{\"delta\":{{\"audio\":{{\"data\":\"{}\"}}}}}}]}}\n\n\
             data: {{\"choices\":[{{\"delta\":{{\"audio\":{{\"expires_at\":1}}}}}}]}}\n\n\
             data: {{\"choices\":[],\"usage\":{{}}}}\n\n\
             data: {{\"choices\":[{{\"delta\":{{\"audio\":{{\"data\":\"{}\"}}}}}}]}}",
            encode(&bytes[..5]),
            encode(&bytes[5..]),
        );
        for (out, _) in decode_in_pieces(Decoder::events, text.as_bytes()) {
            assert_eq!(out, samples);
        }
        let mut done = Decoder::events();
        assert!(done.feed(b"data: [DONE]\n\n", &mut vec![]).is_ok());
    }

    #[test]
    fn audio_that_cannot_be_played_is_refused() {
        for bytes in [&b"ID3\x04 mp3"[..], b"OggS....", b"fLaC....", b"RIFF\0\0\0\0WAVEdata\x04\0\0\0abcd"] {
            assert!(Decoder::unknown().feed(bytes, &mut vec![]).is_err());
        }
        let mut huge = b"RIFF\0\0\0\0WAVELIST\xFF\xFF\xFF\x7F".to_vec();
        huge.extend([0; 16]);
        assert!(Decoder::unknown().feed(&huge, &mut vec![]).is_err());
        for bytes in [&b"data: {broken\n"[..], b"data: {\"error\":{\"message\":\"x\"}}\n"] {
            assert!(Decoder::events().feed(bytes, &mut vec![]).is_err());
        }
    }

    /// A server that sends what the test tells it, when the test tells it.
    async fn connect(length: &'static str) -> (Http, Response, TcpStream) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        let http = Http::new(shared_client().unwrap(), "TestAI", 60_000, 0);
        let serve = async {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = vec![0; 4096];
            let _ = socket.read(&mut request).await.unwrap();
            let head = format!("HTTP/1.1 200 OK\r\ncontent-type: audio/pcm\r\n{length}\r\n");
            socket.write_all(head.as_bytes()).await.unwrap();
            socket
        };
        let cancel = CancellationToken::new();
        let (response, socket) = tokio::join!(http.send(reqwest::Method::GET, &url, &cancel, |r| r), serve);
        (http, response.unwrap(), socket)
    }

    #[tokio::test]
    async fn the_first_audio_is_available_before_the_rest_exists() {
        let (http, response, mut socket) = connect("").await;
        socket.write_all(&[0, 64, 0]).await.unwrap();
        let mut stream = play(&http, response, Decoder::pcm(), &CancellationToken::new()).await.unwrap();
        assert_eq!(stream.chunks.recv().await.unwrap().unwrap(), [0.5]);
        socket.write_all(&[192, 0, 64]).await.unwrap();
        drop(socket);
        let mut rest = vec![];
        while let Some(chunk) = stream.chunks.recv().await {
            rest.extend(chunk.unwrap());
        }
        assert_eq!(rest, [-0.5, 0.5]);
    }

    #[tokio::test]
    async fn dropping_the_receiver_stops_the_download() {
        let (http, response, mut socket) = connect("").await;
        socket.write_all(&[0; 64]).await.unwrap();
        let stream = play(&http, response, Decoder::pcm(), &CancellationToken::new()).await.unwrap();
        drop(stream);
        // The connection is closed without waiting for more data.
        let closed = tokio::time::timeout(Duration::from_secs(5), socket.read(&mut [0; 8])).await.unwrap();
        assert!(matches!(closed, Ok(0) | Err(_)));
    }

    #[tokio::test]
    async fn cancelling_and_a_broken_connection_end_the_stream_with_an_error() {
        let (http, response, mut socket) = connect("").await;
        socket.write_all(&[0; 64]).await.unwrap();
        let cancel = CancellationToken::new();
        let stream = play(&http, response, Decoder::pcm(), &cancel).await.unwrap();
        cancel.cancel();
        assert!(stream.collect().await.unwrap_err().is_cancelled());

        let (http, response, mut socket) = connect("content-length: 1000\r\n").await;
        socket.write_all(&[0; 64]).await.unwrap();
        drop(socket);
        let stream = play(&http, response, Decoder::pcm(), &CancellationToken::new()).await.unwrap();
        assert_eq!(stream.collect().await.unwrap_err().code, ErrorCode::ProviderFailed);
    }

    #[tokio::test]
    async fn an_answer_without_audio_is_an_error() {
        let (http, response, socket) = connect("").await;
        drop(socket);
        let error = play(&http, response, Decoder::pcm(), &CancellationToken::new()).await.err().unwrap();
        assert_eq!(error.code, ErrorCode::InvalidResponse);
        assert!(error.message.starts_with("TestAI"));
    }
}
