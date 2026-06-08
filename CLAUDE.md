# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project

赛博朋克桌面/嵌入式电子宠物 — Cargo workspace，3 个 crate：
- **buddy-core**：跨平台共享类型（Mood / PetStyle / Sprites / Festival / i18n / LLM types）
- **buddy-desktop (cyber-buddy)**：Rust + egui (eframe 0.29) 桌面 GUI，macOS / Windows / Linux / RPi
- **buddy-esp**：ESP32 嵌入式版，embedded-graphics + SPI 显示屏

桌面版：透明无边框窗口悬浮桌面，16 种宠物形态（8 原创像素宠 + 4 经典 + 4 游戏宠原创演绎），复古像素画 sprite 渲染，电子宠物养成系统，多会话 LLM 对话（流式）+ persona 系统 + SQLite 持久化 + 系统托盘 + 全局快捷键 + 桌面漫游 / 贴边半隐藏 + Kiosk 模式 + 明暗主题。
ESP32 版：复古 8-bit 16×16 像素画宠物 (8px/block) + 3帧动画 + 按钮交互。

## 常用命令 / Commands

```bash
cargo build --workspace                        # 全 workspace 编译，零 warning 是标准
cargo build -p cyber-buddy --release           # 桌面版 release
cargo run -p buddy-esp                         # ESP32 模拟器 (ASCII 像素画)
./target/release/cyber-buddy                   # 运行（窗口模式）
./target/release/cyber-buddy --kiosk           # Kiosk 全屏模式
./target/release/cyber-buddy --fps 15          # 低帧率省电

./scripts/build.sh                             # 当前平台一键编译
./scripts/build.sh list                        # 查看所有目标 + cargo 命令
./scripts/build.sh esp-flash esp32s3           # 一键编译+烧录 ESP32

cargo run -p cyber-buddy --example gen_icons   # SVG → 多分辨率 PNG + ICO
cargo run -p buddy-esp                         # ESP32 本机模拟
```

烟测套路（每次主要改动后）：
```bash
cargo build -p cyber-buddy --release && ./target/release/cyber-buddy > /tmp/buddy.log 2>&1 &
APP_PID=$!; sleep 6
kill -0 $APP_PID 2>/dev/null && echo "OK" || echo "ERR"
kill $APP_PID 2>/dev/null
cat /tmp/buddy.log    # 日志应为空
```

## 架构 / Big-Picture Architecture

**Cargo workspace，3 crate**，按硬件平台拆分：

```
crates/buddy-core/    跨平台共享（无 GUI 依赖）
  mood.rs             Mood 枚举（10 变体）+ primary_rgb / accent_rgb（返回 (u8,u8,u8)）
  style.rs            PetStyle 枚举（16 变体：8 原创像素宠 + 4 经典 + 4 游戏宠）
  sprites.rs          复古 8-bit 16×16 像素画 sprite 数据（所有 style × 动画帧）
  festival.rs         节日检测（纯日期逻辑，feature-gated "festival"）
  i18n.rs             Lang 枚举 + 系统语言检测
  llm_types.rs        Role / ChatMessage / LlmChunk

crates/buddy-desktop/ 桌面版（egui，feature-gated 可选组件）
  main.rs             窗口 / 入口 / 主循环 / kiosk 模式 / --fps 帧率控制
  pet.rs              16 种 PetStyle sprite 渲染 + MoodColors trait（Color32 版）
  chat.rs             对话面板 + 设置 5 tabs + persona switcher
  store.rs            SQLite 持久化
  llm.rs              SSE 流式（ureq HTTP）
  config.rs           TOML 持久化 + 预设 + ThemeMode
  tamagotchi.rs       电子宠物养成系统（hunger/happiness/生长阶段/生病/睡眠）
  tray.rs             托盘 (feature: tray)
  hotkey.rs           全局快捷键 (feature: hotkey)
  startup.rs          开机自启动 (feature: autostart)
  sounds.rs           音效 (feature: audio)
  secure.rs           keyring (feature: keyring)
  tts.rs              文字转语音（跨平台 spawn_speaker）
  wander.rs           桌面漫游
  peek.rs             贴边半隐藏
  theme.rs            明暗主题切换 + 加载系统 CJK 字体 + 配色常量
  festival.rs         节日覆盖（桥接 buddy-core::festival）
  i18n.rs             中/英字符串表（静态 const ZH/EN + Strings struct）

crates/buddy-esp/     ESP32 版（embedded-graphics）
  main.rs             ESP-IDF 入口 + 本机 ASCII 模拟器
  pet_render.rs       像素画宠物渲染（ST7789 / SSD1306）
  hw.rs               硬件初始化（SPI display / buttons）
```

**关键数据流**：
- 用户输入消息 → `chat::send_message` → push user msg + write DB → `dispatch_to_llm` → 后台线程 `llm::stream_*` → SSE chunks 通过 mpsc 回传 → `chat::drain` 每帧拉取 → 追加到 pending message → `Done` 时 LLM 调 `complete_sync` 自动命名会话
- LLM 调用前 `build_full_system_prompt(config, persona_prompt)` 拼接：`pet.name + pet.persona + 当前会话 persona.system_prompt`
- 后台线程统一模式：spawn → 工作完通过 mpsc 推 + `ctx.request_repaint()` 唤醒 UI 主循环
- Mood 由 `main::detect_mood(hover, perched)` 每帧推断，优先级：
  1. 死亡（dead → Sleepy；死亡叉另绘，**不被任何东西覆盖**）
  2. mood_override 配置（手动锁定情绪：**压过 自动睡眠/生病**；Talking 仍可覆盖）
  3. 自动 tama 状态（sleeping → Sleepy，sick → Shy）—— 仅在无 override 时
  4. 对话状态（talking → Talking，chat_open → Thinking）
  5. 交互状态（hover → Curious，perched → Perched）
  6. 电子宠物数值（hunger/happiness < 20 → Angry，happiness > 70 → Happy）
  7. 空闲时间（< 8s → Happy，> 180s → Sleepy，else → Idle）
  - 锁定 mood 时，被动的睡眠「z z z」动画随之抑制（`pet.sleeping` 加 `mood_override` 门控），但 sick 叉 / 注意「!」/ 便便等**可操作护理提示仍显示**

**配置层级**：
- `~/.config/cyber-buddy/config.toml` — 设置 + 窗口位置 + 大小 + 启用项
- `~/.config/cyber-buddy/sessions.db` — 会话 / 消息 / personas（SQLite WAL）
- OS keyring — API key 单独存（导出 toml 不带）

## 代码约定 / Conventions

### 添加一个新功能（典型流程）
1. `config.rs` 加 field + `default_*()` + 默认值（用 `#[serde(default = "fn")]`）
2. `i18n.rs` 中 `Strings` struct 加字段；ZH / EN 两个 const 各加一行
3. 实现侧（pet.rs / chat.rs / 新模块）写逻辑
4. 跨模块加 wiring（main.rs 传引用，chat.rs 加 UI）
5. `cargo build` 必须零 warning（用 `#[allow(dead_code)]` + 注释 保留预留 API）
6. release 烟测 5-7s 验证启动不崩

### 后台异步任务
不要在 UI 线程做阻塞 I/O。模式固定：
```rust
let (tx, rx) = std::sync::mpsc::channel();
let ctx_clone = ctx.clone();
std::thread::spawn(move || {
    let result = do_work();
    let _ = tx.send(result);
    ctx_clone.request_repaint();   // 必须唤醒 UI 循环
});
self.pending_rx = Some(rx);
// 每帧 try_recv()
```

### SQLite schema migration
不要硬升级 schema。检查列是否存在再 ALTER：
```rust
let has_col: i64 = conn.query_row(
    "SELECT COUNT(*) FROM pragma_table_info('sessions') WHERE name = 'foo'",
    [], |row| row.get(0),
).unwrap_or(1);
if has_col == 0 {
    conn.execute("ALTER TABLE sessions ADD COLUMN foo TEXT", [])?;
}
```

### 跨平台代码
单文件内用 `#[cfg(target_os = "macos")]` 分支，不要拆模块。例子见 `theme::candidates()`、`tts::spawn_speaker()`、`chat::reveal_in_file_manager()`。

### 写盘节流
任何高频触发的写盘要 debounce：
- 窗口位置：稳定 280ms 后写（`track_position`）
- ViewportCommand::InnerSize：80ms 节流（`last_resize_at`）
- 配置整体保存：用户主动点 "保存" 按钮

### Dead code 处理
**不删** 暴露的 API。加 `#[allow(dead_code)]` + 一行注释说明保留原因（"reserved for future X"、"kept for accessibility/debug overlays"）。

### 视觉风格
所有 UI 文字 / pet 绘制必须保持赛博朋克 monospace 风格：
- 颜色用 `theme::accent()` / `accent_secondary()` / `accent_tertiary()` 函数（自动适配明暗主题）
- 静态常量：`theme::NEON_CYAN / NEON_MAGENTA / NEON_YELLOW`（暗色）+ `NEON_*_LIGHT`（亮色）
- 背景：`theme::bg()` / `bg_deeper()` / `bg_panel()`（自动明暗切换）
- 字体优先 `FontId::monospace(size)`
- 命令行风文本（"// LINK ESTABLISHED ::"），重要单词 ALLCAPS

### 可用性 / 上手约定 (2C — 让陌生用户能直接用)
面向消费者，**不能假设用户读过文档**。改 UX 时守住这些：
- **首次上手提示走 quip 系统**：蛋 → `hint_hatch`（"戳我孵化"），刚孵化 → `hint_interact`（"双击=聊天·单击=陪玩"），用 `main.App.interact_hints_left` 限次、`chat_open` 后清零，别骚扰老用户。蛋/死宠等"沉默"态要给出可发现的下一步
- **无 LLM key 优雅降级**：未配置 → `chat::canned_reply` 本地回复 + 首条消息一次性 `no_api_hint` 引导 + Settings「测试连接」按钮（后台线程探活，结果存 `test_msg: Option<(bool, String)>`，颜色用 bool 不要比字符串）
- **错误必须本地化 + 可行动**：LLM 失败走 `chat::friendly_llm_error`，按 HTTP 状态码分类（401/403→key，400/404/422→模型/URL，408/429→重试，5xx→服务端，无 HTTP 码→网络）；加新错误类别同步 ZH/EN
- **所有面向用户字符串双语**（i18n `Strings` struct + ZH/EN 两个 const）；图标/emoji 之外不留硬编码英文
- **死亡/蛋等特殊态的 overlay 要分清**：`pet.is_egg`（alive 且未孵化）≠ `!alive`（已离世）；离线叉只画给死宠（见 `pet::show` 的 overlay 分支）

### Feature flags
`default = ["desktop"]`，desktop 包含全部可选组件：
- `tray` — 系统托盘（dep: tray-icon）
- `hotkey` — 全局快捷键（dep: global-hotkey）
- `autostart` — 开机自启动（dep: auto-launch）
- `keyring` — OS keyring 安全存储 API key（dep: keyring）
- `audio` — 音效播放（dep: rodio）
- `dialogs` — 原生文件对话框（dep: rfd）
- `embedded` — 嵌入式标记（无额外 dep）

## 关键数据结构 / Key Types

- `buddy_core::Mood` — 10 个变体（Idle / Happy / Sleepy / Thinking / Talking / Curious / Perched / Shy / Excited / Angry），有 `primary_rgb()` / `accent_rgb()` / `label()` / `short_label()` / `all_user_selectable()` 方法
- `buddy_core::PetStyle` — 16 个变体；默认 Bean。Serde rename 用 lowercase
  - 原创像素宠：Bean / Sprout / Bloom / Cobalt / Hopper / Onyx / Lumi / Iris
  - 经典系：Robot / Cat / Dog / Octopus
  - 游戏宠（原创像素演绎）：Slime / Dino / Ghost / Mushroom
  - 加新 style 要同步 3 处穷尽点：style.rs(enum+all+display) / sprites.rs(3 帧数据+sprite_for) / pet.rs(label)。buddy-esp 的 `next_style` 现在从 `PetStyle::all()` 派生，无需再手改
- `buddy_core::sprites` — 16×16 像素画 sprite 数据，颜色索引（0=透明, 1=primary, 2=accent, 3=outline, 4=highlight, 5=special）。`sprite_for(style, anim)` 返回 `&Sprite`，`pick_frame(frame_num)` 返回 `AnimFrame`（Idle / Walk / Blink）
- `pet::Pet` — `{ start, talking, mood, name, style, fade, festival }`。渲染基于 sprite 块：`px = (available_size / 16.0).floor()` 计算像素块大小，逐行逐列绘制带 fade 透明度的色块 + 复古砖地板
- `pet::MoodColors` trait — 为 `Mood` 提供 `primary() -> Color32` / `accent() -> Color32`，颜色随 theme mode 通过 `theme::accent()` 系列函数切换
- `chat::Mode` — Chat / Settings / Search
- `chat::SettingsTab` — Appearance / Llm / Persona / Behavior / About
- `chat::Message` — `{ from_user, text, greeting, pending, created_at, appeared_at }`
- `store::SessionMeta` — `{ id, title, created_at, updated_at, persona_id, pinned, tag }`
- `store::Persona` — `{ id, name, system_prompt, icon }`
- `llm::LlmChunk` — Delta / Done / Err（流式三态）
- `config::ThemeMode` — Dark / Light（默认 Dark）
- `config::Config` — 21 个字段，含 `mood_override: Option<Mood>` / `target_fps: u32` / `kiosk: bool` / `theme_mode: ThemeMode` / `tama: TamaState`
- `tamagotchi::TamaState` — base 字段: hunger / happiness / discipline / weight / poop_count / sick / sleeping / alive / stage(LifeStage) / age_minutes / born_at / last_tick / light_on / attention_call / refused_food; extended care/lifecycle: care_mistakes / generation / evolution_path / sleep_schedule_enabled / attention_started_at / attention_penalty_applied / died_of_old_age / last_schedule_in_sleep; cross-era: strength / bond / battle_wins / battle_losses / tricks
- `tamagotchi::TamaAction` — Feed(Meal|Snack) / Play / PlayGame / MiniGameGuess(Left|Right) / MiniGameQuit / Clean / Medicine / Discipline / Praise / Workout / Battle / Pet / Trick / ToggleLight / ViewStatus
- `tamagotchi::LifeStage` — Egg / Baby / Child / Teen / Adult / Senior
- `tamagotchi::EvolutionPath` — Unknown / Good / Average / Bad (locked at first Baby→non-Baby transition based on care_mistakes 0 / 1-3 / 4+)

## 已知陷阱 / Gotchas

- **egui `ui.set_max_width()` 不是硬限制**。要严格控制 child 宽度用 `ui.allocate_ui_with_layout(vec2(w, 0.0), ...)`，并设 `ui.style_mut().wrap_mode = Some(TextWrapMode::Wrap)`（见 `chat::render_message`）
- **`ViewportCommand::OuterPosition` 是异步**。下一帧 `outer_rect` 还是旧值。强制 reposition 后要 settle 500ms 才能可靠重新 sample（见 `main::ensure_window_visible`）
- **egui 不暴露 monitor 在虚拟桌面中的偏移**。`monitor_size` 只是当前 monitor 的尺寸，所以 edge snap / peek 在副屏不准；当前实现 best-effort，跨屏拖动用 `gap >= 0` gate 防止误吸（见 `main::maybe_snap_edges`）
- **`CommonMarkViewer` 不严格尊重 `set_max_width`**。必须套 `allocate_ui_with_layout` + 强制 wrap mode 才能让 markdown 段落不溢出气泡
- **首帧 `outer_rect` 可能是 None**。逻辑要 fallback / 跳过，不能 panic
- **AutoLaunchBuilder 跨平台 API 不一致**（macOS 多一个 bool 参数）。用 `AutoLaunchBuilder::new().set_app_name(...).set_app_path(...).build()` 屏蔽差异
- **rusqlite `bundled` feature 必须**，否则 Windows 编译要 system sqlite 不便
- **egui 0.29 ComboBox API 是 `from_id_salt`**，不是老的 `from_id_source`
- **sprite 渲染中 `px` 必须 >= 1.0**。`pet::show` 用 `.max(1.0)` 守卫防止零尺寸 block
- **电子宠物状态影响 mood**。`detect_mood` 先查 dead（最高，不可覆盖），再查 `mood_override`（手动锁定，压过 自动睡眠/生病），无 override 时才落到自动 sleeping/sick，最后走正常优先级。修改 mood 逻辑时要注意：override 现在**高于** sleeping/sick，且会门控 `pet.sleeping` 的 z z z 动画
- **`tick()` 衰减用「每通道内存累加器」**。每帧把 `state.last_tick` 推进到 `now`，再把 elapsed 累进各通道（hunger/happy/poop/sick）各自的内存累加器（`Tamagotchi.{hunger,happy,poop,sick}_acc`），每满一个间隔触发一次。**不要**回退成"按四通道里最大已消耗量推进 last_tick"——那会让最快的 180s hunger 通道不断重锚 last_tick，连续前台运行时 happiness/poop/sick 永远到不了阈值（核心养成循环失效）。回归测试见 `tamagotchi::tests::slow_channel_accumulates_across_short_ticks`
- **戳/喂等动作的副作用收口在 `do_action`**。`Pet`（爱抚）有 1.5s 冷却（`last_pet_at`，内存）防止点按钮刷 bond / lifetime_cuddles；sprite 点击和 `[Pet]` 按钮两条路径都走 `do_action`，冷却只此一处
- **rebirth 保留跨世代进度**：`do_action` 在 `!alive` 时喂 Meal 孵化下一代，保留 lifetime_cuddles/feeds/plays + achievements + **tricks + battle_wins/losses**；重置 strength/bond 等当代身体值

## 测试 / Verify

少量单元测试（`tamagotchi.rs` + `chat.rs`），覆盖最易回归的纯逻辑。验收靠五条：
1. `cargo build --workspace` 必须**零 warning**（包含 buddy-core + cyber-buddy + buddy-esp）
2. `cargo build -p cyber-buddy --no-default-features` 也必须零 warning
3. `cargo test -p cyber-buddy` 全绿（衰减累加器 / rebirth 进度保留 / LifeStage rank / pet 形变 / LLM 错误分类）
4. `cargo build -p cyber-buddy --release && ./target/release/cyber-buddy` 后台跑 5-7 秒，进程仍活 + stderr/stdout 空 = OK
5. `cargo run -p buddy-esp` 模拟器能正常输出

UI / 视觉变化需要人工跑应用、切 style、发消息验证。

## 文档同步

加重大功能后**必须更新 `README.md`**：功能特性表、控制操作表、可能涉及的 i18n / 配置字段表。CLAUDE.md（本文件）一般不需要每轮更新，除非引入新模块或新的开发约定。
