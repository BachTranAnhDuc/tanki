# `config.rs`

Defines the `Action` enum every key press ultimately resolves to, the
`Config`/`Keymap`/`TypeConfig` structs deserialized from
`~/.config/tanki/config.toml`, and the string-to-`KeyEvent` binding
parser that connects the two.

## Public surface

| Item | Signature | Purpose |
|---|---|---|
| `Action` | `pub enum Action { Reveal, Grade(u8), Replay, Undo, Suspend, Hint, Quit, ScrollUp, ScrollDown, PageUp, PageDown, Expand, Collapse, Back }` | Every user-triggerable command, independent of which key produced it |
| `TypeConfig` | `pub struct TypeConfig { pub ignore_case: bool, pub ignore_whitespace: bool }` | Type-in-the-answer matching leniency |
| `Config` | `pub struct Config { pub anki_url: String, pub theme: String, pub default_code_language: String, pub keys: Keymap, pub type_cfg: TypeConfig, pub image_width_percent: u16, pub styles: BTreeMap<String, StyleOverride> }` | The full deserialized `config.toml` (`type_cfg` renamed to `type` on the wire) |
| `Config::load` | `pub fn load() -> Result<Config>` | Reads `config.toml` from the OS config dir, falling back to defaults |
| `KeyBinding` | `pub struct KeyBinding(String)` (`#[serde(transparent)]`) | One key spec as written in TOML, e.g. `"ctrl-z"` |
| `Keymap` | `pub struct Keymap { pub reveal, again, hard, good, easy, replay, undo, suspend, hint, quit, scroll_up, scroll_down, page_up, page_down, expand, collapse, back: Vec<KeyBinding> }` | Every configurable action's bound keys |
| `Keymap::action_for` | `pub fn action_for(&self, key: KeyEvent) -> Option<Action>` | Resolves a real crossterm key event to an `Action`, if bound |

`parse_binding` and `b` are private helpers, covered below.

## Internal walkthrough

`Action` is deliberately decoupled from both keys and screens: it's a
flat list of verbs (`Reveal`, `Grade(u8)`, `Undo`, `Expand`, …) with no
knowledge of which `Screen` they apply to — that routing happens in
[`App::handle`](/walkthrough/app/state). `Grade(u8)` carries the ease
value (1–4) rather than being four separate variants, because
`Keymap::action_for` already needs to map four separate key groups
(`again`/`hard`/`good`/`easy`) to it — see below.

`TypeConfig` and `Config` are plain `serde::Deserialize` structs with
`#[serde(default)]`, meaning any field *absent* from the user's TOML
falls back to `Default`. `Config::type_cfg` is renamed `type` on the
wire (`#[serde(rename = "type")]`) because `type` is a Rust keyword.
`Config::styles` is a `BTreeMap<String, StyleOverride>` fed from
`[styles."<class>"]` tables, letting a user retune or extend the
built-in CSS-class → terminal-style map without touching source — see
[`render::class_style`](/walkthrough/render/class-style).

`Config::default()` hard-codes the out-of-the-box experience:
AnkiConnect's default URL and port (`http://127.0.0.1:8765`), the
`"omarchy"` theme (follow the Omarchy desktop's theme),
`default_code_language` of `"JavaScript"` (used when a `<code>`
block gives no language hint), an `image_width_percent` of 30, and empty
`styles`. Neither `theme` nor the image share is validated here: `theme`
stays a plain `String`, and `ThemeSource::new` in
[`render::theme`](/walkthrough/render/theme) rejects an unknown name when
the app builds the theme, listing the valid ones in its
`Error::Config` — next to the palettes it names.
[`ui::review::layout::image_area_and_body`](/walkthrough/ui/layout-helpers) clamps
the image share to 10..=60, next to the layout code that knows what a usable pane is.

`Config::load()` is the merge logic: it resolves
`~/.config/tanki/config.toml` via `directories::BaseDirs`, and
branches on `std::fs::read_to_string`:

- File exists and parses → `toml::from_str` deserializes it, with
  `#[serde(default)]` on `Config` (and `TypeConfig`, `Keymap`) filling
  in anything the user's file omits from its own `Default` impl. This
  is what makes a config file with only `theme = "kanagawa"` valid —
  every other field still gets its default. Unknown top-level keys are
  ignored, so a file that still has the retired `autoplay` key loads.
  This is why `Config`, `Keymap`, and `TypeConfig` each have their own
  `Default` impl — derived for `TypeConfig`, hand-written for `Config`
  and `Keymap` (the latter two need literal default key bindings and
  URLs, not zero values) — rather than relying on one top-level fallback.
- File missing (`ErrorKind::NotFound`) → `Config::default()`, no error.
  Only genuinely-unreadable configs (permissions, malformed TOML, any
  other I/O error) become `Error::Config`/`Error::Io`.

`KeyBinding` wraps a single TOML string like `"space"` or `"ctrl-z"`
with `#[serde(transparent)]` so it deserializes as if it were a bare
`String`, while still being a distinct type with its own `matches`
method. `KeyBinding::matches` delegates to the free function
`parse_binding`, which splits on `-` (`ctrl-alt-z` → modifiers
`ctrl`+`alt`, main key `z`), accumulates `KeyModifiers` for
recognized prefixes, and maps the final token to a `crossterm::KeyCode`
via a fixed name table (`space`, `enter`, `up`/`down`/`left`/`right`,
`esc`/`escape`, `tab`, `pageup`/`pgup`, `pagedown`/`pgdn`, or any single character literally). Unknown
modifier names or unparseable mains return `None`, meaning a typo in a
user's config silently makes that one binding never match rather than
crashing config load — parsing failures are per-binding, not
per-file.

`Keymap`'s seventeen fields are each `Vec<KeyBinding>` (not a single
binding) so one action can have multiple keys — the default `reveal`
is bound to both `space` and `enter`, `scroll_up` to both `k` and `up`.
The private `b()` helper is just `KeyBinding::from` sugar used
throughout `Keymap::default()` to avoid repeating
`KeyBinding("...".to_string())`.

`Keymap::action_for` is a flat `if any(&self.X) { return … }` chain,
checked in a fixed priority order: `quit` first, then `reveal`, the
four grades, `replay`, `undo`, `suspend`, `hint`, `scroll_up`, `scroll_down`,
`page_up`, `page_down`, `expand`, `collapse`, `back`, falling through to `None` if nothing
matches. The order only matters if a user binds the same key to two
actions in their own config (unlikely, but `quit` winning over
everything is the deliberate safety choice — see
Ctrl-C in [`App::on_key`](/walkthrough/app/state), which is the *unconditional*
version of the same idea one layer up).

## Key excerpts

`parse_binding`'s modifier/main-key split — the core of the
human-writable key syntax:

```rust
fn parse_binding(s: &str) -> Option<(KeyCode, KeyModifiers)> {
    let mut mods = KeyModifiers::NONE;
    let mut parts: Vec<&str> = s.split('-').collect();
    let main = parts.pop()?;
    for m in parts {
        match m.to_ascii_lowercase().as_str() {
            "ctrl" => mods |= KeyModifiers::CONTROL,
            "alt" => mods |= KeyModifiers::ALT,
            "shift" => mods |= KeyModifiers::SHIFT,
            _ => return None,
        }
    }
    ...
}
```

`Config::load`'s three-way branch on the read result — the only place
"file missing" is distinguished from "file broken":

```rust
match std::fs::read_to_string(&path) {
    Ok(s) => toml::from_str(&s).map_err(|e| Error::Config(e.to_string())),
    Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Config::default()),
    Err(e) => Err(Error::Io(e)),
}
```

## Callers / callees

`Config::load` is called once, from [`run::run`](/walkthrough/run), at
startup. `Keymap::action_for` is called through
[`App::on_key`](/walkthrough/app/state) for every key press that is not
part of a typed answer,
and the resulting `Action` is handled by
[`App::handle`](/walkthrough/app/state). `Config::styles` is consumed
by [`render::class_style`](/walkthrough/render/class-style).

## Tests

`config.rs`'s `#[cfg(test)]` module pins: `Config::default()`'s literal
values (`defaults_are_sensible`); that a partial TOML document only
overrides the fields it mentions, leaving the rest at their defaults
(`partial_toml_merges_over_defaults`, `type_section_merges_over_defaults`);
that `theme` defaults to `"omarchy"` and a name is read from TOML
(`theme_defaults_to_following_omarchy_and_reads_a_name_from_toml`);
default key bindings resolving to the expected `Action` (space →
`Reveal`, digit → `Grade`, esc → `Back`); and a regression test
(`tree_navigation_binds_letters_and_arrows`) documenting that
`parse_binding` once lacked `"left"`/`"right"` entries, silently
breaking the arrow-key bindings for `Expand`/`Collapse`.

## See also

- [Architecture overview](/architecture/overview)
- [Configuration guide](/guide/configuration)
