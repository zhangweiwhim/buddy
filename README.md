# Cyber Buddy

<p align="center">
  <img src="assets/icons/icon-256.png" width="180" alt="Cyber Buddy" />
</p>

Rust + egui 实现的赛博朋克桌面电子宠物。透明悬浮窗口 + 16 种宠物形态（8 原创像素宠 + 4 经典 + 4 游戏宠）+ 完整的养成系统（喂食 / 游戏 / 清洁 / 看病 / 训练 / 睡眠 / 成长阶段 / 死亡与重生）+ 多会话 LLM 对话（流式）+ 深色 / 浅色双主题 + 系统托盘 + 全局快捷键，原生跨平台。

A cyberpunk desktop virtual pet built with Rust + egui. Transparent floating window with **16 pet styles** (8 original creatures + 4 classic + 4 game-pet originals), a full virtual-pet system (feed / play / clean / medicine / discipline / train / battle / sleep / life stages / evolution / death & rebirth + achievements), multi-session streaming LLM chat, dark/light glassmorphism themes, system tray & global hotkey. Native cross-platform.

---

## ✨ Features

### Virtual Pet

| Feature | Details |
|---------|---------|
| **Hunger & Feeding** | Hunger decays over time (every 3 min); feed meals (+20 hunger) or snacks (+10 happiness) |
| **Happiness & Play** | Happiness decays over time (every 4 min); play to boost (+15 happiness, -1 weight) |
| **Mini-Game** | Classic best-of-5 LEFT/RIGHT guess game (+10 happiness per win, calorie burn) |
| **Poop & Cleaning** | Poop accumulates (every 10 min); clean to remove all |
| **Sickness & Medicine** | Low hunger / too much poop / overweight (>=80) increases sick chance; medicine to cure |
| **Discipline & Praise** | Train when pet calls for attention (+15 discipline); praise pet in good mood (+10 happy, +5 discipline); wrong timing counts as a care mistake |
| **Care Mistakes** | Ignored attention calls > 5 min are tallied; Praise/Scold at the wrong time also counts. The grace clock pauses while the pet sleeps (you can't feed a sleeping pet, so it isn't counted against you) |
| **Sleep & Light** | Light is the master switch (off ⇒ sleep, on ⇒ wake). Stage-based clock schedule auto-flips it at bedtime / wake-time (Baby 19-08, Child 20-08, Teen/Adult 21-08, Senior 18-09); user toggles hold between transitions |
| **Life Stages** | Egg -> Baby -> Child (30 min) -> Teen (3 hr) -> Adult (12 hr) -> Senior (24 hr). The pre-hatch Egg renders as a wobbling pixel-art egg (occasional about-to-hatch shake) instead of the full sprite. Each evolution is celebrated with a heart fountain + chime (including growth that happened while the app was closed) |
| **Evolution Path** | On leaving Baby, locks Good / Average / Bad path based on care mistakes (0 / 1-3 / 4+) |
| **Old-Age Death** | Senior pet dies of natural causes at ~48 h (shortened by 1 h per care mistake) |
| **Death & Rebirth** | Hunger = 0 + sick = sudden death; click [Meal] to hatch the next generation (counter persists) |
| **Status Bars** | Always-visible hunger & happiness bars + weight / age / stage / generation / mistakes / path |
| **Feedback** | Every action shows localized feedback (">> Yum!" / ">> 好吃!") for ~1.8s |
| **Persistence** | Pet state auto-saves every 30s + on every action + on app exit; offline time decay on restart |
| **Mood Integration** | Hungry/unhappy -> Angry; sick -> Shy; sleeping -> Sleepy; happy -> Happy |
| **Ambient Status Overlays** | The always-visible desktop pet shows its state without opening chat: drifting `z z z` while asleep, a blinking `!` bubble when it needs care, a pulsing green medical cross when sick, pixel poop mounds on the ground, and a dimmed sprite + offline cross when departed |
| **Action Particles** | Actions pop matching pixel particles on the pet: falling crumbs on feed, rising music notes on play / mini-game / workout / battle, hearts on cuddle / praise / trick — every state-changing action gets a tactile particle + squash-hop |
| **Interaction Reaction** | Cuddle / feed / play trigger a springy squash-and-stretch hop (volume-preserving, pivots on the feet) so interactions feel tactile on every sprite |
| **Idle Self-talk** | When calm & idle, the pet occasionally murmurs a short cyberpunk status line (`// DATASTREAM STABLE ::`) in a speech bubble |
| **First-touch hints** | A brand-new pet guides itself: the un-hatched egg murmurs `// tap me to hatch ::`, and a freshly hatched pet shows `// dbl-click = chat · click = play` a few times (stops once you open chat) — no manual needed to get started |
| **Lifetime Stats** | Cumulative cuddle / feed / play tallies shown in the Stats panel; persist across rebirth-generations |
| **Achievements** | 8 caretaker milestones (First Cuddle, Gourmand, Playful, Champion, Polymath, Dynasty, Elder, Soulbonded) unlock from lifetime stats / battles / tricks / generations; toast on the pet when earned, counter + names in the Stats panel, persist across rebirths |

### Cross-era digital pet features

A few extra mechanics from the wider digital-pet era are folded into the core loop:

| Feature | Origin | Details |
|---------|--------|---------|
| **Strength training (Drill)** | Battle-pet mechanic | `[💪 Drill]` — workout to raise `strength` (+8, cap 100); costs hunger / happiness / weight. Refuses if hungry / sick / sleeping. |
| **Battle vs CPU** | Battle-pet mechanic | `[⚔ Battle]` — sparring round; opponent strength is 50%–150% of pet's. Win → `bond +5`, win counter +1. Lose → happiness −8, loss counter +1. 20% chance to get hurt regardless of outcome. Requires `strength ≥ 10` and `hunger ≥ 30`. |
| **Bond / Affection meter** | Affection mechanic | Long-term affection separate from short-term happiness. Default 30, grows with `[🤗 Pet]` (+5), Battle wins, and learned tricks. |
| **Pet / Cuddle** | Affection mechanic | `[🤗 Pet]` — gentle cuddle. +5 bond unconditionally; +3 happiness if pet is awake. Doesn't disturb sleep. Rate-limited to ~1 / 1.5 s (button + pet-click share one cooldown) so bond can't be farmed. |
| **Trick teaching** | Training mechanic | `[🎓 Trick]` — teach the next unknown trick from {sit, shake, roll over, speak, spin, fetch, dance, high-five}. Requires `discipline ≥ 30`; costs 5 discipline, gains 3 bond. Persisted across sessions and across rebirth-generations. |
| **Battle record** | Battle-pet mechanic | `battle_wins` / `battle_losses` counters shown in Stats panel; persist across rebirth-generations (like tricks), so the Champion badge accrues over the whole caretaker history. |

Action buttons below the pet: **[Meal] [Snack] [Play] [Game] [Clean] [Med] [Train] [Praise] [🤗 Pet] [💪 Drill] [⚔ Battle] [🎓 Trick] [Light] [Stats]**

### Pet Styles (16 total)

| Style | Origin | Visual |
|-------|--------|--------|
| Bean | Cyber Buddy original | Round bean body, triangular ears, small hands |
| Sprout | Cyber Buddy original | Round body, big mouth, foodie |
| Bloom | Cyber Buddy original | Curly swirl on head, big eyes, blush |
| Cobalt | Cyber Buddy original | Simple round body, large eyes |
| Hopper | Cyber Buddy original | Long bunny ears, eyelashes, blush |
| Onyx | Cyber Buddy original | Cool dark body, hair tuft, white gloves |
| Lumi | Cyber Buddy original | Idol-style, heart crest, sparkly eyes |
| Iris | Cyber Buddy original | Flower-petal crown, leaf hands |
| Robot | Classic archetype | Antenna LED, scan lines, glitch effects |
| Cat | Classic archetype | Triangle ears, whiskers, blush, breathing animation |
| Dog | Classic archetype | Floppy ears, big nose, tail wag, ball fetch |
| Octopus | Classic archetype | Dome head, 8 tentacles, ink splash |
| Slime | Game-pet archetype | RPG teardrop body, wide smile |
| Dino | Game-pet archetype | Hatchling dinosaur, back spikes, tail |
| Ghost | Game-pet archetype | Floating spirit, wavy hem, open mouth |
| Mushroom | Game-pet archetype | Spotted cap, little face on the stem |

All styles share the same 16x16 pixel art engine with 3-frame animation (idle / walk / blink) and dynamic mood coloring.

### Desktop & Interaction

- Transparent borderless always-on-top window, adjustable pet size (130-320px)
- 10 moods: Idle / Happy / Sleepy / Thinking / Talking / Curious / Perched / Shy / Excited / Angry
- Pupil tracking, poke interactions (eye blink, mouth yawn, tentacle retract)
- Style-specific animations (dog tail wag + ball fetch, octopus ink splash, cat breathing, robot glitch)
- Festival ambience: confetti on Birthday / Chinese New Year, drifting snow at Christmas, plus a festive greeting in the pet's speech bubble (toggle via `festival_overlay`)
- Edge snap + Peek mode (auto-hide at screen edge) + Desktop wander

### Chat & LLM

- Double-click pet to open chat; streaming LLM response with typewriter SFX
- Multi-persona system: each session can bind a different persona (icon + name + system prompt)
- Multi-session + SQLite persistence + cross-session search + session pinning + session tagging
- Auto-naming sessions via LLM after first exchange
- Markdown rendering with **syntax-highlighted code blocks + built-in copy button**
- Message fade-in animation, copy / regenerate / delete per message
- **Multiline input** (Shift+Enter for newline, Enter to send)
- **Drag & drop files** into chat to send as code-fenced text
- Export session as Markdown

### LLM Backend

- OpenAI compatible + Anthropic Claude; 6 built-in presets (OpenAI / Anthropic / DeepSeek / Moonshot / Zhipu / Ollama)
- API key encrypted via OS keyring (macOS Keychain / Windows Credential Manager / Linux Secret Service)
- **Test connection** button (Settings → LLM) — verifies key / base URL / model before you chat
- Friendly, localized errors on failure (rejected key / wrong model / rate-limited / offline) instead of raw HTTP codes; a first-message hint points new users to Settings when no key is set
- SSE streaming

### Theme & UI

- **Dark / Light glassmorphism themes** with instant switching in Settings
- Dark: deep navy with soft periwinkle/rose/amber accents
- Light: cool blue-gray with strong contrast for readability
- All colors are theme-aware (buttons, bubbles, borders, status bars adapt automatically)
- Monospace typography throughout

### System Integration

- System tray with mood-colored icon + tooltip
- Global hotkey (default Cmd+Shift+B / Ctrl+Shift+B, rebindable)
- Auto-start on login (LaunchAgent / Windows Run / Linux .desktop)
- Edge snap (Shift+drag to bypass) + Peek mode
- Desktop wander (random roaming after 45s idle)
- Sound effects (click / send / streaming typewriter / reply done)
- TTS read-aloud of AI replies (macOS `say` / Windows SAPI / Linux spd-say)

### Other

- Chinese / English UI, auto-detect from `$LANG`, runtime switchable
- Settings panel: Appearance / LLM / Persona / Behavior / About
- Config import / export (API key excluded, stays in keyring)
- FPS control (slider + auto mode restore button) for low-power devices
- Kiosk mode (`--kiosk`) for fullscreen embedded displays
- Cross-platform: macOS / Windows / Linux / Raspberry Pi (aarch64 / armv7)

---

## Controls

| Action | Effect |
|--------|--------|
| **Double-click pet** | Toggle chat panel |
| **Drag** | Move window (auto-snaps to edges) |
| **Shift + Drag** | Move without edge snap |
| **Hover** | Show feet + Curious mood |
| **Click pet** | Cuddle — gentle affection (`bond`/happiness) boost with a floating heart; rate-limited to ~1 / 1.5 s. Clicking an un-hatched **Egg** hatches it |
| **Esc** | Close chat; if already closed, quit |
| **Enter** | Send message (in chat input) |
| **Shift + Enter** | New line (in chat input) |
| **Cmd+Shift+B** (macOS) / **Ctrl+Shift+B** | Global show/hide (rebindable) |
| **Chat panel resize handle** | Drag bottom-right corner |
| **Tray menu** | Show/hide, Settings, Quit |
| **Pet care buttons** | [Meal] [Snack] [Play] [Game] [Clean] [Med] [Train] [Praise] [Light] [Stats] |
| **Drop file onto chat** | Paste file contents as code block |

---

## Moods

| Mood | Trigger | Visual |
|------|---------|--------|
| Happy | Recent interaction / happiness > 70 | Mint tint + gentle twinkling sparkles |
| Idle | Default | Large rect eyes + occasional blink |
| Sleepy | Idle > 3 min / pet sleeping | Closed line eyes + floating `Z` |
| Thinking | Chat open, not typing | Yellow squint + blinking `?` |
| Talking | Input active / typing | Mouth equalizer animation |
| Curious | Mouse hovering pet | Cyan tint + bobbing `?` thought bubble |
| Perched | Window at screen edge | Purple tint + closed eyes + `~` |
| Shy | Pet is sick / manual lock | Pink tint + half-moon eyes + `w` mouth + blush |
| Excited | Manual lock | Orange tint + lively orbiting sparkles |
| Angry | Hunger < 20 or happiness < 20 / manual lock | Red tint + pulsing anger starburst (+ blinking `!` when neglected) |

---

## Project Layout

Cargo workspace with 3 crates:

```
buddy/
├── Cargo.toml                  # workspace root
├── crates/buddy-core/          # Shared core (no GUI deps)
│   └── src/
│       ├── mood.rs             # Mood enum + RGB colors
│       ├── style.rs            # PetStyle enum (16 variants)
│       ├── sprites.rs          # 16x16 pixel art data (24 sprites)
│       ├── festival.rs         # Holiday detection
│       ├── i18n.rs             # Lang enum + system language detect
│       └── llm_types.rs        # Role / ChatMessage / LlmChunk
│
├── crates/buddy-desktop/       # Desktop app (egui)
│   └── src/
│       ├── main.rs             # Window, edge snap, wander, peek, kiosk, tama UI
│       ├── pet.rs              # 8-style egui rendering + MoodColors
│       ├── chat.rs             # Chat panel, search, settings, persona, tags
│       ├── tamagotchi.rs       # virtual-pet game logic (stats, decay, actions, stages)
│       ├── config.rs           # TOML persistence + TamaState + ThemeMode
│       ├── theme.rs            # Dark/Light glassmorphism, dynamic color functions
│       ├── llm.rs              # SSE streaming HTTP (ureq)
│       ├── store.rs            # SQLite (sessions, messages, personas, tags)
│       ├── i18n.rs             # ZH/EN string tables (150+ entries)
│       └── ...                 # tray, hotkey, secure, sounds, tts, wander, peek
│
└── crates/buddy-esp/           # ESP32 version (embedded-graphics)
    └── src/
        ├── main.rs             # ESP-IDF entry + native simulator
        ├── pet_render.rs       # Pixel art rendering (ST7789 / SSD1306)
        └── hw.rs               # Hardware init (SPI display / buttons)
```

---

## Quick Start

Requires Rust 1.75+ ([rustup.rs](https://rustup.rs)).

```bash
git clone <repo>
cd buddy
cargo run --release -p cyber-buddy       # Desktop
cargo run -p buddy-esp                    # ESP32 simulator
```

First build takes 1-2 minutes (SQLite bundled + syntect syntax highlighting + CJK font scan).

---

## Build

### macOS / Linux

```bash
./scripts/build.sh              # Current platform
./scripts/build.sh mac          # macOS .app bundle
./scripts/build.sh dmg          # macOS .app + .dmg installer
./scripts/build.sh linux
./scripts/build.sh win          # Cross-compile Windows (needs mingw-w64)
./scripts/build.sh arm64        # Cross-compile aarch64 (RPi 4/5, Jetson)
./scripts/build.sh armv7        # Cross-compile armv7 (RPi 3, Orange Pi)
./scripts/build.sh all          # All platforms
./scripts/build.sh list         # Show all targets + commands
```

### Windows

```powershell
.\scripts\build.ps1 win
```

### ESP32

```bash
cargo install espup && espup install && . ~/export-esp.sh
./scripts/build.sh esp32                  # ESP32-S3 (recommended)
./scripts/build.sh esp-flash              # Build + flash
cargo run -p buddy-esp                    # ASCII simulator (no hardware needed)
```

### Cargo Features

| Feature    | Default | Description |
|------------|---------|-------------|
| `desktop`  | on      | All desktop features (tray, hotkey, autostart, keyring, audio, dialogs) |
| `tray`     | on      | System tray icon |
| `hotkey`   | on      | Global hotkey |
| `autostart`| on      | Launch on login |
| `keyring`  | on      | OS keychain for API key |
| `audio`    | on      | Sound effects (rodio) |
| `dialogs`  | on      | Native file dialogs (rfd) |
| `embedded` | off     | Slim build for headless ARM |

---

## LLM Setup

Settings -> **LLM** tab.

| Preset | Base URL | Default Model |
|--------|----------|---------------|
| OpenAI | `https://api.openai.com` | `gpt-4o-mini` |
| Anthropic | `https://api.anthropic.com` | `claude-haiku-4-5` |
| DeepSeek | `https://api.deepseek.com` | `deepseek-chat` |
| Moonshot | `https://api.moonshot.cn` | `moonshot-v1-8k` |
| Zhipu GLM | `https://open.bigmodel.cn/api/paas` | `glm-4-flash` |
| Ollama | `http://localhost:11434` | `llama3.2` |

Any OpenAI-compatible service works: select **OpenAI compatible** + fill Base URL + Model.

---

## Config

| Platform | Path |
|----------|------|
| macOS | `~/Library/Application Support/cyber-buddy/config.toml` |
| Linux | `~/.config/cyber-buddy/config.toml` |
| Windows | `%APPDATA%\cyber-buddy\config.toml` |

Same directory contains `sessions.db` (SQLite: sessions, messages, personas).

```toml
lang = "zh-CN"
pet_style = "bean"        # bean | sprout | bloom | cobalt | hopper | onyx | lumi | iris | robot | cat | dog | octopus | slime | dino | ghost | mushroom
theme_mode = "dark"       # dark | light
pet_size = 200.0
enable_snap = true
enable_wander = false
enable_peek = false
enable_sound = true
enable_tts = false
target_fps = 0            # 0 = auto (30); or explicit 10-60
hotkey = "super+shift+KeyB"
festival_overlay = true
mood_override = ""        # empty = auto; or: happy, sleepy, shy, excited, angry, etc.

[pet]
name = ""
persona = ""
birthday = ""             # "MM-DD" e.g. "06-15"; shows party hat on that day

[llm]
provider = "openai"       # local | openai | anthropic
base_url = "https://api.deepseek.com"
model = "deepseek-chat"
temperature = 0.7
history_limit = 20

[tama]
hunger = 50
happiness = 50
discipline = 0
weight = 20
poop_count = 0
sick = false
sleeping = false
alive = true
stage = "Baby"
light_on = true
# born_at, last_tick, age_minutes managed automatically
```

---

## Tech Stack

| Crate | Platform | Purpose |
|-------|----------|---------|
| eframe / egui 0.29 | Desktop | Immediate-mode GUI + transparent window |
| egui_commonmark 0.18 | Desktop | Markdown + syntax highlighting (syntect) |
| tray-icon 0.19 | Desktop | System tray (feature-gated) |
| global-hotkey 0.6 | Desktop | Global hotkey (feature-gated) |
| rusqlite 0.32 (bundled) | Desktop | Session / message / persona persistence |
| ureq 2 | Desktop | HTTP + SSE streaming |
| rodio 0.19 | Desktop | Sound effects (feature-gated) |
| esp-idf-hal / esp-idf-svc | ESP32 | ESP-IDF Rust HAL |
| embedded-graphics 0.8 | ESP32 | Pixel art rendering |
| buddy-core | Shared | Mood / PetStyle / Sprites / Festival / i18n / LLM types |

Fonts: system CJK (PingFang / msyh / Noto), auto-detected. No bundled font files.

---

## Known Issues

- macOS tray menu may need a click to focus on first appearance
- Cross-compiling to Windows from macOS requires mingw-w64 for `ring` (rustls)
- Linux tray needs GTK3: `apt install libgtk-3-dev`
- Multi-monitor: edge snap/peek may be imprecise on secondary displays (egui limitation)

---

## License

MIT
