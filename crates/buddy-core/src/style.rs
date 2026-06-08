use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum PetStyle {
    #[serde(rename = "robot")]
    Robot,
    #[serde(rename = "cat")]
    Cat,
    #[serde(rename = "dog")]
    Dog,
    #[serde(rename = "octopus")]
    Octopus,
    // Original pixel-pet creatures (cute virtual-pet archetypes).
    #[serde(rename = "bean")]
    Bean,
    #[serde(rename = "sprout")]
    Sprout,
    #[serde(rename = "bloom")]
    Bloom,
    #[serde(rename = "cobalt")]
    Cobalt,
    #[serde(rename = "hopper")]
    Hopper,
    #[serde(rename = "onyx")]
    Onyx,
    #[serde(rename = "lumi")]
    Lumi,
    #[serde(rename = "iris")]
    Iris,
    // Other-game pet archetypes (original pixel art, not copied designs).
    #[serde(rename = "slime")]
    Slime,
    #[serde(rename = "dino")]
    Dino,
    #[serde(rename = "ghost")]
    Ghost,
    #[serde(rename = "mushroom")]
    Mushroom,
}

impl Default for PetStyle {
    fn default() -> Self {
        Self::Bean
    }
}

impl PetStyle {
    pub fn all() -> &'static [PetStyle] {
        &[
            Self::Bean, Self::Sprout, Self::Bloom, Self::Cobalt,
            Self::Hopper, Self::Onyx, Self::Lumi, Self::Iris,
            Self::Robot, Self::Cat, Self::Dog, Self::Octopus,
            Self::Slime, Self::Dino, Self::Ghost, Self::Mushroom,
        ]
    }

    pub fn display(self) -> &'static str {
        match self {
            Self::Robot => "Robot",
            Self::Cat => "Cat",
            Self::Dog => "Dog",
            Self::Octopus => "Octopus",
            Self::Bean => "Bean",
            Self::Sprout => "Sprout",
            Self::Bloom => "Bloom",
            Self::Cobalt => "Cobalt",
            Self::Hopper => "Hopper",
            Self::Onyx => "Onyx",
            Self::Lumi => "Lumi",
            Self::Iris => "Iris",
            Self::Slime => "Slime",
            Self::Dino => "Dino",
            Self::Ghost => "Ghost",
            Self::Mushroom => "Mushroom",
        }
    }
}
