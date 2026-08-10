//! The `ckc serve` wire format — a length-prefixed frame of length-prefixed
//! fields, and nothing else.
//!
//! **There is no codec here, and that is the design.** A resident compiler is not
//! a disk cache: nothing of the compiler's internal state — no HIR, no interner,
//! no CST — is ever serialized. What crosses the socket is a *request* (four short
//! strings and two paths) and a *response* (an exit code and three byte blobs).
//! That is small enough that a format is a dozen lines of `u32` arithmetic, which
//! is why the no-external-dependency rule costs nothing here: a serde/bincode
//! edge would buy nothing this file does not already have.
//!
//! ```text
//! frame   := u32le len, payload[len]
//! payload := field*                       (fields are positional)
//! field   := u32le len, bytes[len]
//! ```
//!
//! Every discriminator is spelled as a **word**, not a tag byte, so a frame
//! captured off the socket reads as itself under `xxd`. The cost is a handful of
//! bytes on a message that already carries an object file.
//!
//! Paths cross as raw OS bytes (`OsStrExt`), never as `String`: a path is not
//! required to be UTF-8, and a lossy conversion at this boundary would turn a
//! valid app directory into a "no such file" from the far side of a socket — the
//! worst possible place to debug it.

use std::io::{Read, Write};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::PathBuf;

/// The protocol's magic-and-version word, the first field of every request.
///
/// A server only ever speaks to a client built from the *same binary* (the
/// identity handshake below enforces it), so this cannot drift in practice — it
/// is here so that a frame arriving from something else at all is rejected as
/// what it is, rather than misread as a short request.
pub(crate) const MAGIC: &str = "ckserve1";

/// The largest frame either side will read. An object file for the largest corpus
/// entry is well under a megabyte; 64 MiB is four orders of magnitude of headroom
/// and still bounds a hostile or corrupt length prefix to an allocation that
/// fails cleanly instead of aborting the process.
const MAX_FRAME: usize = 64 << 20;

/// What one transaction is asked to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    /// `ckc check <dir> --stdlib <p>` — front-end only, answered as text.
    Check,
    /// The compile transaction: the app's entry object bytes. The client links
    /// and runs them; linking is a fresh subprocess with no in-process state, so
    /// residency has nothing to offer it.
    Object,
}

impl Kind {
    /// The wire word for this kind.
    fn word(self) -> &'static str {
        match self {
            Self::Check => "check",
            Self::Object => "object",
        }
    }

    /// The kind a wire word names, or `None` for anything else.
    fn from_word(word: &str) -> Option<Self> {
        match word {
            "check" => Some(Self::Check),
            "object" => Some(Self::Object),
            _ => None,
        }
    }
}

/// One compilation transaction, as it crosses the socket.
///
/// `style` and `cwd` are the **client's**, not the server's: both are inputs to
/// the exact bytes a check renders, and both are properties of the process the
/// user is looking at (see `crate::check`). Sending them is what makes a served
/// check substitutable for a local one rather than merely similar to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Request {
    /// The build identity of the client's own `ckc` binary. The server refuses a
    /// mismatch rather than answering with a different compiler's opinion.
    pub(crate) identity: String,
    pub(crate) kind: Kind,
    /// The app root — already canonicalized by the client.
    pub(crate) app: PathBuf,
    /// The stdlib root — already canonicalized by the client.
    pub(crate) stdlib: PathBuf,
    /// `check`: whether to emit `trap.md` blocks. `object`: unused.
    pub(crate) traps: bool,
    /// `object`: the Cranelift backend level, as its `--opt` flag word.
    pub(crate) opt: String,
    /// Whether the client's stderr wants ANSI marks (`bold`) or not (`plain`).
    pub(crate) bold: bool,
    /// The client's current directory, for the one path rule.
    pub(crate) cwd: PathBuf,
}

impl Request {
    /// Encode to a frame payload.
    fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        push(&mut out, MAGIC.as_bytes());
        push(&mut out, self.identity.as_bytes());
        push(&mut out, self.kind.word().as_bytes());
        push(&mut out, self.app.as_os_str().as_bytes());
        push(&mut out, self.stdlib.as_os_str().as_bytes());
        push(&mut out, flag(self.traps, "traps"));
        push(&mut out, self.opt.as_bytes());
        push(&mut out, flag(self.bold, "bold"));
        push(&mut out, self.cwd.as_os_str().as_bytes());
        out
    }

    /// Decode a frame payload, or say which field was wrong.
    fn decode(payload: &[u8]) -> Result<Self, String> {
        let fields = split(payload)?;
        let [magic, identity, kind, app, stdlib, traps, opt, bold, cwd] = &fields[..] else {
            return Err(format!(
                "a request carries 9 fields, this one carried {}",
                fields.len()
            ));
        };
        if magic.as_slice() != MAGIC.as_bytes() {
            return Err(format!(
                "not a `{MAGIC}` frame (its first field was {} bytes)",
                magic.len()
            ));
        }
        let kind = text(kind, "kind")?;
        Ok(Self {
            identity: text(identity, "identity")?,
            kind: Kind::from_word(&kind)
                .ok_or_else(|| format!("`{kind}` is not a transaction kind"))?,
            app: path(app),
            stdlib: path(stdlib),
            traps: traps.as_slice() == b"traps",
            opt: text(opt, "opt")?,
            bold: bold.as_slice() == b"bold",
            cwd: path(cwd),
        })
    }
}

/// What one transaction produced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Response {
    /// The exit status the client should adopt.
    pub(crate) code: i32,
    /// Bytes for the client's stdout.
    pub(crate) stdout: String,
    /// Bytes for the client's stderr.
    pub(crate) stderr: String,
    /// The emitted object, for a successful `object` transaction; empty otherwise.
    pub(crate) artifact: Vec<u8>,
}

impl Response {
    /// A transaction that produced only diagnostics (no artifact).
    pub(crate) fn text(code: i32, stdout: String, stderr: String) -> Self {
        Self {
            code,
            stdout,
            stderr,
            artifact: Vec::new(),
        }
    }

    /// A refusal the server itself raises, before or instead of compiling.
    pub(crate) fn refused(message: &str) -> Self {
        Self::text(1, String::new(), format!("ckc: {message}\n"))
    }

    /// Encode to a frame payload.
    fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        push(&mut out, self.code.to_string().as_bytes());
        push(&mut out, self.stdout.as_bytes());
        push(&mut out, self.stderr.as_bytes());
        push(&mut out, &self.artifact);
        out
    }

    /// Decode a frame payload, or say which field was wrong.
    fn decode(payload: &[u8]) -> Result<Self, String> {
        let fields = split(payload)?;
        let [code, stdout, stderr, artifact] = &fields[..] else {
            return Err(format!(
                "a response carries 4 fields, this one carried {}",
                fields.len()
            ));
        };
        let code = text(code, "code")?;
        Ok(Self {
            code: code
                .parse()
                .map_err(|_| format!("`{code}` is not an exit code"))?,
            stdout: text(stdout, "stdout")?,
            stderr: text(stderr, "stderr")?,
            artifact: artifact.clone(),
        })
    }
}

/// Write `request` as one frame.
///
/// # Errors
/// The underlying write failure.
pub(crate) fn write_request(w: &mut impl Write, request: &Request) -> std::io::Result<()> {
    write_frame(w, &request.encode())
}

/// Read one request frame.
///
/// # Errors
/// A read failure, or a message naming the malformed field.
pub(crate) fn read_request(r: &mut impl Read) -> Result<Request, String> {
    Request::decode(&read_frame(r)?)
}

/// Write `response` as one frame.
///
/// # Errors
/// The underlying write failure.
pub(crate) fn write_response(w: &mut impl Write, response: &Response) -> std::io::Result<()> {
    write_frame(w, &response.encode())
}

/// Read one response frame.
///
/// # Errors
/// A read failure, or a message naming the malformed field.
pub(crate) fn read_response(r: &mut impl Read) -> Result<Response, String> {
    Response::decode(&read_frame(r)?)
}

/// Append one length-prefixed field.
fn push(out: &mut Vec<u8>, bytes: &[u8]) {
    // A field longer than `u32::MAX` cannot arise: the only unbounded field is an
    // emitted object, and `MAX_FRAME` caps the whole frame two orders below that.
    let len = u32::try_from(bytes.len()).unwrap_or(u32::MAX);
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(&bytes[..len as usize]);
}

/// The wire bytes for an on/off flag: its word, or empty.
fn flag(set: bool, word: &'static str) -> &'static [u8] {
    if set { word.as_bytes() } else { b"" }
}

/// Split a payload into its fields, or say where the framing broke.
fn split(payload: &[u8]) -> Result<Vec<Vec<u8>>, String> {
    let mut fields = Vec::new();
    let mut at = 0usize;
    while at < payload.len() {
        let Some(header) = payload.get(at..at + 4) else {
            return Err(format!(
                "a field length ran off the end of the payload at byte {at}"
            ));
        };
        let len = u32::from_le_bytes([header[0], header[1], header[2], header[3]]) as usize;
        at += 4;
        let Some(body) = payload.get(at..at + len) else {
            return Err(format!(
                "a field of {len} bytes at byte {at} ran off the end of a {}-byte payload",
                payload.len()
            ));
        };
        fields.push(body.to_vec());
        at += len;
    }
    Ok(fields)
}

/// A field as UTF-8, naming itself when it is not.
fn text(field: &[u8], name: &str) -> Result<String, String> {
    String::from_utf8(field.to_vec()).map_err(|_| format!("the `{name}` field is not UTF-8"))
}

/// A field as a path — raw OS bytes, never a lossy `String` round-trip.
fn path(field: &[u8]) -> PathBuf {
    PathBuf::from(std::ffi::OsString::from_vec(field.to_vec()))
}

/// Write one length-prefixed frame and flush it: the peer is blocked on this
/// exact frame, so a buffered tail is a deadlock, not a delay.
fn write_frame(w: &mut impl Write, payload: &[u8]) -> std::io::Result<()> {
    let len = u32::try_from(payload.len()).map_err(|_| {
        std::io::Error::new(std::io::ErrorKind::InvalidInput, "frame exceeds u32 bytes")
    })?;
    w.write_all(&len.to_le_bytes())?;
    w.write_all(payload)?;
    w.flush()
}

/// Read one length-prefixed frame.
fn read_frame(r: &mut impl Read) -> Result<Vec<u8>, String> {
    let mut header = [0u8; 4];
    r.read_exact(&mut header)
        .map_err(|e| format!("could not read a frame header: {e}"))?;
    let len = u32::from_le_bytes(header) as usize;
    if len > MAX_FRAME {
        return Err(format!(
            "a frame declared {len} bytes, over the {MAX_FRAME}-byte limit"
        ));
    }
    let mut payload = vec![0u8; len];
    r.read_exact(&mut payload)
        .map_err(|e| format!("could not read a {len}-byte frame: {e}"))?;
    Ok(payload)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A request with every field distinct, so a round-trip that crosses two
    /// fields over cannot pass.
    fn request() -> Request {
        Request {
            identity: "0123456789abcdef".to_owned(),
            kind: Kind::Object,
            app: PathBuf::from("/apps/counter"),
            stdlib: PathBuf::from("/lib/stdlib"),
            traps: true,
            opt: "speed".to_owned(),
            bold: false,
            cwd: PathBuf::from("/home/user"),
        }
    }

    /// Every request field survives the wire unchanged.
    #[test]
    fn a_request_round_trips() {
        let mut buf = Vec::new();
        write_request(&mut buf, &request()).expect("write a request");
        let back = read_request(&mut buf.as_slice()).expect("read it back");
        assert_eq!(back, request(), "a request must cross the wire unchanged");
    }

    /// Both flags are positional and independent — a round-trip must not let
    /// `traps` and `bold` swap places (the failure a positional format invites).
    #[test]
    fn the_two_flags_do_not_swap() {
        let mut only_bold = request();
        only_bold.traps = false;
        only_bold.bold = true;
        let mut buf = Vec::new();
        write_request(&mut buf, &only_bold).expect("write");
        let back = read_request(&mut buf.as_slice()).expect("read");
        assert!(!back.traps, "`traps` was off and must stay off");
        assert!(back.bold, "`bold` was on and must stay on");
    }

    /// A response carries its artifact byte-for-byte — including the interior
    /// NULs and the non-UTF-8 bytes an object file is made of.
    #[test]
    fn a_response_artifact_survives_arbitrary_bytes() {
        let artifact: Vec<u8> = (0..=255u8).cycle().take(5000).collect();
        let sent = Response {
            code: -7,
            stdout: "out".to_owned(),
            stderr: String::new(),
            artifact: artifact.clone(),
        };
        let mut buf = Vec::new();
        write_response(&mut buf, &sent).expect("write a response");
        let back = read_response(&mut buf.as_slice()).expect("read it back");
        assert_eq!(back.artifact, artifact, "an object must not be transcoded");
        assert_eq!(back.code, -7, "a negative exit code survives");
    }

    /// Two frames written back-to-back are read back-to-back: the length prefix,
    /// not the connection close, is what delimits a message.
    #[test]
    fn frames_are_self_delimiting() {
        let mut buf = Vec::new();
        write_response(
            &mut buf,
            &Response::text(0, "first".to_owned(), String::new()),
        )
        .expect("write");
        write_response(
            &mut buf,
            &Response::text(9, "second".to_owned(), String::new()),
        )
        .expect("write");
        let mut read = buf.as_slice();
        assert_eq!(read_response(&mut read).expect("first").stdout, "first");
        assert_eq!(read_response(&mut read).expect("second").stdout, "second");
    }

    /// A frame that is not this protocol is refused by name, never misread as a
    /// short request.
    #[test]
    fn a_foreign_frame_is_refused() {
        let mut payload = Vec::new();
        for field in ["GET / HTTP/1.1", "", "", "", "", "", "", "", ""] {
            push(&mut payload, field.as_bytes());
        }
        let mut buf = Vec::new();
        write_frame(&mut buf, &payload).expect("write");
        let err = read_request(&mut buf.as_slice()).expect_err("a foreign frame is refused");
        assert!(err.contains(MAGIC), "the refusal names the protocol: {err}");
    }

    /// A truncated payload is a named framing error, not a panic and not a
    /// silently short field list.
    #[test]
    fn a_truncated_field_is_a_named_error() {
        let mut payload = Vec::new();
        push(&mut payload, b"0123456789abcdef");
        payload.extend_from_slice(&99u32.to_le_bytes()); // claims 99 bytes, sends 0
        let err = split(&payload).expect_err("a truncated field is refused");
        assert!(err.contains("99"), "the error names the bad length: {err}");
    }

    /// A length prefix beyond the frame limit is refused before anything is
    /// allocated for it.
    #[test]
    fn an_oversized_frame_is_refused_before_allocating() {
        let mut buf = Vec::new();
        buf.extend_from_slice(&u32::MAX.to_le_bytes());
        let err = read_frame(&mut buf.as_slice()).expect_err("an oversized frame is refused");
        assert!(
            err.contains(&MAX_FRAME.to_string()),
            "the refusal names the limit: {err}"
        );
    }
}
