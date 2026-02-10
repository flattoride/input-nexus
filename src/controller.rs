use crate::command::{CommandSpec, parse_command_spec};
use crate::context::CommandContext;
use crate::state::{InputKey, InputPhase, InputResult, InputState, PlaceholderBinding};
use tracing::{debug, instrument, trace};

/// 高层输入控制器，负责命令选择、占位处理与最终输出。
///
/// # 工作流程
/// 1. `handle_key` 消费键盘事件，触发 `Tab` 补全或候选切换；
/// 2. `Enter`/空格确认候选后进入占位编辑阶段（Tab 在占位间跳转，字符只写入当前占位）；
/// 3. Backspace 清空占位时自动回退到命令选择；Enter 只有在占位全部填写时返回 `Completed`。
///
/// # 示例
/// ```rust
/// use input_nexus::{InputController, InputKey, InputPhase, command_set};
///
/// let specs = command_set![
///     "br_add" => "lldb" => "br add <addr> [comment]" => "添加断点",
///     "continue" => "lldb" => "continue" => "继续执行",
/// ];
/// let mut controller = InputController::with_registry(specs);
/// controller.handle_key(InputKey::Char('b'));
/// controller.handle_key(InputKey::Tab);   // 进入候选选择阶段
/// controller.handle_key(InputKey::Enter); // 进入占位编辑
/// assert_eq!(controller.state().phase, InputPhase::EditingPlaceholder);
/// ```
#[derive(Debug)]
pub struct InputController {
    state: InputState,
    contexts: Vec<CommandContext>,
    registry: Vec<CommandSpec>,
}

impl Default for InputController {
    fn default() -> Self {
        Self::new()
    }
}

impl InputController {
    /// 目前仅返回默认空状态。
    pub fn new() -> Self {
        Self {
            state: InputState::new(),
            contexts: Vec::new(),
            registry: Vec::new(),
        }
    }

    pub fn register_context(&mut self, ctx: CommandContext) {
        self.contexts.push(ctx);
    }

    pub fn register_command(&mut self, spec: CommandSpec) {
        // 替换同 id 的命令，避免动态注册重复。
        if let Some(pos) = self.registry.iter().position(|c| c.id == spec.id) {
            self.registry[pos] = spec;
        } else {
            self.registry.push(spec);
        }
    }

    /// Return the registered command contexts.
    ///
    /// Use this for UI grouping and for rendering context labels/tooltips.
    pub fn contexts(&self) -> &[CommandContext] {
        &self.contexts
    }

    /// Find a registered context by id.
    pub fn context(&self, id: &str) -> Option<&CommandContext> {
        self.contexts.iter().find(|c| c.id == id)
    }

    /// Return the current command registry (in insertion order).
    ///
    /// This is useful for building a full command palette list in the host application.
    pub fn registry(&self) -> &[CommandSpec] {
        &self.registry
    }

    /// 更新某个命令占位符的可选值（用于动态注入模块/脚本等列表）。
    pub fn update_placeholder_choices(
        &mut self,
        command_id: &str,
        placeholder: &str,
        choices: Vec<String>,
    ) {
        // 更新注册表
        if let Some(spec) = self.registry.iter_mut().find(|c| c.id == command_id) {
            if let Some(ph) = spec.placeholders.iter_mut().find(|p| p.name == placeholder) {
                ph.choices = choices.clone();
            }
        }
        // 更新当前选中命令及占位绑定
        if let Some(selected) = self.state.selected_command.as_mut() {
            if selected.id == command_id {
                if let Some(ph) = selected
                    .placeholders
                    .iter_mut()
                    .find(|p| p.name == placeholder)
                {
                    ph.choices = choices.clone();
                }
                for binding in &mut self.state.placeholder_bindings {
                    if binding.spec.name == placeholder {
                        binding.choices = choices.clone();
                    }
                }
                self.state.rebuild_buffer();
                self.refresh_placeholder_choices();
            }
        }
    }

    /// 用新的命令集替换当前注册表，保留状态/历史。
    pub fn set_registry(&mut self, specs: Vec<CommandSpec>) {
        self.registry.clear();
        for spec in specs {
            self.register_command(spec);
        }
    }

    /// 重置内部状态（清空 buffer/候选/占位等），不影响注册表。
    pub fn reset_state(&mut self) {
        self.state = InputState::new();
    }

    pub fn state(&self) -> &InputState {
        &self.state
    }

    pub fn set_history(&mut self, entries: Vec<String>) {
        self.state.history = entries;
        self.state.history_index = None;
    }

    pub fn history(&self) -> &[String] {
        &self.state.history
    }

    /// 直接设置当前缓冲内容（用于上层快速预填命令）。
    pub fn set_buffer(&mut self, text: &str) {
        self.state.reset();
        self.state.buffer = text.to_string();
        self.state.cursor = self.state.buffer.len();
    }

    /// 仅清空 buffer/占位/候选，保留历史。
    pub fn reset_buffer(&mut self) {
        self.state.reset();
    }

    #[instrument(level = "debug", skip(self), fields(phase=?self.state.phase))]
    pub fn handle_key(&mut self, key: InputKey) -> InputResult {
        match key {
            InputKey::Tab => self.handle_tab(),
            InputKey::Enter => self.handle_enter(),
            InputKey::Char(' ') => {
                if self.state.phase == InputPhase::SelectingCommand {
                    self.confirm_command()
                } else if self.state.phase == InputPhase::EditingPlaceholder {
                    // Space is a "jump to next placeholder" accelerator for most placeholders.
                    // But the last placeholder frequently represents a free-form, rest-of-line value
                    // (e.g. comment/title/expression) where spaces are expected.
                    if self.active_placeholder_is_last() {
                        self.append_placeholder(' ')
                    } else if self.placeholder_filled() {
                        self.next_placeholder();
                        InputResult::Updated(self.state.clone())
                    } else {
                        self.append_placeholder(' ')
                    }
                } else {
                    self.state.step(key);
                    InputResult::Updated(self.state.clone())
                }
            }
            InputKey::Char(ch) => {
                if self.state.phase == InputPhase::EditingPlaceholder {
                    self.append_placeholder(ch)
                } else {
                    self.reset_to_idle();
                    self.state.step(key);
                    InputResult::Updated(self.state.clone())
                }
            }
            InputKey::Left
            | InputKey::Right
            | InputKey::Home
            | InputKey::End
            | InputKey::Delete => {
                if self.state.phase == InputPhase::EditingPlaceholder {
                    match key {
                        InputKey::Left => self.move_placeholder_cursor(-1),
                        InputKey::Right => self.move_placeholder_cursor(1),
                        InputKey::Home => self.move_placeholder_home(),
                        InputKey::End => self.move_placeholder_end(),
                        InputKey::Delete => self.delete_placeholder_char(),
                        _ => InputResult::Updated(self.state.clone()),
                    }
                } else {
                    self.state.step(key);
                    InputResult::Updated(self.state.clone())
                }
            }
            InputKey::Backspace => {
                if self.state.phase == InputPhase::EditingPlaceholder {
                    self.remove_placeholder()
                } else {
                    self.reset_to_idle();
                    self.state.step(key);
                    InputResult::Updated(self.state.clone())
                }
            }
            InputKey::Up => {
                match self.state.phase {
                    InputPhase::SelectingCommand => self.cycle_candidate(false),
                    InputPhase::EditingPlaceholder => {
                        if !self.state.choice_candidates.is_empty() {
                            self.cycle_placeholder_choice(false);
                        } else {
                            self.previous_placeholder();
                        }
                    }
                    _ => self.state.step(key),
                }
                InputResult::Updated(self.state.clone())
            }
            InputKey::Down => {
                match self.state.phase {
                    InputPhase::SelectingCommand => self.cycle_candidate(true),
                    InputPhase::EditingPlaceholder => {
                        if !self.state.choice_candidates.is_empty() {
                            self.cycle_placeholder_choice(true);
                        } else {
                            self.next_placeholder();
                        }
                    }
                    _ => self.state.step(key),
                }
                InputResult::Updated(self.state.clone())
            }
            _ => {
                self.state.step(key);
                InputResult::Updated(self.state.clone())
            }
        }
    }

    pub fn suggest(&self, filter: &str) -> Vec<CommandSpec> {
        let mut out = self
            .registry
            .iter()
            .filter(|spec| spec.matches(filter))
            .cloned()
            .collect::<Vec<_>>();
        out.truncate(10);
        out
    }

    #[instrument(level = "debug", skip(self), fields(phase=?self.state.phase))]
    fn handle_tab(&mut self) -> InputResult {
        match self.state.phase {
            InputPhase::EditingPlaceholder => {
                if self.apply_choice_selection(true) {
                    // 已应用候选并跳转
                } else {
                    self.next_placeholder();
                }
                InputResult::Updated(self.state.clone())
            }
            InputPhase::SelectingCommand => {
                self.cycle_candidate(true);
                InputResult::Updated(self.state.clone())
            }
            InputPhase::Idle => {
                let filter = self.state.buffer.trim();
                let suggestions = self.suggest(filter);
                self.state.completion_candidates = suggestions;
                if filter.is_empty() || self.state.completion_candidates.is_empty() {
                    debug!(filter, candidates=?self.state.completion_candidates.len(), "no candidates for tab");
                    return InputResult::Suggestions(self.state.completion_candidates.clone());
                }
                self.state.phase = InputPhase::SelectingCommand;
                self.state.candidate_index = 0;
                self.select_candidate();
                trace!(selected=?self.state.selected_command);
                InputResult::Updated(self.state.clone())
            }
        }
    }

    #[instrument(level = "debug", skip(self), fields(phase=?self.state.phase))]
    fn handle_enter(&mut self) -> InputResult {
        match self.state.phase {
            InputPhase::SelectingCommand => self.confirm_command(),
            InputPhase::EditingPlaceholder => {
                let _ = self.apply_choice_selection(false);
                if self.all_required_filled() {
                    let command = self.build_command_line();
                    self.state.add_history(command.clone());
                    self.state.reset();
                    InputResult::Completed(command)
                } else {
                    self.next_placeholder();
                    InputResult::Updated(self.state.clone())
                }
            }
            _ => {
                let command = self.state.buffer.clone();
                self.state.add_history(command.clone());
                self.state.reset();
                InputResult::Completed(command)
            }
        }
    }

    fn confirm_command(&mut self) -> InputResult {
        if let Some(spec) = self.state.selected_command.clone() {
            if spec.placeholders.is_empty() {
                let command = spec.template.clone();
                self.state.add_history(command.clone());
                self.state.reset();
                debug!(command, "completed command without placeholders");
                InputResult::Completed(command)
            } else {
                self.state.phase = InputPhase::EditingPlaceholder;
                self.state.placeholder_bindings = spec
                    .placeholders
                    .iter()
                    .cloned()
                    .map(PlaceholderBinding::new)
                    .collect();
                self.state.active_placeholder = Some(0);
                self.state.placeholder_cursor = Some(
                    self.state
                        .placeholder_bindings
                        .first()
                        .map(|b| b.value.len())
                        .unwrap_or(0),
                );
                self.state.rebuild_buffer();
                self.refresh_placeholder_choices();
                InputResult::Updated(self.state.clone())
            }
        } else {
            InputResult::Noop
        }
    }

    #[instrument(level = "trace", skip(self))]
    fn append_placeholder(&mut self, ch: char) -> InputResult {
        if let Some(idx) = self.state.active_placeholder {
            if let Some(binding) = self.state.placeholder_bindings.get_mut(idx) {
                let pos = self
                    .state
                    .placeholder_cursor
                    .unwrap_or(binding.value.len())
                    .min(binding.value.len());
                binding.value.insert(pos, ch);
                self.state.placeholder_cursor = Some(pos + ch.len_utf8());
                self.state.rebuild_buffer();
                self.refresh_placeholder_choices();
            }
        }
        InputResult::Updated(self.state.clone())
    }

    #[instrument(level = "trace", skip(self))]
    fn remove_placeholder(&mut self) -> InputResult {
        if let Some(idx) = self.state.active_placeholder {
            let start = self
                .state
                .placeholder_offsets
                .get(idx)
                .copied()
                .unwrap_or(self.state.cursor);
            // 在占位开头回退到上一个占位末尾，便于继续删除
            if self.state.cursor <= start {
                if idx > 0 {
                    let prev = idx - 1;
                    self.state.active_placeholder = Some(prev);
                    self.state.placeholder_cursor = Some(
                        self.state
                            .placeholder_bindings
                            .get(prev)
                            .map(|b| b.value.len())
                            .unwrap_or(0),
                    );
                    self.state.rebuild_buffer();
                    if let Some(prev_start) = self.state.placeholder_offsets.get(prev) {
                        let len = self.state.placeholder_bindings[prev].value.len();
                        self.state.cursor = prev_start + len;
                    }
                    return InputResult::Updated(self.state.clone());
                } else {
                    // 已在第一个占位开头：去掉后续占位文本，清理占位状态，再按正常 Backspace 继续删除
                    let prefix = self.state.buffer.chars().take(start).collect::<String>();
                    self.reset_to_idle();
                    self.state.buffer = prefix;
                    self.state.cursor = self.state.buffer.len();
                    self.state.step(InputKey::Backspace);
                    return InputResult::Updated(self.state.clone());
                }
            }
            if let Some(binding) = self.state.placeholder_bindings.get_mut(idx) {
                let cur = self.state.placeholder_cursor.unwrap_or(binding.value.len());
                if cur == 0 {
                    self.state.rebuild_buffer();
                    return InputResult::Updated(self.state.clone());
                }
                remove_prev_char(&mut binding.value, cur);
                let new_cur = binding.value.len().min(cur.saturating_sub(1));
                self.state.placeholder_cursor = Some(new_cur);
                let is_empty = binding.value.is_empty();
                self.state.rebuild_buffer();
                self.refresh_placeholder_choices();
                if is_empty {
                    // 清空该占位，但保留占位占位符文本，并保持编辑状态
                    self.state.active_placeholder = Some(idx);
                    return InputResult::Updated(self.state.clone());
                }
            }
        }
        InputResult::Updated(self.state.clone())
    }

    fn reset_to_idle(&mut self) {
        self.state.phase = InputPhase::Idle;
        self.state.completion_candidates.clear();
        self.state.selected_command = None;
        self.state.placeholder_bindings.clear();
        self.state.placeholder_offsets.clear();
        self.state.active_placeholder = None;
        self.state.choice_candidates.clear();
        self.state.choice_index = None;
        self.state.placeholder_cursor = None;
    }

    fn next_placeholder(&mut self) {
        let len = self.state.placeholder_bindings.len();
        if len == 0 {
            return;
        }
        if let Some(idx) = self.state.active_placeholder {
            let next = (idx + 1) % len;
            self.state.active_placeholder = Some(next);
        } else {
            self.state.active_placeholder = Some(0);
        }
        if let Some(idx) = self.state.active_placeholder {
            self.state.placeholder_cursor = Some(
                self.state
                    .placeholder_bindings
                    .get(idx)
                    .map(|b| b.value.len())
                    .unwrap_or(0),
            );
        }
        // 调整 buffer 与光标到当前占位开头
        self.state.rebuild_buffer();
        self.refresh_placeholder_choices();
    }

    fn previous_placeholder(&mut self) {
        let len = self.state.placeholder_bindings.len();
        if len == 0 {
            return;
        }
        if let Some(idx) = self.state.active_placeholder {
            let next = if idx == 0 { len - 1 } else { idx - 1 };
            self.state.active_placeholder = Some(next);
        } else {
            self.state.active_placeholder = Some(len - 1);
        }
        if let Some(idx) = self.state.active_placeholder {
            self.state.placeholder_cursor = Some(
                self.state
                    .placeholder_bindings
                    .get(idx)
                    .map(|b| b.value.len())
                    .unwrap_or(0),
            );
        }
        self.state.rebuild_buffer();
        self.refresh_placeholder_choices();
    }

    fn refresh_placeholder_choices(&mut self) {
        self.state.choice_candidates.clear();
        self.state.choice_index = None;
        let Some(idx) = self.state.active_placeholder else {
            return;
        };
        let Some(binding) = self.state.placeholder_bindings.get(idx) else {
            return;
        };
        if binding.choices.is_empty() {
            return;
        }
        let filter = binding.value.to_ascii_lowercase();
        let mut candidates: Vec<String> = binding
            .choices
            .iter()
            .filter(|c| {
                if filter.is_empty() {
                    true
                } else {
                    c.to_ascii_lowercase().contains(&filter)
                }
            })
            .cloned()
            .collect();
        if candidates.is_empty() {
            candidates = binding.choices.clone();
        }
        self.state.choice_index = Some(0);
        self.state.choice_candidates = candidates;
    }

    fn cycle_placeholder_choice(&mut self, forward: bool) {
        if self.state.choice_candidates.is_empty() {
            return;
        }
        let len = self.state.choice_candidates.len();
        let mut idx = self.state.choice_index.unwrap_or(0);
        if forward {
            idx = (idx + 1) % len;
        } else {
            idx = if idx == 0 { len - 1 } else { idx - 1 };
        }
        self.state.choice_index = Some(idx);
        if let Some(active) = self.state.active_placeholder {
            if let Some(binding) = self.state.placeholder_bindings.get_mut(active) {
                binding.value = self.state.choice_candidates[idx].clone();
                self.state.rebuild_buffer();
            }
        }
    }

    /// 应用当前候选到占位值，返回是否应用。
    fn apply_choice_selection(&mut self, move_next: bool) -> bool {
        let Some(idx) = self.state.active_placeholder else {
            return false;
        };
        let Some(choice_idx) = self.state.choice_index else {
            return false;
        };
        let Some(choice) = self.state.choice_candidates.get(choice_idx) else {
            return false;
        };
        if let Some(binding) = self.state.placeholder_bindings.get_mut(idx) {
            binding.value = choice.clone();
        }
        self.state.placeholder_cursor = Some(
            self.state
                .placeholder_bindings
                .get(idx)
                .map(|b| b.value.len())
                .unwrap_or(0),
        );
        self.state.rebuild_buffer();
        if move_next {
            self.next_placeholder();
        }
        true
    }

    fn placeholder_filled(&self) -> bool {
        if let Some(idx) = self.state.active_placeholder {
            if let Some(binding) = self.state.placeholder_bindings.get(idx) {
                return !binding.value.is_empty();
            }
        }
        false
    }

    fn active_placeholder_is_last(&self) -> bool {
        let Some(idx) = self.state.active_placeholder else {
            return false;
        };
        let len = self.state.placeholder_bindings.len();
        len > 0 && idx + 1 == len
    }

    fn all_required_filled(&self) -> bool {
        self.state.placeholder_bindings.iter().all(|binding| {
            if binding.spec.required {
                !binding.value.trim().is_empty()
            } else {
                true
            }
        })
    }

    fn build_command_line(&self) -> String {
        if let Some(cmd) = &self.state.selected_command {
            let mut parts: Vec<String> = cmd
                .template
                .split_whitespace()
                .map(|s| s.to_string())
                .collect();
            for binding in &self.state.placeholder_bindings {
                let val = binding.value.trim();
                if val.is_empty() && !binding.spec.required {
                    continue;
                }
                let to_use = if val.is_empty() {
                    binding.spec.default.clone().unwrap_or_default()
                } else {
                    val.to_string()
                };
                if !to_use.is_empty() {
                    parts.push(to_use);
                }
            }
            return parts.join(" ");
        }
        self.state.buffer.clone()
    }

    fn move_placeholder_cursor(&mut self, delta: i32) -> InputResult {
        let Some(idx) = self.state.active_placeholder else {
            return InputResult::Updated(self.state.clone());
        };
        let Some(binding) = self.state.placeholder_bindings.get(idx) else {
            return InputResult::Updated(self.state.clone());
        };
        let cur = self.state.placeholder_cursor.unwrap_or(binding.value.len());
        let len = binding.value.len();
        let new_cur = if delta.is_negative() {
            cur.saturating_sub(delta.unsigned_abs() as usize)
        } else {
            (cur + delta as usize).min(len)
        };
        self.state.placeholder_cursor = Some(new_cur);
        self.state.rebuild_buffer();
        InputResult::Updated(self.state.clone())
    }

    fn move_placeholder_home(&mut self) -> InputResult {
        self.state.placeholder_cursor = Some(0);
        self.state.rebuild_buffer();
        InputResult::Updated(self.state.clone())
    }

    fn move_placeholder_end(&mut self) -> InputResult {
        if let Some(idx) = self.state.active_placeholder {
            if let Some(binding) = self.state.placeholder_bindings.get(idx) {
                self.state.placeholder_cursor = Some(binding.value.len());
            }
        }
        self.state.rebuild_buffer();
        InputResult::Updated(self.state.clone())
    }

    fn delete_placeholder_char(&mut self) -> InputResult {
        let Some(idx) = self.state.active_placeholder else {
            return InputResult::Updated(self.state.clone());
        };
        let Some(binding) = self.state.placeholder_bindings.get_mut(idx) else {
            return InputResult::Updated(self.state.clone());
        };
        let cur = self.state.placeholder_cursor.unwrap_or(binding.value.len());
        if cur >= binding.value.len() {
            self.state.rebuild_buffer();
            return InputResult::Updated(self.state.clone());
        }
        remove_char_at(&mut binding.value, cur);
        self.state.placeholder_cursor = Some(cur.min(binding.value.len()));
        self.state.rebuild_buffer();
        self.refresh_placeholder_choices();
        InputResult::Updated(self.state.clone())
    }

    fn cycle_candidate(&mut self, forward: bool) {
        let len = self.state.completion_candidates.len();
        if len == 0 {
            return;
        }
        let next = if forward {
            (self.state.candidate_index + 1) % len
        } else if self.state.candidate_index == 0 {
            len - 1
        } else {
            self.state.candidate_index - 1
        };
        self.state.candidate_index = next;
        self.select_candidate();
    }

    fn select_candidate(&mut self) {
        if let Some(spec) = self
            .state
            .completion_candidates
            .get(self.state.candidate_index)
        {
            self.state.selected_command = Some(spec.clone());
            self.state.rebuild_buffer();
            self.refresh_placeholder_choices();
        }
    }

    pub fn with_registry(specs: impl IntoIterator<Item = CommandSpec>) -> Self {
        let mut controller = Self::new();
        for spec in specs {
            controller.register_command(spec);
        }
        controller
    }

    pub fn register_from_template(
        &mut self,
        id: impl Into<String>,
        context_id: impl Into<String>,
        template: &str,
        description: impl Into<String>,
    ) {
        let spec = parse_command_spec(id, context_id, template, description);
        self.register_command(spec);
    }
}

fn remove_prev_char(buf: &mut String, cursor: usize) {
    if cursor == 0 {
        return;
    }
    if let Some((start, _ch)) = buf.char_indices().take_while(|(i, _)| *i < cursor).last() {
        buf.drain(start..cursor);
    }
}

fn remove_char_at(buf: &mut String, cursor: usize) {
    if cursor >= buf.len() {
        return;
    }
    let mut iter = buf.char_indices().skip_while(|(i, _)| *i < cursor);
    if let Some((start, _)) = iter.next() {
        let end = iter.next().map(|(i, _)| i).unwrap_or_else(|| buf.len());
        buf.drain(start..end);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::parse_command_spec;
    use crate::state::{InputKey, InputPhase, InputResult};

    fn build_controller() -> InputController {
        let mut controller = InputController::new();
        controller.register_context(CommandContext::new("lldb", "LLDB"));
        controller.register_context(CommandContext::new("bp", "断点"));
        controller.register_command(parse_command_spec(
            "br_add",
            "lldb",
            "br add <addr> [comment]",
            "添加断点",
        ));
        controller.register_command(parse_command_spec(
            "br_del",
            "lldb",
            "br del <id>",
            "删除断点",
        ));
        controller.register_command(parse_command_spec(
            "continue",
            "lldb",
            "continue",
            "继续运行",
        ));
        controller
    }

    #[test]
    fn tab_selects_command_then_placeholder() {
        let mut controller = build_controller();
        controller.handle_key(InputKey::Char('b'));
        controller.handle_key(InputKey::Tab);
        assert_eq!(controller.state().phase, InputPhase::SelectingCommand);
        assert_eq!(
            controller
                .state()
                .selected_command
                .as_ref()
                .unwrap()
                .template,
            "br add"
        );
        controller.handle_key(InputKey::Enter);
        assert_eq!(controller.state().phase, InputPhase::EditingPlaceholder);
    }

    #[test]
    fn placeholder_backspace_aborts() {
        let mut controller = build_controller();
        controller.handle_key(InputKey::Char('b'));
        controller.handle_key(InputKey::Tab);
        controller.handle_key(InputKey::Enter);
        controller.handle_key(InputKey::Char('1'));
        controller.handle_key(InputKey::Backspace);
        // First backspace clears the placeholder value but keeps editing.
        assert_eq!(controller.state().phase, InputPhase::EditingPlaceholder);
        assert_eq!(
            controller
                .state()
                .placeholder_bindings
                .first()
                .map(|b| b.value.as_str()),
            Some("")
        );

        // Second backspace at the placeholder start aborts placeholder editing.
        controller.handle_key(InputKey::Backspace);
        assert_eq!(controller.state().phase, InputPhase::Idle);
        assert!(controller.state().selected_command.is_none());
    }

    #[test]
    fn tab_after_abort_reruns_candidates() {
        let mut controller = build_controller();
        controller.handle_key(InputKey::Char('b'));
        controller.handle_key(InputKey::Tab);
        controller.handle_key(InputKey::Enter);
        controller.handle_key(InputKey::Char('1'));
        controller.handle_key(InputKey::Backspace);
        controller.handle_key(InputKey::Backspace);
        controller.handle_key(InputKey::Tab);
        assert_eq!(controller.state().phase, InputPhase::SelectingCommand);
        assert!(!controller.state().completion_candidates.is_empty());
    }

    #[test]
    fn space_in_last_placeholder_inserts_space() {
        let mut controller = build_controller();
        controller.handle_key(InputKey::Char('b'));
        controller.handle_key(InputKey::Tab);
        controller.handle_key(InputKey::Enter);

        // Fill the first placeholder (<addr>) then Space jumps to the next ([comment]).
        controller.handle_key(InputKey::Char('1'));
        controller.handle_key(InputKey::Char(' '));
        assert_eq!(controller.state().active_placeholder, Some(1));

        // The last placeholder should accept spaces as input (multi-word comment).
        controller.handle_key(InputKey::Char('a'));
        controller.handle_key(InputKey::Char(' '));
        controller.handle_key(InputKey::Char('b'));
        assert_eq!(controller.state().active_placeholder, Some(1));
        assert_eq!(controller.state().placeholder_bindings[1].value, "a b");

        match controller.handle_key(InputKey::Enter) {
            InputResult::Completed(cmd) => assert_eq!(cmd, "br add 1 a b"),
            other => panic!("expected Completed, got {other:?}"),
        }
    }
}
