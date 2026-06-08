use crate::i18n::Lang;
use crate::pet::{Mood, PetStyle};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Config {
    #[serde(default, deserialize_with = "de_lenient")]
    pub lang: Lang,
    #[serde(default)]
    pub llm: LlmConfig,
    #[serde(default = "default_enable_snap")]
    pub enable_snap: bool,
    #[serde(default)]
    pub autostart: bool,
    #[serde(default)]
    pub enable_wander: bool,
    #[serde(default = "default_enable_sound")]
    pub enable_sound: bool,
    #[serde(default)]
    pub enable_tts: bool,
    #[serde(default)]
    pub enable_peek: bool,
    #[serde(default = "default_chat_size")]
    pub chat_size: (f32, f32),
    #[serde(default = "default_pet_size")]
    pub pet_size: f32,
    /// The persona that new sessions inherit by default.
    #[serde(default)]
    pub active_persona_id: Option<String>,
    /// Last known outer-window position in virtual-screen coords.
    #[serde(default)]
    pub window_pos: Option<(f32, f32)>,
    #[serde(default)]
    pub pet: PetIdentity,
    // An unknown / renamed style string falls back to the default instead of
    // failing the whole config parse (which `load()` would turn into a full
    // settings reset).
    #[serde(default, deserialize_with = "de_pet_style_lenient")]
    pub pet_style: PetStyle,
    /// Global hotkey combo (e.g. "super+shift+KeyB"). Empty / invalid
    /// strings fall back to the platform default at runtime.
    #[serde(default = "default_hotkey")]
    pub hotkey: String,
    /// Master toggle for the holiday ambience drawn around the pet on detected
    /// festivals (snow on Christmas, confetti on CNY / birthday).
    #[serde(default = "default_festival_overlay")]
    pub festival_overlay: bool,
    /// Force a specific Mood regardless of context. None = auto-detect
    /// from interaction / chat state. An empty string in the TOML is the
    /// documented "auto" sentinel and decodes to None (see the lenient
    /// decoder) rather than failing the whole parse.
    #[serde(default, deserialize_with = "de_mood_override_lenient")]
    pub mood_override: Option<Mood>,
    /// Target frames per second (lower = less CPU on weak hardware).
    /// 0 = auto (30 on ARM, 30 on desktop).
    #[serde(default)]
    pub target_fps: u32,
    /// Kiosk mode: fullscreen, solid background, no tray/hotkey/peek/wander.
    #[serde(default)]
    pub kiosk: bool,
    #[serde(default, deserialize_with = "de_lenient")]
    pub theme_mode: ThemeMode,
    #[serde(default)]
    pub tama: crate::tamagotchi::TamaState,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemeMode {
    #[serde(rename = "dark")]
    Dark,
    #[serde(rename = "light")]
    Light,
}

impl Default for ThemeMode {
    fn default() -> Self {
        Self::Dark
    }
}

fn default_enable_snap() -> bool {
    true
}

fn default_enable_sound() -> bool {
    true
}

fn default_chat_size() -> (f32, f32) {
    (360.0, 460.0)
}

fn default_pet_size() -> f32 {
    200.0
}

fn default_hotkey() -> String {
    #[cfg(feature = "hotkey")]
    {
        crate::hotkey::default_binding()
    }
    #[cfg(not(feature = "hotkey"))]
    {
        String::new()
    }
}

fn default_festival_overlay() -> bool {
    true
}

/// Tolerant `pet_style` decoder: reuses PetStyle's own serde mapping, but a
/// string that no longer matches any variant (e.g. a style renamed in a newer
/// build) yields the default instead of erroring — so one stale field can't
/// fail the whole config parse.
fn de_pet_style_lenient<'de, D>(d: D) -> Result<PetStyle, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(PetStyle::deserialize(d).unwrap_or_default())
}

/// Generic tolerant decoder for any enum/typed field with a sensible default:
/// a stale, renamed, or wrong-typed value yields the default instead of failing
/// the whole config parse. Used for lang / theme_mode / provider — enums whose
/// variant set can shift across versions. `Config::load()` collapses the entire
/// document on a single bad field, so this guards the realistic cross-version
/// footgun (e.g. a config written by a newer build, or hand-edited).
fn de_lenient<'de, D, T>(d: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::Deserialize<'de> + Default,
{
    Ok(T::deserialize(d).unwrap_or_default())
}

/// Tolerant `mood_override` decoder. The documented "auto" sentinel is an
/// empty string; an empty / whitespace-only value, a stale-or-unknown mood
/// name, or a non-string value all decode to `None` (auto-detect) instead of
/// failing the entire config parse. A valid mood name maps to `Some(mood)`.
/// Mirrors `de_pet_style_lenient` so one stale field can't reset every setting.
fn de_mood_override_lenient<'de, D>(d: D) -> Result<Option<Mood>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    use serde::de::IntoDeserializer;
    match Option::<String>::deserialize(d).unwrap_or(None) {
        Some(s) if !s.trim().is_empty() => {
            // Reuse Mood's own serde rename mapping; unknown name -> None.
            let parsed: Result<Mood, serde::de::value::Error> =
                Mood::deserialize(s.trim().to_owned().into_deserializer());
            Ok(parsed.ok())
        }
        _ => Ok(None),
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            lang: Lang::default(),
            llm: LlmConfig::default(),
            enable_snap: default_enable_snap(),
            autostart: false,
            enable_wander: false,
            enable_sound: default_enable_sound(),
            enable_tts: false,
            enable_peek: false,
            chat_size: default_chat_size(),
            pet_size: default_pet_size(),
            active_persona_id: None,
            window_pos: None,
            pet: PetIdentity::default(),
            pet_style: PetStyle::default(),
            hotkey: default_hotkey(),
            festival_overlay: default_festival_overlay(),
            mood_override: None,
            target_fps: 0,
            kiosk: false,
            theme_mode: ThemeMode::default(),
            tama: crate::tamagotchi::TamaState::default(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PetIdentity {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub persona: String,
    /// "MM-DD" birthday (e.g. "06-15") — empty disables the birthday
    /// overlay. Used by `festival::today()`.
    #[serde(default)]
    pub birthday: String,
}

impl Default for PetIdentity {
    fn default() -> Self {
        Self {
            name: String::new(),
            persona: String::new(),
            birthday: String::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Provider {
    #[serde(rename = "local")]
    Local,
    #[serde(rename = "openai")]
    OpenAiCompat,
    #[serde(rename = "anthropic")]
    Anthropic,
}

impl Default for Provider {
    fn default() -> Self {
        Self::Local
    }
}

impl Provider {
    pub fn all() -> &'static [Provider] {
        &[Provider::Local, Provider::OpenAiCompat, Provider::Anthropic]
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LlmConfig {
    #[serde(default, deserialize_with = "de_lenient")]
    pub provider: Provider,
    #[serde(default)]
    pub base_url: String,
    /// API key — preferably stored in the OS keyring; falls back to
    /// on-disk TOML if keyring is unavailable.
    #[serde(default)]
    pub api_key: String,
    #[serde(default)]
    pub model: String,
    #[serde(default = "default_system_prompt")]
    pub system_prompt: String,
    #[serde(default = "default_temperature")]
    pub temperature: f32,
    #[serde(default = "default_history_limit")]
    pub history_limit: usize,
}

impl Default for LlmConfig {
    fn default() -> Self {
        Self {
            provider: Provider::Local,
            base_url: String::new(),
            api_key: String::new(),
            model: String::new(),
            system_prompt: default_system_prompt(),
            temperature: default_temperature(),
            history_limit: default_history_limit(),
        }
    }
}

fn default_system_prompt() -> String {
    "You are a cute, slightly sassy cyberpunk desktop pet. \
Reply in the user's language. Keep replies short (1-3 sentences), in character, \
and use occasional `//` cyberpunk syntax for flavor."
        .into()
}

fn default_temperature() -> f32 {
    0.7
}

fn default_history_limit() -> usize {
    20
}

pub struct Preset {
    pub name: &'static str,
    pub provider: Provider,
    pub base_url: &'static str,
    pub model: &'static str,
}

pub const PRESETS: &[Preset] = &[
    Preset {
        name: "OpenAI",
        provider: Provider::OpenAiCompat,
        base_url: "https://api.openai.com",
        model: "gpt-4o-mini",
    },
    Preset {
        name: "Anthropic Claude",
        provider: Provider::Anthropic,
        base_url: "https://api.anthropic.com",
        model: "claude-haiku-4-5",
    },
    Preset {
        name: "DeepSeek",
        provider: Provider::OpenAiCompat,
        base_url: "https://api.deepseek.com",
        model: "deepseek-chat",
    },
    Preset {
        name: "Moonshot (Kimi)",
        provider: Provider::OpenAiCompat,
        base_url: "https://api.moonshot.cn",
        model: "moonshot-v1-8k",
    },
    Preset {
        name: "Zhipu GLM",
        provider: Provider::OpenAiCompat,
        base_url: "https://open.bigmodel.cn/api/paas",
        model: "glm-4-flash",
    },
    Preset {
        name: "Ollama (local)",
        provider: Provider::OpenAiCompat,
        base_url: "http://localhost:11434",
        model: "llama3.2",
    },
];

impl Config {
    pub fn frame_interval_ms(&self) -> u64 {
        let fps = if self.target_fps == 0 { 30 } else { self.target_fps.clamp(10, 120) };
        1000 / fps as u64
    }

    /// Replace any non-finite float with its default. A hand-edited / corrupted
    /// config can carry `nan`/`inf` (TOML parses them into f32 without error),
    /// and `f32::clamp` passes NaN straight through — so a NaN pet_size/chat_size
    /// would collapse the window to 0x0 and pin a CPU at launch, and a NaN
    /// temperature serializes to JSON `null` and gets rejected by the API. The
    /// range clamps at the use-sites then handle merely-huge (but finite) values.
    pub(crate) fn sanitize_floats(&mut self) {
        if !self.pet_size.is_finite() {
            self.pet_size = default_pet_size();
        }
        if !self.chat_size.0.is_finite() || !self.chat_size.1.is_finite() {
            self.chat_size = default_chat_size();
        }
        if !self.llm.temperature.is_finite() {
            self.llm.temperature = default_temperature();
        }
    }

    pub fn load() -> Self {
        let path = config_path();
        let raw = std::fs::read_to_string(&path).ok();
        let parsed: Option<Config> = raw.as_deref().and_then(|s| toml::from_str(s).ok());

        // A file that exists but won't parse would otherwise be silently
        // replaced by all-defaults (and, on a keyring build, rewritten to disk —
        // see below — making the loss permanent). Preserve a copy so the user's
        // settings stay recoverable. The lenient field decoders already absorb
        // the common cases; this is the last-resort safety net for the rest.
        if raw.is_some() && parsed.is_none() {
            let _ = std::fs::copy(&path, path.with_extension("toml.bak"));
        }

        let mut cfg = parsed.unwrap_or_default();
        cfg.sanitize_floats();

        // Capture the on-disk TOML key BEFORE any keyring override below. A
        // hand-edited rotation in config.toml must win over a stale keyring
        // entry — overwriting the in-memory key with the keyring value first
        // (and then migrating THAT) silently discarded the user's edit.
        let toml_key = cfg.llm.api_key.clone();
        let key_from_toml = !toml_key.is_empty();

        // Prefer the keyring for the API key — UNLESS the TOML carries one this
        // load (a fresh paste / hand-edit), which takes precedence and is
        // migrated into the keyring below.
        if !key_from_toml {
            if let Some(kr_key) = crate::secure::load_api_key() {
                cfg.llm.api_key = kr_key;
            }
        }
        // Migrate a TOML-stored key up into the keyring, then scrub it from disk
        // — but ONLY when the key really came from the TOML. Keying off the
        // in-memory value (non-empty after loading from the keyring) made load()
        // rewrite the file on every launch and, after a parse failure that left
        // defaults + a keyring key, persist those defaults over the user's file.
        if key_from_toml {
            // Migrate the TOML key itself (we skipped the keyring override
            // above, so cfg.llm.api_key == toml_key) so a config.toml rotation
            // replaces the old keyring entry instead of being overwritten by it.
            let in_keyring = crate::secure::save_api_key(&toml_key);
            if in_keyring {
                // Scrub from TOML now that keyring has it.
                let _ = cfg.save_inner(true);
            }
        }
        cfg
    }

    pub fn save(&self) -> std::io::Result<()> {
        let in_keyring = crate::secure::save_api_key(&self.llm.api_key);
        self.save_inner(in_keyring)
    }

    fn save_inner(&self, scrub_key: bool) -> std::io::Result<()> {
        let mut snapshot = self.clone();
        if scrub_key {
            snapshot.llm.api_key.clear();
        }
        snapshot.llm.temperature = (snapshot.llm.temperature * 100.0).round() / 100.0;
        let s = toml::to_string_pretty(&snapshot)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
        let path = config_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        // Atomic write: a plain fs::write truncates then streams, so a crash /
        // kill / power-loss mid-write (or two instances interleaving) leaves a
        // truncated, unparseable config. Write a sibling temp file, then rename
        // over the target — rename is atomic on the same filesystem, so a reader
        // always sees either the old or the new complete file. The temp name is
        // per-process so two instances can't clobber each other's temp / make a
        // rename hit ENOENT.
        let tmp = path.with_extension(format!("toml.tmp.{}", std::process::id()));
        if let Err(e) = std::fs::write(&tmp, &s) {
            let _ = std::fs::remove_file(&tmp); // don't leave a half-written temp behind
            return Err(e);
        }
        // Rename replaces the inode, so carry over the target's permission mode
        // (a user may have chmod 600'd config.toml to protect a TOML-stored API
        // key) — otherwise the new file would revert to the default 0644.
        #[cfg(unix)]
        if let Ok(meta) = std::fs::metadata(&path) {
            let _ = std::fs::set_permissions(&tmp, meta.permissions());
        }
        if let Err(e) = std::fs::rename(&tmp, &path) {
            let _ = std::fs::remove_file(&tmp); // don't leave a stray temp behind
            return Err(e);
        }
        Ok(())
    }
}

pub fn config_path() -> PathBuf {
    let base = dirs::config_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("cyber-buddy").join("config.toml")
}

#[cfg(test)]
mod tests {
    use super::*;

    // Renaming/removing a PetStyle variant must NOT nuke the whole config: an
    // old `pet_style` string that no longer matches falls back to the default
    // while every other field is preserved.
    #[test]
    fn unknown_pet_style_preserves_rest_of_config() {
        let toml_str = r#"
            lang = "en-US"
            pet_size = 277.0
            theme_mode = "light"
            pet_style = "kuchipatchi"
        "#;
        let cfg: Config = toml::from_str(toml_str)
            .expect("config must still parse despite an unknown pet_style");
        assert_eq!(cfg.pet_style, PetStyle::default(), "unknown style -> default");
        assert_eq!(cfg.pet_size, 277.0, "other fields must survive");
        assert!(matches!(cfg.theme_mode, ThemeMode::Light));
    }

    #[test]
    fn current_style_names_round_trip() {
        let cfg: Config = toml::from_str(r#"pet_style = "sprout""#).unwrap();
        assert_eq!(cfg.pet_style, PetStyle::Sprout);
    }

    // The documented `mood_override = ""` ("auto") sentinel must NOT fail the
    // whole config parse: an empty value decodes to None and every other field
    // survives. (Regression: previously `""` errored and reset all settings.)
    #[test]
    fn empty_mood_override_means_auto_and_preserves_config() {
        let toml_str = r#"
            lang = "zh-CN"
            pet_size = 251.0
            mood_override = ""

            [llm]
            provider = "openai"
        "#;
        let cfg: Config = toml::from_str(toml_str)
            .expect("empty mood_override must not fail the parse");
        assert_eq!(cfg.mood_override, None, "empty string -> auto (None)");
        assert_eq!(cfg.pet_size, 251.0, "other fields must survive");
        assert!(matches!(cfg.llm.provider, Provider::OpenAiCompat));
    }

    #[test]
    fn valid_mood_override_round_trips() {
        let cfg: Config = toml::from_str(r#"mood_override = "happy""#).unwrap();
        assert_eq!(cfg.mood_override, Some(Mood::Happy));
    }

    #[test]
    fn unknown_mood_override_falls_back_to_auto() {
        // A stale / typo'd mood name degrades to auto instead of nuking config.
        let cfg: Config = toml::from_str(r#"mood_override = "banana""#).unwrap();
        assert_eq!(cfg.mood_override, None, "unknown mood -> auto (None)");
    }

    #[test]
    fn non_finite_floats_are_sanitized() {
        // `nan`/`inf` parse fine from TOML and defeat f32::clamp (NaN passes
        // through), so they must be replaced with defaults on load.
        let toml_str = r#"
            pet_size = nan
            chat_size = [inf, 460.0]
            [llm]
            temperature = nan
        "#;
        let mut cfg: Config = toml::from_str(toml_str).expect("nan/inf must parse");
        assert!(!cfg.pet_size.is_finite(), "precondition: raw value is NaN");
        cfg.sanitize_floats();
        assert_eq!(cfg.pet_size, default_pet_size());
        assert_eq!(cfg.chat_size, default_chat_size());
        assert_eq!(cfg.llm.temperature, default_temperature());
    }

    #[test]
    fn unknown_tama_enum_doesnt_wipe_config() {
        // A stale / typo'd LifeStage or EvolutionPath inside [tama] must NOT fail
        // the whole config parse — the field-level #[serde(default)] only fires on
        // an ABSENT field, not a bad nested value, so without lenient decoders one
        // typo would reset every setting.
        let toml_str = r#"
            pet_size = 222.0
            [tama]
            stage = "Adolescent"
            evolution_path = "Mediocre"
            hunger = 42
        "#;
        let cfg: Config =
            toml::from_str(toml_str).expect("bad tama enum must not fail the parse");
        assert_eq!(cfg.pet_size, 222.0, "other fields survive");
        assert_eq!(cfg.tama.hunger, 42, "valid tama fields survive");
        assert!(matches!(cfg.tama.stage, crate::tamagotchi::LifeStage::Egg));
        assert!(matches!(
            cfg.tama.evolution_path,
            crate::tamagotchi::EvolutionPath::Unknown
        ));
    }

    #[test]
    fn unknown_enum_values_dont_wipe_config() {
        // Stale / renamed enum values for lang / theme_mode / provider must fall
        // back to their defaults rather than failing the whole parse (which
        // load() would turn into a total settings reset).
        let toml_str = r#"
            lang = "ja-JP"
            theme_mode = "midnight"
            pet_size = 188.0

            [llm]
            provider = "cohere"
            model = "keep-me"
        "#;
        let cfg: Config = toml::from_str(toml_str)
            .expect("unknown enum values must not fail the parse");
        assert_eq!(cfg.pet_size, 188.0, "scalar fields survive");
        assert_eq!(cfg.llm.model, "keep-me", "nested fields survive");
        assert!(matches!(cfg.theme_mode, ThemeMode::Dark), "bad theme -> default");
        assert!(matches!(cfg.llm.provider, Provider::Local), "bad provider -> default");
    }
}
