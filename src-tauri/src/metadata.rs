use std::collections::HashMap;
use std::sync::Mutex;

#[derive(Debug, Clone)]
pub struct PackageMetadata {
    pub name: String,
    pub category: String,
    pub description: String,
}

static METADATA_CACHE: Mutex<Option<HashMap<String, PackageMetadata>>> = Mutex::new(None);

/// Optional `nixsoftware.org` metadata lookup with in-memory cache and offline fallback.
pub async fn fetch_nixsoftware_metadata(pkg_name: &str, fallback_desc: &str) -> PackageMetadata {
    {
        let guard = METADATA_CACHE.lock().unwrap();
        if let Some(ref map) = *guard {
            if let Some(cached) = map.get(pkg_name) {
                return cached.clone();
            }
        }
    }

    let url = format!("https://nixsoftware.org/api/packages/{}", pkg_name);
    let client = reqwest::Client::builder()
        .user_agent("avalaunch/0.1.0")
        .timeout(std::time::Duration::from_secs(3))
        .build();

    if let Ok(c) = client {
        if let Ok(resp) = c.get(&url).send().await {
            if resp.status().is_success() {
                if let Ok(json) = resp.json::<serde_json::Value>().await {
                    let meta = PackageMetadata {
                        name: json
                            .get("name")
                            .and_then(|v| v.as_str())
                            .unwrap_or(pkg_name)
                            .to_string(),
                        category: json
                            .get("category")
                            .and_then(|v| v.as_str())
                            .unwrap_or("Packages")
                            .to_string(),
                        description: json
                            .get("description")
                            .and_then(|v| v.as_str())
                            .unwrap_or(fallback_desc)
                            .to_string(),
                    };
                    let mut guard = METADATA_CACHE.lock().unwrap();
                    let map = guard.get_or_insert_with(HashMap::new);
                    map.insert(pkg_name.to_string(), meta.clone());
                    return meta;
                }
            }
        }
    }

    PackageMetadata {
        name: pkg_name.to_string(),
        category: "Packages".to_string(),
        description: fallback_desc.to_string(),
    }
}
