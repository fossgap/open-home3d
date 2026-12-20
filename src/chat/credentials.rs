//! Only explicit keyring operations touch Secret Service. The desktop can also
//! run with session keys on systems without a keyring (including sandboxes).
use super::config::{Profile, Secret, endpoint};
use home_model::Result;
use secret_service::{EncryptionType, SecretService};
use std::collections::HashMap;

const UNAVAILABLE: &str = "Could not access the Linux keyring. Unlock it or use a session key.";
const MISSING: &str = "No saved key for this provider. Enter the key in provider settings.";

fn attributes<'a>(name: &'a str, base: &'a str) -> HashMap<&'a str, &'a str> {
    HashMap::from([
        ("application", "org.openhome3d.OpenHome3D"),
        ("provider", name),
        ("endpoint", base),
    ])
}

async fn service() -> Result<SecretService<'static>> {
    SecretService::connect(EncryptionType::Dh)
        .await
        .map_err(|_| UNAVAILABLE.into())
}

pub(super) async fn load(profile: &Profile) -> Result<Secret> {
    let ss = service().await?;
    let url = endpoint(&profile.base_url)?;
    let results = ss
        .search_items(attributes(&profile.name, url.as_str()))
        .await
        .map_err(|_| UNAVAILABLE)?;
    let item = if let Some(item) = results.unlocked.first() {
        item
    } else {
        let item = results.locked.first().ok_or(MISSING)?;
        item.unlock().await.map_err(|_| UNAVAILABLE)?;
        item
    };
    let bytes = item.get_secret().await.map_err(|_| UNAVAILABLE)?;
    Ok(Secret::new(String::from_utf8(bytes).map_err(|_| MISSING)?))
}

#[cfg(feature = "desktop")]
pub async fn store(profile: &Profile, key: &Secret) -> Result<()> {
    super::config::check_key(key)?;
    let ss = service().await?;
    let url = endpoint(&profile.base_url)?;
    let col = ss.get_default_collection().await.map_err(|_| UNAVAILABLE)?;
    if col.is_locked().await.map_err(|_| UNAVAILABLE)? {
        col.unlock().await.map_err(|_| UNAVAILABLE)?;
    }
    col.create_item(
        &format!("Open Home 3D · {}", profile.name),
        attributes(&profile.name, url.as_str()),
        key.as_bytes(),
        true,
        "text/plain",
    )
    .await
    .map_err(|_| UNAVAILABLE)?;
    Ok(())
}

#[cfg(feature = "desktop")]
pub async fn forget(profile: &Profile) -> Result<()> {
    let ss = service().await?;
    let url = endpoint(&profile.base_url)?;
    let results = ss
        .search_items(attributes(&profile.name, url.as_str()))
        .await
        .map_err(|_| UNAVAILABLE)?;
    for item in results.locked.iter().chain(&results.unlocked) {
        if item.is_locked().await.map_err(|_| UNAVAILABLE)? {
            item.unlock().await.map_err(|_| UNAVAILABLE)?;
        }
        item.delete().await.map_err(|_| UNAVAILABLE)?;
    }
    Ok(())
}

#[cfg(all(test, feature = "desktop"))]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;

    #[test]
    #[ignore = "requires a temporary Secret Service on a private D-Bus"]
    fn keyring_roundtrip() {
        if std::env::var("OH3D_TEST_KEYRING").as_deref() != Ok("1") {
            return;
        }
        let profile = Profile {
            name: format!("Temporary test {}", std::process::id()),
            base_url: "https://first.example.invalid/v1".to_owned(),
            ..Profile::default()
        };
        let other = Profile {
            base_url: "https://second.example.invalid/v1".into(),
            ..profile.clone()
        };
        let stop = AtomicBool::new(false);
        crate::chat::run(&stop, async {
            for test_value in ["mock-key-test-1", "mock-key-test-2"] {
                let key = Secret::new(test_value.into());
                store(&profile, &key).await?;
                assert!(load(&profile).await?.as_str() == test_value);
                assert!(load(&other).await.is_err());
            }
            forget(&profile).await?;
            assert!(load(&profile).await.is_err());
            Ok(())
        })
        .unwrap();
    }
}
