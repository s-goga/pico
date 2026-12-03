//! Build-time preset: default settings and subscriptions baked into the app.
//!
//! The file is chosen by `build.rs` (`PICO_PRESET` env var, else
//! `branding/defaults.json`, else empty). Settings act as the app's defaults;
//! subscriptions are added on first launch only, so a user who deletes one
//! doesn't get it back.

use std::sync::OnceLock;

use serde::Deserialize;
use serde_json::Value;

use crate::model::{Settings, Subscription};

const RAW: &str = include_str!(concat!(env!("OUT_DIR"), "/preset.json"));

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Preset {
    /// Partial `Settings`, camelCase keys; missing keys keep built-in defaults.
    pub settings: serde_json::Map<String, Value>,
    pub subscriptions: Vec<PresetSubscription>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PresetSubscription {
    pub url: String,
    pub name: Option<String>,
    pub user_agent: Option<String>,
    pub update_interval_h: Option<u32>,
}

pub fn get() -> &'static Preset {
    static P: OnceLock<Preset> = OnceLock::new();
    P.get_or_init(|| {
        parse(RAW).unwrap_or_else(|e| {
            log::error!("ignoring invalid preset: {e}");
            Preset::default()
        })
    })
}

fn parse(raw: &str) -> Result<Preset, String> {
    let p: Preset = serde_json::from_str(raw).map_err(|e| e.to_string())?;
    // Validate settings keys/types up front so a typo fails loudly in tests.
    apply_settings(Settings::base(), &p.settings)?;
    Ok(p)
}

/// Overlays preset keys on `base`.
pub fn apply_settings(
    base: Settings,
    over: &serde_json::Map<String, Value>,
) -> Result<Settings, String> {
    let mut v = serde_json::to_value(base).map_err(|e| e.to_string())?;
    let obj = v.as_object_mut().expect("settings is an object");
    for (k, val) in over {
        if k == "hwid" {
            return Err("'hwid' can't be preset: it must be unique per install".into());
        }
        if !obj.contains_key(k) {
            return Err(format!("unknown setting '{k}'"));
        }
        obj.insert(k.clone(), val.clone());
    }
    serde_json::from_value(v).map_err(|e| e.to_string())
}

/// Preset subscriptions as not-yet-loaded entries (`updated_at = 0`), so the
/// background refresher fetches them right away and retries while offline.
pub fn initial_subscriptions() -> Vec<Subscription> {
    get()
        .subscriptions
        .iter()
        .filter(|s| s.url.starts_with("http://") || s.url.starts_with("https://"))
        .map(|s| Subscription {
            id: uuid::Uuid::new_v4().to_string(),
            name: s.name.clone().unwrap_or_else(|| {
                url::Url::parse(&s.url)
                    .ok()
                    .and_then(|u| u.host_str().map(String::from))
                    .unwrap_or_else(|| "Subscription".into())
            }),
            url: s.url.clone(),
            updated_at: 0,
            last_error: None,
            traffic: None,
            update_interval_h: s.update_interval_h.unwrap_or(12).max(1),
            user_agent: s.user_agent.clone(),
            servers: vec![],
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_preset_is_valid() {
        parse(RAW).expect("preset file must match the Settings schema");
    }

    #[test]
    fn overlay_and_validation() {
        let p = parse(
            r#"{"settings":{"mixedPort":2080,"sendHwid":true,"userAgent":"Happ/1.0","language":"ru"},
                "subscriptions":[{"url":"https://x.example/sub/abc","name":"Main"}]}"#,
        )
        .unwrap();
        let s = apply_settings(Settings::base(), &p.settings).unwrap();
        assert_eq!(
            (s.mixed_port, s.send_hwid, s.user_agent.as_str()),
            (2080, true, "Happ/1.0")
        );
        assert_eq!(s.language, "ru");
        assert!(s.bypass_lan, "untouched keys keep built-in defaults");

        assert!(
            parse(r#"{"settings":{"mixedPrt":1}}"#)
                .unwrap_err()
                .contains("unknown setting")
        );
        assert!(parse(r#"{"settings":{"mixedPort":"x"}}"#).is_err());
        assert!(parse("{}").is_ok());
    }
}
