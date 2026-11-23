/// Safe-to-expose RPC endpoint. Never return embedded credentials or API keys in JSON.
pub fn redacted(raw: &str) -> String {
    let Ok(mut url) = reqwest::Url::parse(raw) else { return "<invalid rpc url>".into(); };
    let _ = url.set_username("");
    let _ = url.set_password(None);
    url.set_query(None);
    url.set_fragment(None);
    let segments: Vec<String> = url.path_segments()
        .map(|parts| parts.map(str::to_owned).collect())
        .unwrap_or_default();
    if let Some(pos) = segments.iter().position(|part| part == "v2" || part == "v3") {
        if let Some(value) = segments.get(pos + 1) {
            if value != "demo" && value != "public" {
                let path = format!("/{}/<redacted>", segments[..=pos].join("/"));
                url.set_path(&path);
            }
        }
    }
    url.to_string().trim_end_matches('/').to_owned()
}

#[cfg(test)]
mod tests {
    use super::redacted;
    #[test]
    fn public_endpoint_is_visible() { assert_eq!(redacted("https://eth.drpc.org"), "https://eth.drpc.org"); }
    #[test]
    fn secrets_are_redacted() {
        assert!(!redacted("https://u:password@example.org/v2/mysecret?token=anothersecret").contains("mysecret"));
        assert!(!redacted("https://u:password@example.org/v2/mysecret?token=anothersecret").contains("password"));
        assert!(!redacted("https://u:password@example.org/v2/mysecret?token=anothersecret").contains("anothersecret"));
    }
}
