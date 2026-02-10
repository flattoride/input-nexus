# Integration Notes (Renderer Adapter)

This reference focuses on the practical adapter layer: map UI events -> `InputKey`, call `handle_key`, then render from `InputState`.

## Minimal Event Loop

```rust
use input_nexus::{InputController, InputKey, InputResult};

fn on_key(controller: &mut InputController, key: InputKey) {
    match controller.handle_key(key) {
        InputResult::Completed(cmd) => {
            // Execute in your app (LLDB, scripts, internal commands, etc.)
            execute(cmd);
        }
        InputResult::Updated(_state) => {
            // Re-render from controller.state()
        }
        InputResult::Suggestions(_candidates) => {
            // Optional: show "no matches" / keep UI quiet.
        }
        InputResult::Noop => {}
    }
}
```

## Key Mapping Rules

- Map your framework key events into `InputKey` (keep the mapping centralized in one function).
- Prefer mapping editor-ish keys (`Ctrl+A`, `Ctrl+E`) to `Home`/`End` in the renderer before feeding into input-nexus.
- Avoid sending “whole-line editing” keys (currently only `CtrlW`) while `state.phase == EditingPlaceholder`, unless you implement a placeholder-specific equivalent.

## Ratatui / Crossterm Mapping (Example)

```rust
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use input_nexus::InputKey;

pub fn map_crossterm_key(ev: KeyEvent) -> Option<InputKey> {
    let mods = ev.modifiers;
    match ev.code {
        KeyCode::Char('w') if mods.contains(KeyModifiers::CONTROL) => Some(InputKey::CtrlW),
        KeyCode::Char(ch) => Some(InputKey::Char(ch)),
        KeyCode::Enter => Some(InputKey::Enter),
        KeyCode::Tab => Some(InputKey::Tab),
        KeyCode::Backspace => Some(InputKey::Backspace),
        KeyCode::Delete => Some(InputKey::Delete),
        KeyCode::Left => Some(InputKey::Left),
        KeyCode::Right => Some(InputKey::Right),
        KeyCode::Home => Some(InputKey::Home),
        KeyCode::End => Some(InputKey::End),
        KeyCode::Up => Some(InputKey::Up),
        KeyCode::Down => Some(InputKey::Down),
        _ => None,
    }
}
```

## Rendering Tips

- Use `state.buffer` for the actual displayed text. Treat `state.cursor` as a byte offset (ASCII is fine; for Unicode, position via `char_indices()`).
- Candidate list:
  - Use `state.completion_candidates` and highlight `state.candidate_index`.
  - `state.selected_command` is already synced to the highlighted candidate.
- Placeholder editing:
  - `state.placeholder_offsets[idx]` is the start offset of placeholder `idx` in `buffer`.
  - Render the placeholder display value as `state.placeholder_bindings[idx].display()`.
  - Highlight the active placeholder (`state.active_placeholder`).
  - If `!state.choice_candidates.is_empty()`, render a “choices” list and highlight `state.choice_index.unwrap_or(0)`.

## Grouping (Command Sources)

- Use `CommandSpec.context_id` to group candidates (e.g. `lldb` / `script` / `internal`).
- Use `CommandSpec.group` for sub-grouping (e.g. scripts metadata: `group = "aslr"`).
- Use `controller.contexts()` / `controller.context(id)` to fetch display metadata like `description` and `prefix`.
