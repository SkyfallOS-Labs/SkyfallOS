use crate::{panel, provider::Config};
#[cfg(target_os = "macos")]
use security_framework::passwords::{
    delete_generic_password, get_generic_password, set_generic_password,
};
use serde::{Deserialize, Serialize};
use tauri::WebviewWindow;

const SERVICE: &str = "dev.skyfall.desktop";
const ACCOUNT: &str = "providers-v1";
const ERROR: &str =
    "Não foi possível acessar as Chaves do macOS. Verifique a autorização do Skyfall.";

#[derive(Serialize, Deserialize)]
pub struct Profile {
    vision: Config,
    speech: Config,
}

fn load() -> Result<Option<Profile>, String> {
    #[cfg(target_os = "macos")]
    match get_generic_password(SERVICE, ACCOUNT) {
        Ok(data) => serde_json::from_slice(&data)
            .map(|profile: Profile| Some(profile.upgraded()))
            .map_err(|_| ERROR.into()),
        Err(e) if e.code() == -25300 => Ok(None),
        Err(_) => Err(ERROR.into()),
    }
    #[cfg(not(target_os = "macos"))]
    Err(ERROR.into())
}

impl Profile {
    fn upgraded(mut self) -> Self {
        if self.speech.model.trim() == "whisper-1" {
            self.speech.model = "gpt-transcribe".into();
        }
        self
    }
    fn reuse_keys(&mut self, old: Self) {
        // Codex and Luna share the OpenAI origin. Keep the original
        // transcription key when vision moves to a different origin.
        let origin = |endpoint: &str| reqwest::Url::parse(endpoint).ok().map(|url| url.origin());
        let previous = origin(&old.vision.endpoint);
        let current = origin(&self.vision.endpoint);
        let same_openai = previous == current && current == origin("https://api.openai.com");
        if self.speech.key.is_empty() && self.speech.endpoint == old.speech.endpoint {
            self.speech.key = if current != previous {
                old.resolve(true)
                    .map(|config| config.key)
                    .unwrap_or_default()
            } else {
                old.speech.key
            };
        }
        if self.vision.key.is_empty()
            && (self.vision.endpoint == old.vision.endpoint || same_openai)
        {
            self.vision.key = old.vision.key;
        }
    }

    fn resolve(&self, speech: bool) -> Result<Config, String> {
        let mut config = if speech {
            self.speech.clone()
        } else {
            self.vision.clone()
        };
        if speech && config.key.is_empty() {
            let origin = self.vision.url()?.origin();
            let url =
                reqwest::Url::parse(&config.endpoint).map_err(|_| "Endereço de voz inválido.")?;
            if url.origin() == origin {
                config.key.clone_from(&self.vision.key)
            }
        }
        config.url()?;
        Ok(config)
    }
}

pub async fn config(speech: bool) -> Result<Config, String> {
    crate::blocking(move || {
        load()?
            .ok_or("Configure a chave nos ajustes.")?
            .resolve(speech)
    })
    .await
}

#[tauri::command]
pub async fn profile(window: WebviewWindow) -> Result<Option<serde_json::Value>, String> {
    panel(&window)?;
    crate::blocking(|| {
        let profile = load()?;
        Ok(profile.map(|p| {
            serde_json::json!({
                "url":p.vision.endpoint,
                "model":p.vision.model,
                "saved":!p.vision.key.is_empty(),
                "speechUrl":p.speech.endpoint,
                "speechModel":p.speech.model,
                "speechSaved":!p.speech.key.is_empty()
            })
        }))
    })
    .await
}

#[tauri::command]
pub async fn save_profile(window: WebviewWindow, mut settings: Profile) -> Result<(), String> {
    panel(&window)?;
    crate::blocking(move || {
        if let Some(old) = load()? {
            settings.reuse_keys(old);
        }
        settings.resolve(false)?;
        settings.resolve(true)?;
        let data = serde_json::to_vec(&settings).map_err(|_| ERROR)?;
        #[cfg(target_os = "macos")]
        set_generic_password(SERVICE, ACCOUNT, &data).map_err(|_| ERROR.to_string())?;
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn forget_profile(window: WebviewWindow) -> Result<(), String> {
    panel(&window)?;
    crate::blocking(|| {
        #[cfg(target_os = "macos")]
        if let Err(e) = delete_generic_password(SERVICE, ACCOUNT) {
            if e.code() != -25300 {
                return Err(ERROR.into());
            }
        }
        Ok(())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn speech_inherits_only_the_same_origin() {
        let vision = Config {
            endpoint: "https://example.com/vision".into(),
            model: "model".into(),
            key: "fixture".into(),
        };
        let speech = Config {
            endpoint: "https://example.com/audio".into(),
            model: "voice".into(),
            key: String::new(),
        };
        let mut profile = Profile { vision, speech };
        assert_eq!(profile.resolve(true).unwrap().key, "fixture");
        profile.speech.endpoint = "https://other.example.com/audio".into();
        assert!(profile.resolve(true).is_err());
    }
    #[test]
    fn switching_provider_keeps_voice_separate() {
        let profile = || Profile {
            vision: Config {
                endpoint: "https://api.openai.com/v1/chat/completions".into(),
                model: "gpt-6-luna".into(),
                key: "fixture".into(),
            },
            speech: Config {
                endpoint: "https://api.openai.com/v1/audio/transcriptions".into(),
                model: "gpt-transcribe".into(),
                key: String::new(),
            },
        };
        let mut next = profile();
        next.vision.key.clear();
        next.vision.endpoint = "https://api.anthropic.com/v1/chat/completions".into();
        next.reuse_keys(profile());
        assert!(next.vision.key.is_empty());
        assert_eq!(next.speech.key, "fixture");
        let mut codex = profile();
        codex.vision.key.clear();
        codex.vision.endpoint = "https://api.openai.com/v1/responses".into();
        codex.reuse_keys(profile());
        assert_eq!(codex.vision.key, "fixture");
    }
    #[test]
    fn old_defaults_upgrade_but_custom_models_stay() {
        let config = |model: &str| Config {
            endpoint: "https://example.com/v1".into(),
            model: model.into(),
            key: "fixture".into(),
        };
        let profile = Profile {
            vision: config("gpt-6.1-terra"),
            speech: config("whisper-1"),
        }
        .upgraded();
        assert_eq!(profile.vision.model, "gpt-6.1-terra");
        assert_eq!(profile.speech.model, "gpt-transcribe");
        let custom = Profile {
            vision: config("my-local-vision"),
            speech: config("whisper-1"),
        }
        .upgraded();
        assert_eq!(custom.vision.model, "my-local-vision");
    }
    #[test]
    #[ignore = "writes a temporary test entry to the macOS keychain"]
    fn keychain_roundtrip() {
        let account = format!("test-{}", std::process::id());
        set_generic_password(SERVICE, &account, b"fixture").unwrap();
        let read = get_generic_password(SERVICE, &account);
        delete_generic_password(SERVICE, &account).unwrap();
        assert_eq!(read.unwrap(), b"fixture");
    }
}
