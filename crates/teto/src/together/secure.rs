//! The encrypted connection: a Noise handshake that proves both sides, then frames of one size.
//!
//! The cryptography is `snow`'s and none of it is composed here. `XKpsk0` means that the guest
//! knows the host's key beforehand, that the guest shows its own key to the host alone, and that
//! the link's secret is part of the very first byte.

use std::time::Duration;

use serde::Serialize;
use serde::de::DeserializeOwned;
use snow::{Builder, HandshakeState, TransportState};
use tokio::io::{AsyncRead, AsyncReadExt as _, AsyncWrite, AsyncWriteExt as _};
use tokio::time::{Instant, sleep_until, timeout};
use zeroize::Zeroizing;

const NOISE: &str = "Noise_XKpsk0_25519_ChaChaPoly_BLAKE2s";
/// Both sides mix this in, so another protocol or version cannot be mistaken for this one.
const PROLOGUE: &[u8] = b"teto watch-together 2";
/// The length of every key and of the secret.
pub(super) const KEY: usize = 32;
/// What the cipher adds to a message to prove it.
const TAG: usize = 16;
/// The length of the three messages of the handshake.
const HANDSHAKE: [usize; 3] = [KEY + TAG, KEY + TAG, KEY + TAG + TAG];
/// The longest of them.
const STEP: usize = HANDSHAKE[2];
/// The length of every frame after the handshake, whatever it says.
pub(super) const FRAME: usize = 1024;
/// How long a message may be before it is encrypted.
pub(super) const MESSAGE: usize = FRAME - TAG;
/// The bytes that give a frame's length.
const PREFIX: usize = 2;

/// How long the other side is given to read a last message.
const CLOSING: Duration = Duration::from_secs(1);

/// Why a connection ended. None says anything of who was on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SecureError {
    /// The other side is gone.
    Closed,
    /// The other side did not prove what it had to.
    Refused,
    /// A frame that is not one, was changed, or came out of turn.
    BadFrame,
    /// A message this version does not know, or with a value out of bounds.
    BadMessage,
    /// A write did not go through in time.
    Slow,
    /// The system gave no randomness, or the library refused its own parameters.
    Internal,
}

/// The secret of a link.
#[derive(Clone, PartialEq, Eq)]
pub(super) struct Secret(Zeroizing<[u8; KEY]>);

impl Secret {
    pub fn random() -> Result<Self, SecureError> {
        let mut bytes = Zeroizing::new([0; KEY]);
        getrandom::fill(&mut *bytes).map_err(|_| SecureError::Internal)?;
        Ok(Self(bytes))
    }

    pub fn bytes(&self) -> &[u8; KEY] {
        &self.0
    }
}

impl From<[u8; KEY]> for Secret {
    fn from(bytes: [u8; KEY]) -> Self {
        Self(Zeroizing::new(bytes))
    }
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret(..)")
    }
}

/// What one side is known by.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct PublicKey(pub(super) [u8; KEY]);

impl std::fmt::Debug for PublicKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PublicKey(..)")
    }
}

/// The key one side proves itself with, drawn for one session and kept in memory only.
pub(super) struct KeyPair {
    private: Zeroizing<Vec<u8>>,
    pub public: PublicKey,
}

impl KeyPair {
    pub fn generate() -> Result<Self, SecureError> {
        let pair = builder()?
            .generate_keypair()
            .map_err(|_| SecureError::Internal)?;
        let public = pair.public.as_slice().try_into();
        Ok(Self {
            private: Zeroizing::new(pair.private),
            public: PublicKey(public.map_err(|_| SecureError::Internal)?),
        })
    }
}

/// An encrypted connection to a side that proved itself.
pub(super) struct Channel<S> {
    stream: S,
    noise: TransportState,
    /// The key the other side proved it has.
    pub peer: PublicKey,
    /// The frame being received. It is kept here so that waiting for one can be given up and
    /// taken up again without losing what came.
    incoming: Box<[u8; PREFIX + FRAME]>,
    filled: usize,
    patience: Duration,
}

impl<S: AsyncRead + AsyncWrite + Unpin> Channel<S> {
    /// The guest's side: goes on only with the host whose key is `host`. `patience` is how long
    /// one write may take, here and later.
    pub async fn dial(
        mut stream: S,
        own: &KeyPair,
        host: PublicKey,
        secret: &Secret,
        patience: Duration,
    ) -> Result<Self, SecureError> {
        let mut noise = builder()?
            .prologue(PROLOGUE)
            .and_then(|noise| noise.psk(0, secret.bytes()))
            .and_then(|noise| noise.local_private_key(&own.private))
            .and_then(|noise| noise.remote_public_key(&host.0))
            .and_then(Builder::build_initiator)
            .map_err(|_| SecureError::Internal)?;
        write_step(&mut stream, &mut noise, patience).await?;
        read_step(&mut stream, &mut noise, HANDSHAKE[1]).await?;
        write_step(&mut stream, &mut noise, patience).await?;
        Self::ready(stream, noise, patience)
    }

    /// The host's side, with the secret the other one has, as its place among `secrets`. Someone
    /// without any of them is not answered, and is hung up on at `deadline` whatever they sent:
    /// earlier would tell them what is here.
    pub async fn accept_until(
        mut stream: S,
        own: &KeyPair,
        secrets: &[Secret],
        patience: Duration,
        deadline: Instant,
    ) -> Result<(Self, usize), SecureError> {
        match Self::answer(&mut stream, own, secrets, patience).await {
            Ok((noise, place)) => Ok((Self::ready(stream, noise, patience)?, place)),
            Err(error) => {
                if matches!(error, SecureError::Refused | SecureError::BadFrame) {
                    sleep_until(deadline).await;
                }
                Err(error)
            }
        }
    }

    /// The host's side for the tests that have no need of the deadline.
    #[cfg(test)]
    pub async fn accept(
        stream: S,
        own: &KeyPair,
        secret: &Secret,
        patience: Duration,
    ) -> Result<Self, SecureError> {
        let secrets = std::slice::from_ref(secret);
        let opened = Self::accept_until(stream, own, secrets, patience, Instant::now()).await;
        opened.map(|(channel, _)| channel)
    }

    async fn answer(
        stream: &mut S,
        own: &KeyPair,
        secrets: &[Secret],
        patience: Duration,
    ) -> Result<(HandshakeState, usize), SecureError> {
        let first = read_bytes(stream, HANDSHAKE[0]).await?;
        let mut opened = None;
        // The first message can only be read with the secret it was made with. Every one is tried,
        // so that the time it takes does not say which it was.
        for (place, secret) in secrets.iter().enumerate() {
            let mut noise = builder()?
                .prologue(PROLOGUE)
                .and_then(|noise| noise.psk(0, secret.bytes()))
                .and_then(|noise| noise.local_private_key(&own.private))
                .and_then(Builder::build_responder)
                .map_err(|_| SecureError::Internal)?;
            if noise.read_message(&first, &mut [0; STEP]).is_ok() {
                opened.get_or_insert((noise, place));
            }
        }
        let (mut noise, place) = opened.ok_or(SecureError::Refused)?;
        write_step(stream, &mut noise, patience).await?;
        read_step(stream, &mut noise, HANDSHAKE[2]).await?;
        Ok((noise, place))
    }

    fn ready(stream: S, noise: HandshakeState, patience: Duration) -> Result<Self, SecureError> {
        let peer = noise
            .get_remote_static()
            .and_then(|key| key.try_into().ok())
            .map(PublicKey)
            .ok_or(SecureError::Refused)?;
        Ok(Self {
            stream,
            noise: noise
                .into_transport_mode()
                .map_err(|_| SecureError::Refused)?,
            peer,
            incoming: Box::new([0; PREFIX + FRAME]),
            filled: 0,
            patience,
        })
    }

    /// Sends one message, filled up with spaces so that every frame has the same length.
    pub async fn send(&mut self, message: &impl Serialize) -> Result<(), SecureError> {
        let mut plain = serde_json::to_vec(message).map_err(|_| SecureError::BadMessage)?;
        if plain.len() > MESSAGE {
            return Err(SecureError::BadMessage);
        }
        plain.resize(MESSAGE, b' ');
        let mut frame = [0; FRAME];
        let length = self
            .noise
            .write_message(&plain, &mut frame)
            .map_err(|_| SecureError::Internal)?;
        write_frame(&mut self.stream, &frame[..length], self.patience).await
    }

    /// Sends a last message and closes. What the other side still says is read and dropped for a
    /// moment: closing on it would make the system throw the last message away.
    pub async fn close_with(&mut self, message: &impl Serialize) -> Result<(), SecureError> {
        self.send(message).await?;
        let rest = async {
            let _ = self.stream.shutdown().await;
            let mut dropped = [0; FRAME];
            while matches!(self.stream.read(&mut dropped).await, Ok(1..)) {}
        };
        let _ = timeout(CLOSING, rest).await;
        Ok(())
    }

    /// Waits for the next message. It may be dropped while it waits and called again: nothing
    /// received is lost. After an error the connection has to be closed.
    pub async fn receive<T: DeserializeOwned>(&mut self) -> Result<T, SecureError> {
        while self.filled < PREFIX + FRAME {
            let wanted = match self.filled {
                0..PREFIX => PREFIX,
                _ if length_of([self.incoming[0], self.incoming[1]]) != FRAME => {
                    return Err(SecureError::BadFrame);
                }
                _ => PREFIX + FRAME,
            };
            let read = self
                .stream
                .read(&mut self.incoming[self.filled..wanted])
                .await
                .map_err(|_| SecureError::Closed)?;
            if read == 0 {
                return Err(SecureError::Closed);
            }
            self.filled += read;
        }
        self.filled = 0;
        let mut plain = [0; FRAME];
        let length = self
            .noise
            .read_message(&self.incoming[PREFIX..], &mut plain)
            .map_err(|_| SecureError::BadFrame)?;
        serde_json::from_slice(&plain[..length]).map_err(|_| SecureError::BadMessage)
    }
}

fn builder<'a>() -> Result<Builder<'a>, SecureError> {
    let suite = NOISE.parse().map_err(|_| SecureError::Internal)?;
    Ok(Builder::new(suite))
}

fn length_of(prefix: [u8; PREFIX]) -> usize {
    usize::from(u16::from_be_bytes(prefix))
}

/// Writes the next message of the handshake.
async fn write_step<S: AsyncWrite + Unpin>(
    stream: &mut S,
    noise: &mut HandshakeState,
    patience: Duration,
) -> Result<(), SecureError> {
    let mut step = [0; STEP];
    let length = noise
        .write_message(&[], &mut step)
        .map_err(|_| SecureError::Refused)?;
    write_frame(stream, &step[..length], patience).await
}

/// Reads the next message of the handshake, which has exactly `length` bytes.
async fn read_step<S: AsyncRead + Unpin>(
    stream: &mut S,
    noise: &mut HandshakeState,
    length: usize,
) -> Result<(), SecureError> {
    let step = read_bytes(stream, length).await?;
    noise
        .read_message(&step, &mut [0; STEP])
        .map_err(|_| SecureError::Refused)?;
    Ok(())
}

/// Reads a message of the handshake as it came.
async fn read_bytes<S: AsyncRead + Unpin>(
    stream: &mut S,
    length: usize,
) -> Result<Vec<u8>, SecureError> {
    let mut prefix = [0; PREFIX];
    let closed = |_| SecureError::Closed;
    stream.read_exact(&mut prefix).await.map_err(closed)?;
    if length_of(prefix) != length {
        return Err(SecureError::BadFrame);
    }
    let mut step = vec![0; length];
    stream.read_exact(&mut step).await.map_err(closed)?;
    Ok(step)
}

async fn write_frame<S: AsyncWrite + Unpin>(
    stream: &mut S,
    body: &[u8],
    patience: Duration,
) -> Result<(), SecureError> {
    let length = u16::try_from(body.len()).map_err(|_| SecureError::BadFrame)?;
    let mut frame = Vec::with_capacity(PREFIX + body.len());
    frame.extend_from_slice(&length.to_be_bytes());
    frame.extend_from_slice(body);
    let write = async {
        stream.write_all(&frame).await?;
        stream.flush().await
    };
    match timeout(patience, write).await {
        Ok(Ok(())) => Ok(()),
        Ok(Err(_)) => Err(SecureError::Closed),
        Err(_) => Err(SecureError::Slow),
    }
}
