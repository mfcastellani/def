use std::path::PathBuf;

use lsp_types::Uri;

/// Best-effort `file://` URI -> filesystem path conversion.
///
/// `lsp_types::Uri` is backed by `fluent_uri::Uri<String>`, not `url::Url`,
/// so there's no built-in `to_file_path()`. VS Code percent-encodes
/// characters like spaces in `file://` URIs, so this decodes them by hand
/// rather than assuming `uri.path().as_str()` is already a valid path.
pub fn to_path(uri: &Uri) -> Option<PathBuf> {
    if uri.scheme().map(|s| s.as_str()) != Some("file") {
        return None;
    }
    Some(PathBuf::from(percent_decode(uri.path().as_str())))
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(byte) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(byte);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    #[test]
    fn decodes_plain_path() {
        let uri = Uri::from_str("file:///home/marcelo/workflow.def").unwrap();
        assert_eq!(to_path(&uri), Some(PathBuf::from("/home/marcelo/workflow.def")));
    }

    #[test]
    fn decodes_percent_encoded_space() {
        let uri = Uri::from_str("file:///home/marcelo/my%20project/workflow.def").unwrap();
        assert_eq!(
            to_path(&uri),
            Some(PathBuf::from("/home/marcelo/my project/workflow.def"))
        );
    }

    #[test]
    fn rejects_non_file_scheme() {
        let uri = Uri::from_str("untitled:Untitled-1").unwrap();
        assert_eq!(to_path(&uri), None);
    }
}
