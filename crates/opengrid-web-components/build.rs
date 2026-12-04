//! Writes `grid.css` without its comments and indentation into `OUT_DIR`.
//!
//! The stylesheet's source is commented at length (a fifth of its bytes), and
//! `include_str!` would carry every comment into the wasm module (#646). The
//! element embeds the stripped copy this writes; the source stays as it is.

use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    let manifest =
        PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("cargo sets the manifest dir"));
    let out = PathBuf::from(env::var("OUT_DIR").expect("cargo sets the out dir"));
    let source = manifest.join("src/grid/grid.css");
    println!("cargo:rerun-if-changed={}", source.display());

    let css = fs::read_to_string(&source).expect("src/grid/grid.css is read");
    fs::write(out.join("grid.css"), strip(&css)).expect("the stripped grid.css is written");
}

/// The text without its `/* … */` comments, the indentation of its lines and
/// the lines that are empty then. A `/*` inside a quoted string is no comment.
fn strip(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let mut chars = css.chars().peekable();
    let mut quote: Option<char> = None;
    let mut line_start = true;
    while let Some(c) = chars.next() {
        if let Some(q) = quote {
            // The indentation is only trimmed outside strings; a string that
            // runs over a line would be changed by it, so there is none.
            assert!(c != '\n', "grid.css: a string runs over a line");
            out.push(c);
            if c == '\\' {
                out.extend(chars.next());
            } else if c == q {
                quote = None;
            }
            continue;
        }
        match c {
            '/' if chars.peek() == Some(&'*') => {
                chars.next();
                let mut closed = false;
                while let Some(d) = chars.next() {
                    if d == '*' && chars.peek() == Some(&'/') {
                        chars.next();
                        closed = true;
                        break;
                    }
                }
                assert!(closed, "grid.css: a comment is never closed");
            }
            '"' | '\'' => {
                quote = Some(c);
                line_start = false;
                out.push(c);
            }
            '\n' => {
                // A line that held only a comment or blanks leaves no line.
                if !line_start {
                    out.push('\n');
                }
                line_start = true;
            }
            ' ' | '\t' if line_start => {}
            _ => {
                line_start = false;
                out.push(c);
            }
        }
    }
    out
}
