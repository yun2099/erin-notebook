use serde_json::Value;
use sha2::{Digest, Sha256};

const NAME: &str = "erin-notebook.exe";
const CHECK: &str = "erin-notebook.exe.sha256";
const MAX_EXE: u64 = 128 * 1024 * 1024;
const UNAVAILABLE: &str = "업데이트 파일을 확인할 수 없습니다. 릴리스에서 직접 내려받으세요.";
const CORRUPT: &str = "파일의 SHA-256 검증에 실패했습니다. 기존 실행 파일을 유지합니다.";
const DOWNLOAD: &str = "https://github.com/yun2099/erin-notebook/releases/download";

fn version(text: &str) -> Option<[u64; 3]> {
    let mut parts = text.split('.');
    let mut number = [0; 3];
    for part in &mut number {
        let value = parts.next()?;
        if (value.starts_with('0') && value.len() > 1) || !value.bytes().all(|c| c.is_ascii_digit())
        {
            return None;
        }
        *part = value.parse().ok()?;
    }
    parts.next().is_none().then_some(number)
}

struct Asset {
    size: u64,
    digest: Option<String>,
}
pub(super) struct Candidate {
    pub tag: String,
    exe: Asset,
    checksum: Asset,
}

fn candidate(v: &Value, current: &str) -> Result<Option<Candidate>, String> {
    if v["draft"] != false || v["prerelease"] != false {
        return Ok(None);
    }
    let tag = v["tag_name"].as_str().ok_or(UNAVAILABLE)?;
    let Some(next) = tag.strip_prefix('v').and_then(version) else {
        return Ok(None);
    };
    if next <= version(current).ok_or(UNAVAILABLE)? {
        return Ok(None);
    }
    let assets = v["assets"].as_array().ok_or(UNAVAILABLE)?;
    let asset = |name: &str, limit: u64| -> Result<Asset, String> {
        let mut matches = assets.iter().filter(|a| a["name"] == name);
        let item = matches.next().ok_or(UNAVAILABLE)?;
        if matches.next().is_some()
            || item["state"] != "uploaded"
            || item["browser_download_url"] != format!("{DOWNLOAD}/{tag}/{name}")
        {
            return Err(UNAVAILABLE.into());
        }
        let size = item["size"]
            .as_u64()
            .filter(|s| (1..=limit).contains(s))
            .ok_or(UNAVAILABLE)?;
        let digest = if item["digest"].is_null() {
            None
        } else {
            Some(
                item["digest"]
                    .as_str()
                    .and_then(|s| s.strip_prefix("sha256:"))
                    .filter(|s| valid_hash(s))
                    .ok_or(UNAVAILABLE)?
                    .to_ascii_lowercase(),
            )
        };
        Ok(Asset { size, digest })
    };
    Ok(Some(Candidate {
        tag: tag.into(),
        exe: asset(NAME, MAX_EXE)?,
        checksum: asset(CHECK, 512)?,
    }))
}

fn valid_hash(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit())
}
fn verify(asset: &Asset, bytes: &[u8]) -> Result<String, String> {
    let digest = format!("{:x}", Sha256::digest(bytes));
    if bytes.len() as u64 != asset.size || asset.digest.as_ref().is_some_and(|d| *d != digest) {
        return Err(CORRUPT.into());
    }
    Ok(digest)
}
fn expected_hash(asset: &Asset, bytes: &[u8]) -> Result<String, String> {
    verify(asset, bytes)?;
    let text = std::str::from_utf8(bytes).map_err(|_| CORRUPT)?;
    let mut parts = text.split_ascii_whitespace();
    let digest = parts.next().filter(|s| valid_hash(s)).ok_or(CORRUPT)?;
    if !matches!(parts.next(), Some(NAME) | Some("*erin-notebook.exe")) || parts.next().is_some() {
        return Err(CORRUPT.into());
    }
    Ok(digest.to_ascii_lowercase())
}
fn allowed(url: &reqwest::Url) -> bool {
    url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && matches!(
            url.host_str(),
            Some(
                "api.github.com"
                    | "github.com"
                    | "release-assets.githubusercontent.com"
                    | "objects.githubusercontent.com"
                    | "github-releases.githubusercontent.com"
            )
        )
}

#[cfg(windows)]
async fn fetch(url: &str, limit: u64, seconds: u64) -> Result<Vec<u8>, String> {
    use reqwest::redirect::Policy;
    use std::time::Duration;
    let url = reqwest::Url::parse(url).map_err(|_| UNAVAILABLE)?;
    if !allowed(&url) {
        return Err(UNAVAILABLE.into());
    }
    let client = reqwest::Client::builder()
        .user_agent(concat!("erin-notebook/", env!("CARGO_PKG_VERSION")))
        .https_only(true)
        .redirect(Policy::custom(|attempt| {
            if attempt.previous().len() < 5 && allowed(attempt.url()) {
                attempt.follow()
            } else {
                attempt.stop()
            }
        }))
        .connect_timeout(Duration::from_secs(4))
        .timeout(Duration::from_secs(seconds))
        .build()
        .map_err(|_| UNAVAILABLE)?;
    let mut response = client.get(url).send().await.map_err(|_| UNAVAILABLE)?;
    if response.status() != reqwest::StatusCode::OK
        || response.content_length().is_some_and(|n| n > limit)
    {
        return Err(UNAVAILABLE.into());
    }
    let mut data = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| UNAVAILABLE)? {
        if (data.len() + chunk.len()) as u64 > limit {
            return Err(UNAVAILABLE.into());
        }
        data.extend_from_slice(&chunk);
    }
    Ok(data)
}

#[cfg(windows)]
pub(super) async fn latest() -> Result<Option<Candidate>, String> {
    // A workflow_dispatch build may also exist, but only stable vX.Y.Z tags
    // are eligible. Do not install test builds, prereleases or downgrades.
    const API: &str = "https://api.github.com/repos/yun2099/erin-notebook/releases";
    let data = fetch(&format!("{API}/latest"), 1_048_576, 8).await?;
    let item: Value = serde_json::from_slice(&data).map_err(|_| UNAVAILABLE)?;
    if item["tag_name"]
        .as_str()
        .is_some_and(|t| t.starts_with("build-"))
    {
        let data = fetch(&format!("{API}?per_page=20"), 4_194_304, 8).await?;
        let items: Vec<Value> = serde_json::from_slice(&data).map_err(|_| UNAVAILABLE)?;
        for row in items {
            if let Some(next) = candidate(&row, super::CURRENT)? {
                return Ok(Some(next));
            }
        }
        return Ok(None);
    }
    candidate(&item, super::CURRENT)
}

#[cfg(windows)]
impl Candidate {
    pub async fn download(&self) -> Result<(Vec<u8>, String), String> {
        let root = format!("{DOWNLOAD}/{}", self.tag);
        let text = fetch(&format!("{root}/{CHECK}"), self.checksum.size, 20).await?;
        let expected = expected_hash(&self.checksum, &text)?;
        let data = fetch(&format!("{root}/{NAME}"), self.exe.size, 120).await?;
        if verify(&self.exe, &data)? != expected {
            return Err(CORRUPT.into());
        }
        Ok((data, expected))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn metadata(tag: &str) -> Value {
        let asset = |name: &str, size: u64| {
            json!({"name":name,"state":"uploaded","size":size,
            "browser_download_url":format!("{DOWNLOAD}/{tag}/{name}")})
        };
        json!({"tag_name":tag,"prerelease":false,"draft":false,"assets":[asset(NAME,100),asset(CHECK,84)]})
    }
    #[test]
    fn stable_tag_and_exact_assets_only() {
        for tag in [
            "v0.4.0",
            "v0.3.99",
            "v0.5.0-rc",
            "v1.0.0/../../",
            "build-22",
            "v03.2.1",
            "1.2",
        ] {
            assert!(candidate(&metadata(tag), "0.4.0").unwrap().is_none());
        }
        let mut data = metadata("v0.10.0");
        let release = candidate(&data, "0.9.9").unwrap().unwrap();
        assert_eq!(release.tag, "v0.10.0");
        assert_eq!(release.exe.size, 100);
        assert_eq!(release.checksum.size, 84);
        data["prerelease"] = json!(true);
        assert!(candidate(&data, "0.1.0").unwrap().is_none());
        data["prerelease"] = json!(false);
        data["assets"][0]["browser_download_url"] = json!("https://github.com/other/app");
        assert!(candidate(&data, "0.1.0").is_err());
        data["assets"] = json!([]);
        assert!(candidate(&data, "0.1.0").is_err());
    }
    #[test]
    fn checksum_file_is_bound_to_one_filename_and_release_digest() {
        let bytes = b"portable program";
        let digest = format!("{:x}", Sha256::digest(bytes));
        let check = format!("{digest}  {NAME}\r\n");
        let mut asset = Asset {
            size: check.len() as u64,
            digest: None,
        };
        assert_eq!(expected_hash(&asset, check.as_bytes()).unwrap(), digest);
        for bad in [
            check.replace("erin", "test"),
            format!("{check}{check}"),
            "bad".to_string(),
        ] {
            asset.size = bad.len() as u64;
            assert!(expected_hash(&asset, bad.as_bytes()).is_err());
        }
        asset = Asset {
            size: bytes.len() as u64,
            digest: Some(digest.clone()),
        };
        assert_eq!(verify(&asset, bytes).unwrap(), digest);
        assert!(verify(&asset, b"portable prograM").is_err());
        assert!(verify(&asset, b"portable").is_err());
    }
    #[test]
    fn restrict_redirects() {
        let valid = |url: &str| allowed(&reqwest::Url::parse(url).unwrap());
        assert!(valid("https://release-assets.githubusercontent.com/data"));
        for bad in [
            "http://github.com",
            "https://github.com.user.invalid",
            "https://user@github.com",
            "https://github.com:8090",
        ] {
            assert!(!valid(bad));
        }
    }
}
