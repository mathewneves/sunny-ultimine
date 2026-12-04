//! Options > Mods settings and the client/server TOML config files.

use std::sync::Arc;

use mod_api::{
    ConfigEvent, ConfigKind, ConfigSnapshot, ConfigSpec, Host, Registrar, SettingChangedEvent,
    SettingSpec, SettingValue,
};
use sunny_ultimine_core::config::{ClientConfig, PanelPos, ServerConfig};

use crate::state::{CLIENT_CONFIG_FILE, MOD_ID, ModState, SERVER_CONFIG_FILE};

/// How a setting is drawn in Options > Mods; its default is `ClientConfig::default()`'s value.
#[derive(Clone, Copy)]
enum Kind {
    Toggle,
    /// One of [`PanelPos::ALL`].
    Position,
    /// min, max, step.
    Range(f64, f64, f64),
}

use Kind::{Position, Range, Toggle};

/// Every client setting, in page order. Each key is the `sunny_ultimine-client.toml` key it changes.
const SETTINGS: &[(&str, Kind)] = &[
    ("require_ultimine_key_for_cycling", Toggle),
    ("shape_feedback_hotbar_message", Toggle),
    ("render_outline", Range(0.0, 4096.0, 16.0)),
    ("preview_line_alpha", Range(0.0, 255.0, 1.0)),
    ("shape_menu_context_lines", Range(1.0, 5.0, 1.0)),
    ("require_sneak_for_menu", Toggle),
    ("overlay_pos", Position),
    ("overlay_inset_x", Range(0.0, 1000.0, 1.0)),
    ("overlay_inset_y", Range(0.0, 1000.0, 1.0)),
    ("overlay_scale", Range(0.25, 4.0, 0.25)),
];

fn label(key: &str) -> String {
    format!("sunny_ultimine.setting.{key}")
}

/// `key`'s value in `cfg`, as the setting widget holds it.
fn toggle_value(cfg: &ClientConfig, key: &str) -> Option<bool> {
    Some(match key {
        "require_ultimine_key_for_cycling" => cfg.require_ultimine_key_for_cycling,
        "shape_feedback_hotbar_message" => cfg.shape_feedback_hotbar_message,
        "require_sneak_for_menu" => cfg.require_sneak_for_menu,
        _ => return None,
    })
}

fn range_value(cfg: &ClientConfig, key: &str) -> Option<f64> {
    Some(match key {
        "render_outline" => f64::from(cfg.render_outline),
        "preview_line_alpha" => f64::from(cfg.preview_line_alpha),
        "shape_menu_context_lines" => f64::from(cfg.shape_menu_context_lines),
        "overlay_inset_x" => f64::from(cfg.overlay_inset_x),
        "overlay_inset_y" => f64::from(cfg.overlay_inset_y),
        "overlay_scale" => cfg.overlay_scale,
        _ => return None,
    })
}

/// The Options > Mods page, defaulting to `ClientConfig::default()`.
pub fn setting_specs() -> Vec<SettingSpec> {
    let d = ClientConfig::default();
    SETTINGS
        .iter()
        .map(|&(key, kind)| {
            let spec = match kind {
                Toggle => {
                    SettingSpec::toggle(key, label(key), toggle_value(&d, key).expect("toggle key"))
                }
                Position => SettingSpec::choice(
                    key,
                    label(key),
                    PanelPos::ALL
                        .iter()
                        .map(|p| label(&format!("{key}.{}", p.as_str()))),
                    d.overlay_pos.index(),
                ),
                Range(min, max, step) => SettingSpec::range(
                    key,
                    label(key),
                    min,
                    max,
                    step,
                    range_value(&d, key).expect("range key"),
                ),
            };
            spec.tooltip(format!("{}.tooltip", label(key)))
        })
        .collect()
}

/// Registers every client setting; a refused spec is a bug in [`SETTINGS`].
pub fn register_settings(r: &mut dyn Registrar) {
    for spec in setting_specs() {
        let key = spec.key.clone();
        r.register_setting(spec)
            .unwrap_or_else(|e| panic!("sunny_ultimine setting {key}: {e}"));
    }
}

/// Registers `sunny_ultimine-client.toml` and `sunny_ultimine-server.toml`, each with its listener.
pub fn register_configs(r: &mut dyn Registrar, state: &Arc<ModState>) {
    let cli = Arc::clone(state);
    let client = move |event: ConfigEvent<'_>, snapshot: &ConfigSnapshot| -> Result<(), String> {
        if let ConfigEvent::Loading(_) | ConfigEvent::Reloading(_) = event {
            let mut c = cli.client();
            c.config = ClientConfig::from_toml(&snapshot.text);
            c.edges_dirty = true;
        }
        Ok(())
    };
    let srv = Arc::clone(state);
    let server = move |event: ConfigEvent<'_>, snapshot: &ConfigSnapshot| -> Result<(), String> {
        let mut s = srv.server();
        match event {
            ConfigEvent::Loading(_) | ConfigEvent::Reloading(_) => {
                s.config = ServerConfig::from_toml(&snapshot.text);
                s.config_path = Some(snapshot.path.clone());
                Arc::make_mut(&mut s.tag_index).dirty = true;
                s.sync_needed = true;
            }
            // The server config is dropped as its server stops.
            ConfigEvent::Unloading(_) => {
                s.config = ServerConfig::default();
                s.config_path = None;
                Arc::make_mut(&mut s.tag_index).dirty = true;
                s.players.clear();
                s.cooldowns.clear();
                s.sync_needed = false;
            }
            _ => {}
        }
        Ok(())
    };
    let specs: [(ConfigSpec, Arc<mod_api::ConfigListener>); 2] = [
        (
            ConfigSpec::new(ConfigKind::Client, ClientConfig::default().to_toml())
                .file(CLIENT_CONFIG_FILE),
            Arc::new(client),
        ),
        (
            ConfigSpec::new(ConfigKind::Server, ServerConfig::default().to_toml())
                .file(SERVER_CONFIG_FILE),
            Arc::new(server),
        ),
    ];
    for (spec, listener) in specs {
        r.register_config(spec, Some(listener))
            .unwrap_or_else(|e| panic!("sunny_ultimine config: {e}"));
    }
}

/// Sets `key` in `cfg` from its new `value`; false when the key or value kind is unknown.
fn apply_setting(cfg: &mut ClientConfig, key: &str, value: &SettingValue) -> bool {
    let Some(&(_, kind)) = SETTINGS.iter().find(|(k, _)| *k == key) else {
        return false;
    };
    match kind {
        Toggle => {
            let &SettingValue::Toggle(v) = value else {
                return false;
            };
            match key {
                "require_ultimine_key_for_cycling" => cfg.require_ultimine_key_for_cycling = v,
                "shape_feedback_hotbar_message" => cfg.shape_feedback_hotbar_message = v,
                "require_sneak_for_menu" => cfg.require_sneak_for_menu = v,
                _ => return false,
            }
        }
        Position => {
            let &SettingValue::Choice(i) = value else {
                return false;
            };
            cfg.overlay_pos = PanelPos::from_index(i);
        }
        Range(min, max, _) => {
            let &SettingValue::Range(v) = value else {
                return false;
            };
            let v = v.clamp(min, max);
            let n = v.round();
            match key {
                "render_outline" => cfg.render_outline = n as u32,
                "preview_line_alpha" => cfg.preview_line_alpha = n as u8,
                "shape_menu_context_lines" => cfg.shape_menu_context_lines = n as u8,
                "overlay_inset_x" => cfg.overlay_inset_x = n as i32,
                "overlay_inset_y" => cfg.overlay_inset_y = n as i32,
                "overlay_scale" => cfg.overlay_scale = (v * 4.0).round() / 4.0,
                _ => return false,
            }
        }
    }
    true
}

/// The player changed a setting on the Options > Mods page: apply it and save the client TOML.
pub fn on_setting_changed(host: &dyn Host, state: &ModState, event: &SettingChangedEvent<'_>) {
    if event.mod_id != MOD_ID {
        return;
    }
    let mut cfg = state.client().config.clone();
    if !apply_setting(&mut cfg, event.key, &event.value) {
        return;
    }
    let text = cfg.to_toml();
    {
        let mut cli = state.client();
        cli.config = cfg;
        if event.key == "render_outline" {
            cli.edges_dirty = true;
        }
    }
    if let Err(e) = std::fs::write(host.config_dir().join(CLIENT_CONFIG_FILE), text) {
        eprintln!("[sunny_ultimine] writing {CLIENT_CONFIG_FILE}: {e:?}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn specs_pass_registrar_checks() {
        let specs = setting_specs();
        assert_eq!(specs.len(), 10);
        for spec in &specs {
            spec.check().unwrap_or_else(|e| panic!("{}: {e}", spec.key));
        }
    }

    #[test]
    fn every_setting_round_trips_its_default() {
        let d = ClientConfig::default();
        for &(key, kind) in SETTINGS {
            match kind {
                Toggle => assert!(toggle_value(&d, key).is_some(), "{key}"),
                Range(..) => assert!(range_value(&d, key).is_some(), "{key}"),
                Position => assert_eq!(key, "overlay_pos"),
            }
        }
    }
}
