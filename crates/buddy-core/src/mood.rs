use serde::{Deserialize, Serialize};

pub type Rgb = (u8, u8, u8);

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Mood {
    #[serde(rename = "idle")]
    Idle,
    #[serde(rename = "happy")]
    Happy,
    #[serde(rename = "sleepy")]
    Sleepy,
    #[serde(rename = "thinking")]
    Thinking,
    #[serde(rename = "talking")]
    Talking,
    #[serde(rename = "curious")]
    Curious,
    #[serde(rename = "perched")]
    Perched,
    #[serde(rename = "shy")]
    Shy,
    #[serde(rename = "excited")]
    Excited,
    #[serde(rename = "angry")]
    Angry,
}

impl Mood {
    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            Self::Idle => "ONLINE",
            Self::Happy => "MOOD :: HAPPY",
            Self::Sleepy => "MOOD :: ZZZ",
            Self::Thinking => "MOOD :: PROC",
            Self::Talking => "MOOD :: LINK",
            Self::Curious => "MOOD :: SCAN",
            Self::Perched => "MOOD :: PERCHED",
            Self::Shy => "MOOD :: SHY",
            Self::Excited => "MOOD :: HYPE",
            Self::Angry => "MOOD :: RAGE",
        }
    }

    pub fn primary_rgb(self) -> Rgb {
        match self {
            Self::Idle | Self::Talking => (0, 255, 255),
            Self::Happy => (80, 255, 200),
            Self::Sleepy => (130, 100, 220),
            Self::Thinking => (255, 255, 0),
            Self::Curious => (120, 200, 255),
            Self::Perched => (160, 130, 240),
            Self::Shy => (255, 170, 210),
            Self::Excited => (255, 200, 120),
            Self::Angry => (255, 90, 90),
        }
    }

    pub fn accent_rgb(self) -> Rgb {
        match self {
            Self::Sleepy | Self::Perched => (100, 80, 200),
            Self::Happy => (255, 130, 220),
            Self::Shy => (255, 110, 180),
            Self::Excited => (255, 90, 220),
            Self::Angry => (180, 30, 40),
            _ => (255, 0, 255),
        }
    }

    pub fn all_user_selectable() -> &'static [Mood] {
        &[
            Self::Idle,
            Self::Happy,
            Self::Curious,
            Self::Thinking,
            Self::Sleepy,
            Self::Shy,
            Self::Excited,
            Self::Angry,
        ]
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::Idle => "Idle",
            Self::Happy => "Happy",
            Self::Sleepy => "Sleepy",
            Self::Thinking => "Thinking",
            Self::Talking => "Talking",
            Self::Curious => "Curious",
            Self::Perched => "Perched",
            Self::Shy => "Shy",
            Self::Excited => "Excited",
            Self::Angry => "Angry",
        }
    }
}
