//! Command specification (argv, never a shell string).

use serde::{Deserialize, Serialize};

use crate::DomainError;

/// Maximum total byte length of program + args.
pub const MAX_COMMAND_BYTES: usize = 4096;

/// A program plus its arguments, executed without a shell.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct CommandSpec {
    /// Program name or path (resolved by the runtime).
    pub program: String,
    /// Arguments passed verbatim.
    #[serde(default)]
    pub args: Vec<String>,
}

impl CommandSpec {
    /// Builds a command from a program and string-like args.
    pub fn new<I, S>(program: impl Into<String>, args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        Self {
            program: program.into(),
            args: args.into_iter().map(Into::into).collect(),
        }
    }

    /// Parses a command line typed by a person (`npm run dev`,
    /// `python "my server.py" --port 8000`) into program + arguments.
    ///
    /// Splits on whitespace; double or single quotes group words. There is no
    /// shell: `&&`, pipes and redirects are passed as plain arguments.
    pub fn parse_line(line: &str) -> Result<Self, DomainError> {
        let mut words: Vec<String> = Vec::new();
        let mut cur = String::new();
        let mut in_word = false;
        let mut quote: Option<char> = None;
        for c in line.trim().chars() {
            match quote {
                Some(q) if c == q => quote = None,
                Some(_) => cur.push(c),
                None if c == '"' || c == '\'' => {
                    quote = Some(c);
                    in_word = true;
                }
                None if c.is_whitespace() => {
                    if in_word {
                        words.push(std::mem::take(&mut cur));
                        in_word = false;
                    }
                }
                None => {
                    cur.push(c);
                    in_word = true;
                }
            }
        }
        if quote.is_some() {
            return Err(DomainError::validation("command", "unclosed quote"));
        }
        if in_word {
            words.push(cur);
        }
        let mut it = words.into_iter();
        let program = it
            .next()
            .ok_or_else(|| DomainError::validation("command", "type the command that starts the app"))?;
        let spec = Self::new(program, it);
        spec.validate("command")?;
        Ok(spec)
    }

    /// Validates: non-empty program, no NUL bytes, total length bounded.
    pub fn validate(&self, field: &str) -> Result<(), DomainError> {
        if self.program.trim().is_empty() {
            return Err(DomainError::validation(field, "program must not be empty"));
        }
        let total: usize = self.program.len() + self.args.iter().map(String::len).sum::<usize>();
        if total > MAX_COMMAND_BYTES {
            return Err(DomainError::validation(field, "command too long"));
        }
        if self.program.contains('\0') || self.args.iter().any(|a| a.contains('\0')) {
            return Err(DomainError::validation(field, "must not contain NUL"));
        }
        Ok(())
    }

    /// Replaces `{port}` and `{host}` placeholders in every argument.
    pub fn render(&self, port: u16, host: &str) -> Self {
        Self {
            program: self.program.clone(),
            args: self
                .args
                .iter()
                .map(|a| render_placeholders(a, port, host))
                .collect(),
        }
    }

    /// Appends extra (already rendered) arguments.
    pub fn with_args(mut self, extra: impl IntoIterator<Item = String>) -> Self {
        self.args.extend(extra);
        self
    }

    /// Human readable form for display/logging (not for execution).
    pub fn display(&self) -> String {
        std::iter::once(self.program.as_str())
            .chain(self.args.iter().map(String::as_str))
            .map(|s| {
                if s.contains(' ') {
                    format!("\"{s}\"")
                } else {
                    s.to_string()
                }
            })
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// Replaces `{port}` / `{host}` in a single string.
pub fn render_placeholders(s: &str, port: u16, host: &str) -> String {
    s.replace("{port}", &port.to_string()).replace("{host}", host)
}
