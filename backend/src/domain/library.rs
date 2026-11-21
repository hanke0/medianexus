use crate::error::{AppError, AppResult};
use crate::infra::media_server;
use crate::state::AppState;
use serde::Serialize;
use std::collections::HashMap;
use utoipa::ToSchema;

/// One copy of a title on a media server.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct LibrarySource {
    pub source: String,
    pub web_url: Option<String>,
}

/// A title in the synced catalog; copies on Plex and Jellyfin are merged by TMDB / IMDb id.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct LibraryEntry {
    pub media_type: String,
    pub title: String,
    pub year: Option<String>,
    pub tmdb_id: Option<i64>,
    pub imdb_id: Option<String>,
    /// Relative URL of the poster proxy, if any copy has artwork.
    pub poster_url: Option<String>,
    pub sources: Vec<LibrarySource>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct LibraryPage {
    pub items: Vec<LibraryEntry>,
    pub total: i64,
}

#[derive(sqlx::FromRow)]
struct Row {
    id: String,
    source: String,
    media_type: String,
    title: String,
    year: Option<String>,
    tmdb_id: Option<i64>,
    imdb_id: Option<String>,
    poster_path: Option<String>,
    web_url: Option<String>,
}

pub async fn list(
    state: &AppState,
    media_type: Option<&str>,
    source: Option<&str>,
    query: Option<&str>,
    limit: i64,
    offset: i64,
) -> AppResult<LibraryPage> {
    let needle = query.map(|q| q.trim().to_lowercase()).filter(|q| !q.is_empty());
    let rows = sqlx::query_as::<_, Row>(
        r#"SELECT id, source, media_type, title, year, tmdb_id, imdb_id, poster_path, web_url
           FROM library_items
           WHERE (?1 IS NULL OR media_type = ?1) AND (?2 IS NULL OR source = ?2)
           ORDER BY title COLLATE NOCASE, source"#,
    )
    .bind(media_type)
    .bind(source)
    .fetch_all(&state.db)
    .await?;

    let mut entries: Vec<LibraryEntry> = Vec::new();
    // Matched against every copy's title, so a search for the Plex title still finds the Jellyfin copy.
    let mut matched: Vec<bool> = Vec::new();
    let mut by_key: HashMap<String, usize> = HashMap::new();
    for row in rows {
        let keys: Vec<String> = [
            row.tmdb_id.map(|id| format!("{}:tmdb:{id}", row.media_type)),
            row.imdb_id
                .as_deref()
                .filter(|id| !id.is_empty())
                .map(|id| format!("{}:imdb:{id}", row.media_type)),
        ]
        .into_iter()
        .flatten()
        .collect();

        let idx = match keys.iter().find_map(|k| by_key.get(k).copied()) {
            Some(idx) => idx,
            None => {
                entries.push(LibraryEntry {
                    media_type: row.media_type.clone(),
                    title: row.title.clone(),
                    year: row.year.clone(),
                    tmdb_id: None,
                    imdb_id: None,
                    poster_url: None,
                    sources: Vec::new(),
                });
                matched.push(false);
                entries.len() - 1
            }
        };
        for k in keys {
            by_key.entry(k).or_insert(idx);
        }

        if let Some(needle) = &needle {
            matched[idx] |= row.title.to_lowercase().contains(needle.as_str());
        }
        let entry = &mut entries[idx];
        entry.tmdb_id = entry.tmdb_id.or(row.tmdb_id);
        entry.imdb_id = entry.imdb_id.take().or(row.imdb_id);
        if entry.poster_url.is_none() && row.poster_path.is_some() {
            entry.poster_url = Some(format!("/api/library/posters/{}", row.id));
        }
        if !entry.sources.iter().any(|s| s.source == row.source) {
            entry.sources.push(LibrarySource {
                source: row.source,
                web_url: row.web_url,
            });
        }
    }

    if needle.is_some() {
        entries = entries
            .into_iter()
            .zip(matched)
            .filter_map(|(entry, hit)| hit.then_some(entry))
            .collect();
    }

    let total = entries.len() as i64;
    let items = entries
        .into_iter()
        .skip(offset.max(0) as usize)
        .take(limit.clamp(1, 200) as usize)
        .collect();
    Ok(LibraryPage { items, total })
}

/// Fetch a catalog item's poster from its media server. Returns `(content_type, bytes)`.
pub async fn poster(state: &AppState, id: &str) -> AppResult<(String, Vec<u8>)> {
    let row: Option<(String, Option<String>)> =
        sqlx::query_as("SELECT source, poster_path FROM library_items WHERE id = ?")
            .bind(id)
            .fetch_optional(&state.db)
            .await?;
    let Some((source, Some(path))) = row else {
        return Err(AppError::NotFound("poster not found".into()));
    };
    let settings = state.settings().await;
    media_server::fetch_poster(&state.http, &settings, &source, &path).await
}
