//! How `init`'s answer crosses from the init process to the compiler.
//!
//! The init program is the project closure entered at a **reporter**: one fn
//! the build appends, in memory only, to the page that declares `init`. It
//! calls `init`, then writes a marker line and one `name=value` line per field
//! of the returned record to standard output, in declaration order, as decimal
//! integers. [`parse`] reads them back after the process exits 0.
//!
//! Exact by construction. The reporter writes after `init` returns, so the
//! LAST marker in the output is the reporter's, whatever `init` printed
//! before it, and everything before that marker is `init`'s own output. Every
//! field is one of the [`Scalar`]s, so every value is one integer.

/// The reporter fn's name. The build refuses a page that already declares it.
pub(super) const REPORTER: &str = "ckc_init_report";

/// The line the reporter writes before the fields.
const MARK: &str = "ckc: init answered";

/// A fence field's written type, as far as the bootstrap carries one across
/// the process boundary. Anything else is refused by name, never guessed at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Scalar {
    Int,
    Size,
    U8,
    U16,
    U32,
    U64,
    Bool,
}

/// The written spellings [`Scalar::from_written`] accepts, for the refusal.
pub(super) const ACCEPTED: &str = "`Int`, `Size`, `u8`, `u16`, `u32`, `u64` or `Bool`";

impl Scalar {
    /// The scalar a field's type is written as, or `None` for any other type.
    pub(super) fn from_written(written: &str) -> Option<Self> {
        Some(match written {
            "Int" => Self::Int,
            "Size" => Self::Size,
            "u8" => Self::U8,
            "u16" => Self::U16,
            "u32" => Self::U32,
            "u64" => Self::U64,
            "Bool" => Self::Bool,
            _ => return None,
        })
    }

    /// The reported integer as CkLang source for a field of this type, or
    /// `None` when it cannot be one (a `u8` of 300, a `Bool` of 2).
    ///
    /// `Size` and `u64` are narrowed to `Int` to be written. A value above
    /// `i64::MAX` either arrives negative, and is read back as its unsigned
    /// bits, or the narrowing refuses it and `init` exits nonzero. Not
    /// measured: no literal above `i64::MAX` lexes, so no cell can build one.
    fn render(self, n: i64) -> Option<String> {
        let unsigned = |max: u64| u64::try_from(n).ok().filter(|&v| v <= max);
        match self {
            Self::Int => Some(n.to_string()),
            Self::Size | Self::U64 => Some(u64::from_ne_bytes(n.to_ne_bytes()).to_string()),
            Self::U8 => unsigned(u8::MAX.into()).map(|v| v.to_string()),
            Self::U16 => unsigned(u16::MAX.into()).map(|v| v.to_string()),
            Self::U32 => unsigned(u32::MAX.into()).map(|v| v.to_string()),
            Self::Bool => match n {
                0 => Some("false".to_owned()),
                1 => Some("true".to_owned()),
                _ => None,
            },
        }
    }
}

/// One field of the record `init` answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Field {
    pub(super) name: String,
    pub(super) scalar: Scalar,
}

/// The reporter's source, appended to the page that declares `init`. It
/// writes no effect row: a row names only direct effects (E0509), and what
/// `init` incurs is `init`'s.
pub(super) fn reporter(init: &str, fields: &[Field]) -> String {
    let mut lines = vec![
        String::new(),
        String::new(),
        "// Appended in memory by the build to run `init` (docs/12-init.md);".to_owned(),
        "// never written to disk.".to_owned(),
        format!("fn {REPORTER}() -> Int {{"),
        format!("  let ckc_answer = {init}();"),
        "  let ckc_base = Floor::mmap(32::usize);".to_owned(),
        "  let ckc_scratch = Region { offset: ckc_base, size: 32::usize };".to_owned(),
        "  Stdio::newline(1::i64);".to_owned(),
        format!("  Stdio::line(\"{MARK}\"::String);"),
    ];
    for (i, field) in fields.iter().enumerate() {
        let name = &field.name;
        let value = match field.scalar {
            Scalar::Int => format!("ckc_answer.{name}"),
            Scalar::Bool => {
                lines.push(format!(
                    "  let ckc_{i}: Int = match ckc_answer.{name} {{ true -> 1  false -> 0 }};"
                ));
                format!("ckc_{i}")
            }
            _ => format!("(ckc_answer.{name})::Int"),
        };
        lines.push(format!("  Stdio::out(\"{name}=\"::String);"));
        lines.push(format!("  Stdio::write_int(1::i64, ckc_scratch, {value});"));
        lines.push("  Stdio::newline(1::i64);".to_owned());
    }
    lines.push("  Floor::munmap(ckc_base, 32::usize);".to_owned());
    lines.push("  0".to_owned());
    lines.push("}\n".to_owned());
    lines.join("\n")
}

/// What the init process printed, split: its own output, and the field values
/// the reporter wrote after it, rendered as CkLang source in field order.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Answer {
    pub(super) own_output: Vec<u8>,
    pub(super) values: Vec<String>,
}

/// Read the reporter's lines off the end of `stdout`.
///
/// # Errors
/// A message when the marker is missing or a line is not exactly the next
/// field's `name=value` with a value its type can hold. After an exit 0 that
/// is a defect in the reporter, not in the project, and it is never papered
/// over with a guess.
pub(super) fn parse(stdout: &[u8], fields: &[Field]) -> Result<Answer, String> {
    let mark = format!("\n{MARK}\n");
    let at = find_last(stdout, mark.as_bytes())
        .ok_or_else(|| format!("the init program exited 0 without writing `{MARK}`"))?;
    let tail = std::str::from_utf8(&stdout[at + mark.len()..])
        .map_err(|_| "the init program's answer is not UTF-8".to_owned())?;
    let lines: Vec<&str> = tail
        .strip_suffix('\n')
        .unwrap_or(tail)
        .split('\n')
        .collect();
    let lines = if tail.is_empty() { Vec::new() } else { lines };
    if lines.len() != fields.len() {
        return Err(format!(
            "the init program answered {} line(s) for a record of {} field(s)",
            lines.len(),
            fields.len()
        ));
    }
    let mut values = Vec::new();
    for (line, field) in lines.iter().zip(fields) {
        let value = line
            .strip_prefix(&format!("{}=", field.name))
            .and_then(|v| v.parse::<i64>().ok())
            .and_then(|n| field.scalar.render(n))
            .ok_or_else(|| {
                format!(
                    "the init program answered `{line}` where `{}` was due",
                    field.name
                )
            })?;
        values.push(value);
    }
    Ok(Answer {
        own_output: stdout[..at].to_vec(),
        values,
    })
}

/// The byte offset of the last occurrence of `needle` in `hay`.
fn find_last(hay: &[u8], needle: &[u8]) -> Option<usize> {
    (0..=hay.len().checked_sub(needle.len())?)
        .rev()
        .find(|&i| &hay[i..i + needle.len()] == needle)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(name: &str, scalar: Scalar) -> Field {
        Field {
            name: name.to_owned(),
            scalar,
        }
    }

    #[test]
    fn the_last_marker_is_the_reporters() {
        let fields = [field("myfile", Scalar::Size)];
        let out = b"init says\nckc: init answered\nfake\n\nckc: init answered\nmyfile=68\n";
        let answer = parse(out, &fields).expect("parses");
        assert_eq!(answer.values, ["68"]);
        assert_eq!(answer.own_output, b"init says\nckc: init answered\nfake\n");
    }

    #[test]
    fn every_scalar_renders_as_its_own_source() {
        let fields = [
            field("a", Scalar::Int),
            field("b", Scalar::Bool),
            field("c", Scalar::U64),
            field("d", Scalar::U8),
        ];
        let out = b"\nckc: init answered\na=-5\nb=1\nc=-1\nd=255\n";
        let answer = parse(out, &fields).expect("parses");
        assert_eq!(answer.values, ["-5", "true", "18446744073709551615", "255"]);
    }

    #[test]
    fn a_value_its_type_cannot_hold_is_refused() {
        let fields = [field("d", Scalar::U8)];
        assert!(parse(b"\nckc: init answered\nd=256\n", &fields).is_err());
        let fields = [field("b", Scalar::Bool)];
        assert!(parse(b"\nckc: init answered\nb=2\n", &fields).is_err());
    }

    #[test]
    fn a_missing_or_extra_line_is_refused() {
        let fields = [field("a", Scalar::Int), field("b", Scalar::Int)];
        assert!(parse(b"\nckc: init answered\na=1\n", &fields).is_err());
        assert!(parse(b"\nckc: init answered\na=1\nb=2\nc=3\n", &fields).is_err());
        assert!(parse(b"a=1\nb=2\n", &fields).is_err());
    }

    #[test]
    fn the_reporter_calls_init_and_writes_one_line_per_field() {
        let text = reporter(
            "measure",
            &[field("myfile", Scalar::Size), field("ok", Scalar::Bool)],
        );
        assert!(text.contains("fn ckc_init_report() -> Int {"));
        assert!(text.contains("let ckc_answer = measure();"));
        assert!(text.contains("(ckc_answer.myfile)::Int"));
        assert!(text.contains("match ckc_answer.ok { true -> 1  false -> 0 }"));
    }
}
