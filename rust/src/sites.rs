//! Site recognition for the URL bar and preview.
//!
//! The download engine (yt-dlp) is already site-agnostic: it picks an extractor from the URL.
//! This module only classifies URLs for display and is the place to add per-site UI tweaks later
//! (for example extra options or icons for Facebook, X/Twitter or Instagram).

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Site {
    YouTube,
    Facebook,
    X,
    Instagram,
    Web,
}

impl Site {
    /// Lowercase host name of a URL, without a leading `www.` and without a port.
    pub fn host(url: &str) -> String {
        let url = url.trim();
        let without_scheme = url
            .split_once("://")
            .map(|(_, rest)| rest)
            .unwrap_or(url);
        let authority = without_scheme
            .split(['/', '?', '#'])
            .next()
            .unwrap_or("");
        let host = authority
            .rsplit_once('@')
            .map(|(_, host)| host)
            .unwrap_or(authority);
        let host = host.split_once(':').map(|(host, _)| host).unwrap_or(host);
        host.trim_end_matches('.').to_ascii_lowercase()
    }

    pub fn detect(url: &str) -> Self {
        let host = Self::host(url);
        let host = host.strip_prefix("www.").unwrap_or(&host);
        if host == "youtu.be"
            || host == "youtube.com"
            || host.ends_with(".youtube.com")
            || host == "youtube-nocookie.com"
            || host.ends_with(".youtube-nocookie.com")
        {
            Self::YouTube
        } else if host == "facebook.com"
            || host.ends_with(".facebook.com")
            || host == "fb.watch"
            || host == "fb.com"
        {
            Self::Facebook
        } else if host == "x.com"
            || host.ends_with(".x.com")
            || host == "twitter.com"
            || host.ends_with(".twitter.com")
        {
            Self::X
        } else if host == "instagram.com"
            || host.ends_with(".instagram.com")
            || host == "instagr.am"
        {
            Self::Instagram
        } else {
            Self::Web
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::YouTube => "YouTube",
            Self::Facebook => "Facebook",
            Self::X => "X (Twitter)",
            Self::Instagram => "Instagram",
            Self::Web => "Web",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Site;

    #[test]
    fn detects_the_planned_sites_without_requiring_a_scheme() {
        assert_eq!(Site::detect("https://www.youtube.com/watch?v=abc"), Site::YouTube);
        assert_eq!(Site::detect("https://youtu.be/abc"), Site::YouTube);
        assert_eq!(Site::detect("https://music.youtube.com/watch?v=abc"), Site::YouTube);
        assert_eq!(Site::detect("youtube.com/watch?v=abc"), Site::YouTube);
        assert_eq!(Site::detect("https://www.facebook.com/watch?v=123"), Site::Facebook);
        assert_eq!(Site::detect("https://fb.watch/abc/"), Site::Facebook);
        assert_eq!(Site::detect("https://x.com/user/status/123"), Site::X);
        assert_eq!(Site::detect("https://mobile.twitter.com/user/status/123"), Site::X);
        assert_eq!(Site::detect("https://www.instagram.com/reel/abc/"), Site::Instagram);
        assert_eq!(Site::detect("https://vimeo.com/123"), Site::Web);
        assert_eq!(Site::detect(""), Site::Web);
    }

    #[test]
    fn extracts_hosts_with_ports_and_credentials() {
        assert_eq!(Site::host("  https://user@www.Example.com:8443/path?q=1  "), "www.example.com");
        assert_eq!(Site::detect("https://user@www.Example.com:8443/path"), Site::Web);
    }
}
