//! Sinkronisasi dokumen Meilisearch setelah data katalog berubah di server. Worker punya fungsi
//! padanan untuk lagu yang baru selesai diproses; bentuk dokumennya sama karena memakai tipe dari
//! `nada_infra::search`.

use nada_infra::search::{AlbumDoc, ArtistDoc, IndexName, TrackDoc};
use uuid::Uuid;

use crate::dto::cover_url;
use crate::state::AppState;

/// Indeks ulang album dan semua lagunya yang live. Lagu yang tidak live dihapus dari indeks.
pub async fn reindex_album(state: &AppState, album_id: Uuid) {
    let Some(search) = &state.search else { return };
    let result: anyhow::Result<()> = async {
        let rows = sqlx::query!(
            r#"SELECT t.id, t.title, t.duration_ms, t.explicit, t.status,
                      al.id AS album_id, al.title AS album_title, al.album_type, al.cover_key, al.release_at,
                      ar.id AS artist_id, ar.name AS artist_name
               FROM tracks t JOIN albums al ON al.id = t.album_id JOIN artists ar ON ar.id = t.artist_id
               WHERE al.id = $1"#,
            album_id
        )
        .fetch_all(&state.db)
        .await?;
        let Some(first) = rows.first() else { return Ok(()) };
        let cover = cover_url(&state.storage, first.cover_key.as_deref());
        let (live, hidden): (Vec<_>, Vec<_>) = rows.iter().partition(|r| r.status == "live");
        let docs: Vec<TrackDoc> = live
            .iter()
            .map(|r| TrackDoc {
                id: r.id.to_string(),
                title: r.title.clone(),
                artist_id: r.artist_id.to_string(),
                artist_name: r.artist_name.clone(),
                album_id: r.album_id.to_string(),
                album_title: r.album_title.clone(),
                cover_url: cover.clone(),
                duration_ms: i64::from(r.duration_ms.unwrap_or(0)),
                explicit: r.explicit,
                release_ts: r.release_at.unix_timestamp(),
            })
            .collect();
        search.upsert(IndexName::Tracks, &docs).await?;
        let hidden_ids: Vec<String> = hidden.iter().map(|r| r.id.to_string()).collect();
        search.delete(IndexName::Tracks, &hidden_ids).await?;
        if live.is_empty() {
            search.delete(IndexName::Albums, &[album_id.to_string()]).await?;
        } else {
            let doc = AlbumDoc {
                id: album_id.to_string(),
                title: first.album_title.clone(),
                artist_id: first.artist_id.to_string(),
                artist_name: first.artist_name.clone(),
                cover_url: cover,
                album_type: first.album_type.clone(),
                release_ts: first.release_at.unix_timestamp(),
            };
            search.upsert(IndexName::Albums, &[doc]).await?;
        }
        Ok(())
    }
    .await;
    if let Err(err) = result {
        tracing::warn!(%err, %album_id, "gagal memperbarui indeks album");
    }
}

pub async fn reindex_artist(state: &AppState, artist_id: Uuid) {
    let Some(search) = &state.search else { return };
    let result: anyhow::Result<()> = async {
        let row = sqlx::query!("SELECT id, name, avatar_key, verified FROM artists WHERE id = $1", artist_id)
            .fetch_optional(&state.db)
            .await?;
        match row {
            Some(a) => {
                let doc = ArtistDoc {
                    id: a.id.to_string(),
                    name: a.name,
                    avatar_url: cover_url(&state.storage, a.avatar_key.as_deref()),
                    verified: a.verified,
                };
                search.upsert(IndexName::Artists, &[doc]).await?;
            }
            None => {
                search.delete(IndexName::Artists, &[artist_id.to_string()]).await?;
            }
        }
        Ok(())
    }
    .await;
    if let Err(err) = result {
        tracing::warn!(%err, %artist_id, "gagal memperbarui indeks artis");
    }
}
