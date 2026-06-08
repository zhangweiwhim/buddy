use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Lang {
    #[serde(rename = "zh-CN")]
    ZhCn,
    #[serde(rename = "en-US")]
    EnUs,
}

impl Default for Lang {
    fn default() -> Self {
        detect_system()
    }
}

impl Lang {
    pub fn display(self) -> &'static str {
        match self {
            Self::ZhCn => "中文 (简体)",
            Self::EnUs => "English",
        }
    }

    pub fn all() -> &'static [Lang] {
        &[Lang::ZhCn, Lang::EnUs]
    }
}

fn detect_system() -> Lang {
    let lang = std::env::var("LANG")
        .or_else(|_| std::env::var("LC_ALL"))
        .or_else(|_| std::env::var("LC_MESSAGES"))
        .unwrap_or_default()
        .to_lowercase();
    if lang.starts_with("zh")
        || lang.contains(".zh")
        || lang.contains("_cn")
        || lang.contains("_tw")
        || lang.contains("_hk")
        || lang.contains("_sg")
    {
        return Lang::ZhCn;
    }
    Lang::EnUs
}

#[allow(dead_code)]
pub struct Strings {
    pub greeting: &'static str,
    pub thinking: &'static str,
    pub error_network: &'static str,
}

pub static ZH: Strings = Strings {
    greeting: "// 连接已建立 :: 你好!",
    thinking: "// PROCESSING ...",
    error_network: "// ERR :: NETWORK",
};

pub static EN: Strings = Strings {
    greeting: "// LINK ESTABLISHED :: Hello!",
    thinking: "// PROCESSING ...",
    error_network: "// ERR :: NETWORK",
};

pub fn strings(lang: Lang) -> &'static Strings {
    match lang {
        Lang::ZhCn => &ZH,
        Lang::EnUs => &EN,
    }
}
