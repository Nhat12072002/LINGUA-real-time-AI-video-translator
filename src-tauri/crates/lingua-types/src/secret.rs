use std::fmt;
use zeroize::Zeroizing;

/// An API key. It cannot be printed, and its memory is wiped when it is dropped.
#[derive(Clone)]
pub struct Secret(Zeroizing<String>);

impl Secret {
    pub fn new(value: impl Into<String>) -> Self {
        let raw = Zeroizing::new(value.into());
        // Keys are often pasted with a line break at the end.
        Self(Zeroizing::new(raw.trim().to_owned()))
    }

    pub fn expose(&self) -> &str {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(<redacted>)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_trimmed_and_never_printed() {
        let s = Secret::new(" sk-abc\n");
        assert_eq!(s.expose(), "sk-abc");
        assert!(!format!("{s:?}").contains("abc"));
    }
}
