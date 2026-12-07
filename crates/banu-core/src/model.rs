//! Shared data types for BANU MUSIC.

use crate::util::json_escape;

#[derive(Debug, Clone)]
pub struct Track {
    pub id: String,
    pub title: String,
    pub artist_id: String,
    pub artist: String,
    pub album_id: String,
    pub album: String,
    pub duration_ms: u32,
    pub genre: String,
    pub language: String,
    pub year: u16,
    pub track_no: u16,
    pub explicit: bool,
    /// 0..100 editorial popularity used for ranking & "Top 50" rows.
    pub popularity: u8,
    /// Optional audio source. `None` means "catalog metadata only" — the
    /// player then uses the demo tone / preview clip for that row.
    pub audio: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Album {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub artist_id: String,
    pub year: u16,
    pub tracks: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Artist {
    pub id: String,
    pub name: String,
    pub monthly_listeners: u64,
    pub genres: Vec<String>,
}

impl Track {
    pub fn to_json(&self, liked: bool, plays: u64) -> String {
        let audio = match &self.audio {
            Some(a) => format!("\"{}\"", json_escape(a)),
            None => "null".to_string(),
        };
        format!(
            concat!(
                r#"{{"id":"{}","title":"{}","artistId":"{}","artist":"{}","albumId":"{}","#,
                r#""album":"{}","durationMs":{},"genre":"{}","language":"{}","year":{},"trackNo":{},"#,
                r#""cover":"/api/cover/{}","audio":{},"explicit":{},"#,
                r#""popularity":{},"liked":{},"plays":{}}}"#
            ),
            json_escape(&self.id),
            json_escape(&self.title),
            json_escape(&self.artist_id),
            json_escape(&self.artist),
            json_escape(&self.album_id),
            json_escape(&self.album),
            self.duration_ms,
            json_escape(&self.genre),
            json_escape(&self.language),
            self.year,
            self.track_no as u32,
            json_escape(&self.id),
            audio,
            self.explicit,
            self.popularity,
            liked,
            plays
        )
    }
}

impl Album {
    pub fn to_json(&self) -> String {
        let tracks: Vec<String> = self
            .tracks
            .iter()
            .map(|t| format!("\"{}\"", json_escape(t)))
            .collect();
        format!(
            r#"{{"id":"{}","title":"{}","artist":"{}","artistId":"{}","year":{},"cover":"/api/cover/{}","trackCount":{},"tracks":[{}]}}"#,
            json_escape(&self.id),
            json_escape(&self.title),
            json_escape(&self.artist),
            json_escape(&self.artist_id),
            self.year,
            json_escape(&self.id),
            self.tracks.len(),
            tracks.join(",")
        )
    }
}

impl Artist {
    pub fn to_json(&self) -> String {
        let g: Vec<String> = self
            .genres
            .iter()
            .map(|x| format!("\"{}\"", json_escape(x)))
            .collect();
        format!(
            r#"{{"id":"{}","name":"{}","monthlyListeners":{},"cover":"/api/cover/{}","genres":[{}]}}"#,
            json_escape(&self.id),
            json_escape(&self.name),
            self.monthly_listeners,
            json_escape(&self.id),
            g.join(",")
        )
    }
}
