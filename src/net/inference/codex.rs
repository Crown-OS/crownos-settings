use std::path::PathBuf;

use serde::Deserialize;

#[derive(Deserialize)]
pub struct CodexModel {
    pub slug: String,
    pub display_name: String,
    visibility: String,
}

#[derive(Deserialize)]
struct Catalog {
    #[serde(default)]
    models: Vec<CodexModel>,
}

pub async fn models() -> Vec<CodexModel> {
    tokio::task::spawn_blocking(|| {
        let Some(home) = std::env::var_os("CODEX_HOME")
            .filter(|path| !path.is_empty())
            .map(PathBuf::from)
            .or_else(|| std::env::home_dir().map(|home| home.join(".codex")))
        else {
            return Vec::new();
        };
        let Ok(bytes) = std::fs::read(home.join("models_cache.json")) else {
            return Vec::new();
        };
        listed_models(&bytes)
    })
    .await
    .unwrap_or_default()
}

fn listed_models(bytes: &[u8]) -> Vec<CodexModel> {
    let Ok(catalog) = serde_json::from_slice::<Catalog>(bytes) else {
        return Vec::new();
    };
    catalog
        .models
        .into_iter()
        .filter(|model| model.visibility == "list" && !model.slug.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_listed_codex_models_are_offered() {
        let models = listed_models(
            br#"{"models":[
            {"slug":"a","display_name":"A","visibility":"list"},
            {"slug":"b","display_name":"B","visibility":"hide"}
        ]}"#,
        );
        assert_eq!(models.len(), 1);
        assert_eq!(models[0].slug, "a");
        assert!(listed_models(b"unreadable").is_empty());
    }
}
