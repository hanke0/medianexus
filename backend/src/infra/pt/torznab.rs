//! Generic Torznab indexer (Jackett, Prowlarr, …).

use super::{PtIndexer, PtMediaKind, PtSearchQuery, PtTorrent};
use crate::error::{AppError, AppResult};
use async_trait::async_trait;

pub const SITE_PREFIX: &str = "torznab:";

const CAT_MOVIE: &str = "2000";
const CAT_TV: &str = "5000";

#[derive(Clone)]
pub struct TorznabIndexer {
    http: reqwest::Client,
    site_id: String,
    name: String,
    api_url: String,
    api_key: String,
    enabled: bool,
}

impl TorznabIndexer {
    /// `url` is the Torznab feed URL shown by Jackett/Prowlarr; `/api` is appended when missing.
    pub fn new(
        http: reqwest::Client,
        id: &str,
        name: String,
        url: &str,
        api_key: String,
        enabled: bool,
    ) -> Self {
        let name = match name.trim() {
            "" => "Torznab".to_string(),
            n => n.to_string(),
        };
        Self {
            http,
            site_id: format!("{SITE_PREFIX}{id}"),
            name,
            api_url: api_url(url),
            api_key,
            enabled,
        }
    }

    pub async fn test_connection(&self) -> AppResult<()> {
        if self.api_url.is_empty() {
            return Err(AppError::BadRequest(format!(
                "{}: Torznab URL is not configured",
                self.name
            )));
        }
        let body = self.request(&[("t", "caps")]).await?;
        let doc = roxmltree::Document::parse(&body)
            .map_err(|e| AppError::Internal(format!("{}: bad caps XML: {e}", self.name)))?;
        check_error(&doc, &self.name)
    }

    async fn request(&self, params: &[(&str, &str)]) -> AppResult<String> {
        let mut query: Vec<(&str, &str)> = params.to_vec();
        if !self.api_key.is_empty() {
            query.push(("apikey", self.api_key.as_str()));
        }
        let resp = self.http.get(&self.api_url).query(&query).send().await?;
        let status = resp.status();
        let text = resp.text().await?;
        if !status.is_success() {
            let snippet = text.chars().take(240).collect::<String>();
            return Err(AppError::Internal(format!(
                "{} returned {status}: {snippet}",
                self.name
            )));
        }
        Ok(text)
    }

    async fn search_once(
        &self,
        params: &[(&str, &str)],
        cat: Option<&str>,
        limit: &str,
    ) -> AppResult<Vec<PtTorrent>> {
        let mut query = params.to_vec();
        if let Some(cat) = cat {
            query.push(("cat", cat));
        }
        query.push(("limit", limit));
        let body = self.request(&query).await?;
        parse_results(&body, &self.site_id, &self.name)
    }
}

#[async_trait]
impl PtIndexer for TorznabIndexer {
    fn id(&self) -> &str {
        &self.site_id
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn configured(&self) -> bool {
        self.enabled && !self.api_url.is_empty()
    }

    async fn search(&self, query: &PtSearchQuery) -> AppResult<Vec<PtTorrent>> {
        let limit = query.page_size.to_string();
        let cat = match query.kind {
            PtMediaKind::Movie => Some(CAT_MOVIE),
            PtMediaKind::Tv => Some(CAT_TV),
            PtMediaKind::Any => None,
        };
        let keyword = query.keyword.as_str();

        let mut hits = Vec::new();
        if query.kind == PtMediaKind::Movie {
            if let Some(imdb) = query.imdb_id.as_deref().filter(|s| !s.is_empty()) {
                // Not every indexer supports imdbid; fall through to keyword search on error.
                match self
                    .search_once(&[("t", "movie"), ("imdbid", imdb)], cat, &limit)
                    .await
                {
                    Ok(found) => hits = found,
                    Err(e) => tracing::debug!(site = %self.site_id, "imdb search failed: {e}"),
                }
            }
        }
        if hits.is_empty() {
            hits = self
                .search_once(&[("t", "search"), ("q", keyword)], cat, &limit)
                .await?;
        }
        if hits.is_empty() && cat.is_some() {
            hits = self
                .search_once(&[("t", "search"), ("q", keyword)], None, &limit)
                .await?;
        }
        Ok(hits)
    }

    /// `torrent_id` is the item's download link.
    async fn download_torrent(&self, torrent_id: &str) -> AppResult<Vec<u8>> {
        if torrent_id.starts_with("magnet:") {
            return Err(AppError::BadRequest(format!(
                "{}: magnet links are not supported",
                self.name
            )));
        }
        let bytes = self
            .http
            .get(torrent_id)
            .send()
            .await?
            .error_for_status()?
            .bytes()
            .await?;
        if bytes.first() != Some(&b'd') {
            let snippet = String::from_utf8_lossy(&bytes[..bytes.len().min(240)]).into_owned();
            return Err(AppError::Internal(format!(
                "{}: download is not a torrent file: {snippet}",
                self.name
            )));
        }
        Ok(bytes.to_vec())
    }
}

fn api_url(url: &str) -> String {
    let url = url.trim().trim_end_matches('/');
    if url.is_empty() || url.ends_with("/api") {
        url.to_string()
    } else {
        format!("{url}/api")
    }
}

fn check_error(doc: &roxmltree::Document, name: &str) -> AppResult<()> {
    let root = doc.root_element();
    if root.has_tag_name("error") {
        let code = root.attribute("code").unwrap_or("?");
        let desc = root.attribute("description").unwrap_or("unknown error");
        return Err(AppError::Internal(format!(
            "{name}: Torznab error {code}: {desc}"
        )));
    }
    Ok(())
}

fn parse_results(body: &str, site_id: &str, name: &str) -> AppResult<Vec<PtTorrent>> {
    let doc = roxmltree::Document::parse(body).map_err(|e| {
        let snippet = body.chars().take(240).collect::<String>();
        AppError::Internal(format!("{name}: bad Torznab XML: {e}; body={snippet}"))
    })?;
    check_error(&doc, name)?;

    let items = doc
        .descendants()
        .filter(|n| n.has_tag_name("item"))
        .filter_map(|item| {
            let child_text = |tag: &str| {
                item.children()
                    .find(|c| c.has_tag_name(tag))
                    .and_then(|c| c.text())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
            };
            let attr = |key: &str| {
                item.children()
                    .find(|c| c.tag_name().name() == "attr" && c.attribute("name") == Some(key))
                    .and_then(|c| c.attribute("value"))
            };
            let enclosure = item
                .children()
                .find(|c| c.has_tag_name("enclosure"))
                .and_then(|c| c.attribute("url"));

            let link = [child_text("link"), enclosure]
                .into_iter()
                .flatten()
                .find(|l| !l.starts_with("magnet:"))?;
            let size = attr("size")
                .or_else(|| child_text("size"))
                .unwrap_or_default();
            let seeders = attr("seeders").and_then(|s| s.parse::<i64>().ok());
            let leechers = attr("peers")
                .and_then(|p| p.parse::<i64>().ok())
                .map(|peers| (peers - seeders.unwrap_or(0)).max(0));

            Some(PtTorrent {
                site: site_id.to_string(),
                id: link.to_string(),
                name: child_text("title").unwrap_or_default().to_string(),
                size: size.to_string(),
                seeders: seeders.map(|n| n.to_string()),
                leechers: leechers.map(|n| n.to_string()),
                category: attr("category").map(str::to_string),
                discount: attr("downloadvolumefactor").and_then(discount_label),
            })
        })
        .collect();
    Ok(items)
}

/// Maps Torznab `downloadvolumefactor` onto the labels `pick_best_torrent` scores.
fn discount_label(factor: &str) -> Option<String> {
    let f = factor.parse::<f64>().ok()?;
    let label = if f == 0.0 {
        "FREE"
    } else if (f - 0.5).abs() < 1e-6 {
        "PERCENT_50"
    } else if (f - 0.3).abs() < 1e-6 {
        "PERCENT_30"
    } else {
        return None;
    };
    Some(label.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<rss version="2.0" xmlns:atom="http://www.w3.org/2005/Atom" xmlns:torznab="http://torznab.com/schemas/2015/feed">
  <channel>
    <item>
      <title>Dune.Part.Two.2024.2160p.WEB-DL</title>
      <guid>https://site/details/1</guid>
      <link>http://jackett:9117/dl/site/?jackett_apikey=k&amp;path=abc</link>
      <size>12345</size>
      <enclosure url="http://jackett:9117/dl/site/?jackett_apikey=k&amp;path=abc" length="12345" type="application/x-bittorrent" />
      <torznab:attr name="category" value="2000" />
      <torznab:attr name="seeders" value="42" />
      <torznab:attr name="peers" value="50" />
      <torznab:attr name="downloadvolumefactor" value="0" />
    </item>
    <item>
      <title>Magnet only</title>
      <link>magnet:?xt=urn:btih:abc</link>
    </item>
  </channel>
</rss>"#;

    #[test]
    fn parses_items_and_skips_magnets() {
        let hits = parse_results(SAMPLE, "torznab:x", "Jackett").unwrap();
        assert_eq!(hits.len(), 1);
        let t = &hits[0];
        assert_eq!(t.site, "torznab:x");
        assert_eq!(t.id, "http://jackett:9117/dl/site/?jackett_apikey=k&path=abc");
        assert_eq!(t.size, "12345");
        assert_eq!(t.seeders.as_deref(), Some("42"));
        assert_eq!(t.leechers.as_deref(), Some("8"));
        assert_eq!(t.category.as_deref(), Some("2000"));
        assert_eq!(t.discount.as_deref(), Some("FREE"));
    }

    #[test]
    fn surfaces_torznab_error() {
        let raw = r#"<?xml version="1.0"?><error code="100" description="Invalid API Key" />"#;
        let err = parse_results(raw, "torznab:x", "Jackett").unwrap_err();
        assert!(err.to_string().contains("Invalid API Key"));
    }

    #[test]
    fn appends_api_path_once() {
        assert_eq!(
            api_url("http://h:9117/api/v2.0/indexers/all/results/torznab/"),
            "http://h:9117/api/v2.0/indexers/all/results/torznab/api"
        );
        assert_eq!(api_url("http://h:9696/1/api"), "http://h:9696/1/api");
        assert_eq!(api_url(" "), "");
    }
}
