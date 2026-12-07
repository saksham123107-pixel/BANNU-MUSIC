//! JSON building helpers used when a response needs to be assembled from
//! several pre-rendered fragments without allocating intermediate structs.

/// Join already-encoded JSON values with commas.
pub fn join(values: &[String]) -> String {
    values.join(",")
}

/// Build an object from pre-encoded key/value pairs.
pub fn object(pairs: &[(&str, String)]) -> String {
    let body: Vec<String> = pairs
        .iter()
        .map(|(k, v)| format!("\"{}\":{}", crate::util::json_escape(k), v))
        .collect();
    format!("{{{}}}", body.join(","))
}

/// Convenience: a JSON string literal.
pub fn string(s: &str) -> String {
    format!("\"{}\"", crate::util::json_escape(s))
}

/// Convenience: a JSON string array.
pub fn string_array<S: AsRef<str>>(items: &[S]) -> String {
    let body: Vec<String> = items.iter().map(|s| string(s.as_ref())).collect();
    format!("[{}]", body.join(","))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn builds() {
        assert_eq!(string_array(&["a", "b"]), r#"["a","b"]"#);
        assert_eq!(object(&[("n", "1".into())]), r#"{"n":1}"#);
        assert_eq!(string("a\"b"), r#""a\"b""#);
    }
}
