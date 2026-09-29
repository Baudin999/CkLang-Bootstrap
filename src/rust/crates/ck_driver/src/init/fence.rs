//! The fence in `project.ck`: one comment line, [`MARKER`], and below it the
//! one const the build owns.
//!
//! Everything above the marker is the author's and the build never touches
//! it. Everything below is the build's: exactly one `const measured` of the
//! record `init` answers, in the record syntax it is declared in. The build
//! refuses a region holding anything else rather than overwrite it, and writes
//! the file only when the text it would write differs from the file's.

/// The fence marker, the one place it is spelled. A line of `project.ck` is
/// the marker when it is exactly this text, trailing whitespace aside.
pub const MARKER: &str = "// ═══ written by the build: do not edit below this fence ═══";

/// The name of the const the build writes below the fence. The program reads
/// it as `Project::measured`, as chapters 12 and 17 of the book spell it.
pub(super) const CONST_NAME: &str = "measured";

/// The const below the fence: `record` literal with `fields` in order.
pub(super) fn render(record: &str, fields: &[(String, String)]) -> String {
    let mut lines = vec![format!("const {CONST_NAME}: {record} = {record} {{")];
    lines.extend(
        fields
            .iter()
            .map(|(name, value)| format!("  {name}: {value},")),
    );
    lines.push("};\n".to_owned());
    lines.join("\n")
}

/// `text` with the region below its marker replaced by `rendered`, or `None`
/// when that is the text already there.
///
/// # Errors
/// A message when the file has no marker or more than one, or when the region
/// below it holds anything but one `const measured` the build could have
/// written. The message names the line.
pub(super) fn rewrite(text: &str, rendered: &str) -> Result<Option<String>, String> {
    let mut markers = Vec::new();
    let mut offset = 0;
    for (index, line) in text.split_inclusive('\n').enumerate() {
        offset += line.len();
        if line.trim_end() == MARKER {
            markers.push((index + 1, offset));
        }
    }
    let (line, end) = match markers.as_slice() {
        [one] => *one,
        [] => {
            return Err(format!(
                "`project.ck` names `init` but has no fence. Add this line where the \
                 build may write, at the end of the file:\n\n{MARKER}\n\nEverything above \
                 it stays yours; below it the build writes `const {CONST_NAME}`"
            ));
        }
        [_, (second, _), ..] => {
            return Err(format!(
                "`project.ck` has a second fence marker at line {second}; the fence is one line"
            ));
        }
    };
    let region = &text[end..];
    if let Some(stray) = foreign_line(region) {
        return Err(format!(
            "below the fence (line {line}) `project.ck` holds `{}` at line {}; the region \
             below the marker is the build's and holds one `const {CONST_NAME}`. Move \
             anything else above the marker",
            stray.1,
            line + stray.0
        ));
    }
    let mut out = text[..end].to_owned();
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out.push('\n');
    out.push_str(rendered);
    Ok((out != text).then_some(out))
}

/// The first line of `region` that the build could not have written, as its
/// 1-based offset below the marker and its text. `None` for an empty region
/// or one holding a single const in [`render`]'s shape.
fn foreign_line(region: &str) -> Option<(usize, &str)> {
    let lines: Vec<(usize, &str)> = region
        .lines()
        .enumerate()
        .map(|(i, l)| (i + 1, l.trim()))
        .filter(|(_, l)| !l.is_empty())
        .collect();
    let (&first, rest) = lines.split_first()?;
    let head = format!("const {CONST_NAME}:");
    let opens = first.1.starts_with(&head) && first.1.ends_with('{') && first.1.contains('=');
    if !opens {
        return Some(first);
    }
    let Some((&last, fields)) = rest.split_last() else {
        return Some(first);
    };
    if let Some(bad) = fields.iter().find(|(_, l)| !is_field(l)) {
        return Some(*bad);
    }
    (last.1 != "};").then_some(last)
}

/// `name: value,` with an identifier and a literal the build writes.
fn is_field(line: &str) -> bool {
    let Some((name, value)) = line.split_once(':') else {
        return false;
    };
    let Some(value) = value.trim().strip_suffix(',') else {
        return false;
    };
    let ident = !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_');
    let digits = value.strip_prefix('-').unwrap_or(value);
    let literal = matches!(value, "true" | "false")
        || (!digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()));
    ident && literal
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fenced(below: &str) -> String {
        format!("mod Project\n\nrecord Sizes {{\n  myfile: Size,\n}}\n\n{MARKER}\n{below}")
    }

    fn sizes(n: &str) -> String {
        render("Sizes", &[("myfile".to_owned(), n.to_owned())])
    }

    #[test]
    fn the_const_is_written_in_its_record_syntax() {
        assert_eq!(
            sizes("68"),
            "const measured: Sizes = Sizes {\n  myfile: 68,\n};\n"
        );
    }

    #[test]
    fn an_unchanged_answer_rewrites_nothing() {
        let text = fenced(&format!("\n{}", sizes("68")));
        assert_eq!(rewrite(&text, &sizes("68")), Ok(None));
    }

    #[test]
    fn a_new_answer_replaces_only_the_region_below_the_marker() {
        let text = fenced(&format!("\n{}", sizes("68")));
        let out = rewrite(&text, &sizes("70"))
            .expect("rewrites")
            .expect("changed");
        assert_eq!(out, fenced(&format!("\n{}", sizes("70"))));
        assert_eq!(rewrite(&out, &sizes("70")), Ok(None), "idempotent");
    }

    #[test]
    fn an_empty_region_is_filled() {
        let out = rewrite(&fenced(""), &sizes("68"))
            .expect("ok")
            .expect("changed");
        assert_eq!(out, fenced(&format!("\n{}", sizes("68"))));
    }

    #[test]
    fn a_file_with_no_marker_is_refused() {
        let err = rewrite("mod Project\n", &sizes("68")).expect_err("no fence");
        assert!(err.contains(MARKER));
    }

    #[test]
    fn a_second_marker_is_refused() {
        let text = format!("{}\n{MARKER}\n", fenced(""));
        assert!(rewrite(&text, &sizes("68")).is_err());
    }

    #[test]
    fn author_text_below_the_marker_is_refused_not_overwritten() {
        let text = fenced(&format!("\n// my note\n{}", sizes("68")));
        let err = rewrite(&text, &sizes("70")).expect_err("foreign line");
        assert!(err.contains("// my note"), "{err}");
        let text = fenced(&format!("\n{}const other: Int = 1;\n", sizes("68")));
        assert!(rewrite(&text, &sizes("70")).is_err());
    }
}
