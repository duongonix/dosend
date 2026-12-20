use url::Url;

const APP_CONFIG: &str = include_str!("../../../cloudflare.md");

#[derive(Clone)]
pub struct CloudflareConfig {
    pub signaling_url: Url,
}

impl CloudflareConfig {
    pub fn load() -> Result<Self, &'static str> {
        let signaling_url = field("signalingURL")
            .and_then(|value| Url::parse(value).ok())
            .filter(valid_signaling_url)
            .ok_or("cloudflare_signaling_url_invalid")?;
        Ok(Self { signaling_url })
    }
}

fn field(name: &str) -> Option<&'static str> {
    APP_CONFIG.lines().find_map(|line| {
        let (key, raw_value) = line.trim().split_once(':')?;
        if key.trim() != name {
            return None;
        }
        raw_value
            .trim()
            .trim_end_matches(',')
            .trim()
            .strip_prefix('"')?
            .strip_suffix('"')
    })
}

fn valid_signaling_url(url: &Url) -> bool {
    url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.query().is_none()
        && url.fragment().is_none()
        && url.path() == "/"
        && url
            .host_str()
            .is_some_and(|host| host.ends_with(".workers.dev"))
}

#[cfg(test)]
mod tests {
    use super::CloudflareConfig;

    #[test]
    fn loads_the_public_cloudflare_endpoint_without_external_credentials() {
        let config = CloudflareConfig::load().unwrap();
        assert_eq!(
            config.signaling_url.as_str(),
            "https://dosend-signaling.duongonixx.workers.dev/"
        );
    }
}
