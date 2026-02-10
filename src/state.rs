use crate::command::{CommandSpec, PlaceholderSpec};

/// 键事件。
#[derive(Clone, Copy, Debug)]
pub enum InputKey {
    Char(char),
    Delete,
    Tab,
    Enter,
    Backspace,
    Left,
    Right,
    Home,
    End,
    Up,
    Down,
    CtrlW,
}

/// 事件处理结果。
#[derive(Clone, Debug)]
#[allow(clippy::large_enum_variant)]
pub enum InputResult {
    Updated(InputState),
    Completed(String),
    Suggestions(Vec<CommandSpec>),
    Noop,
}

/// 输入阶段。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InputPhase {
    Idle,
    SelectingCommand,
    EditingPlaceholder,
}

/// 占位描述 + 用户填写内容。
#[derive(Clone, Debug)]
pub struct PlaceholderBinding {
    pub spec: PlaceholderSpec,
    pub value: String,
    pub choices: Vec<String>,
}

impl PlaceholderBinding {
    pub fn new(spec: PlaceholderSpec) -> Self {
        Self {
            value: spec.default.clone().unwrap_or_default(),
            choices: spec.choices.clone(),
            spec,
        }
    }

    pub fn display(&self) -> String {
        if self.value.is_empty() {
            format!("<{}>", self.spec.name)
        } else {
            self.value.clone()
        }
    }
}

/// 当前输入状态，包含当前 buffer、候选、占位及阶段。
///
/// 渲染器应只读取该结构来决定 UI 呈现：  
/// - `buffer`/`cursor`：当前行内容与光标位置；  
/// - `completion_candidates` + `selected_command`：候选列表与当前选择；  
/// - `placeholder_bindings` + `active_placeholder`：占位符内容与当前编辑的占位；  
/// - `history`：用于 Up/Down 浏览历史。
#[derive(Clone, Debug)]
pub struct InputState {
    pub buffer: String,
    pub cursor: usize,
    /// 当前占位内的光标（仅 EditingPlaceholder 阶段使用，单位：字节）。
    pub placeholder_cursor: Option<usize>,
    pub active_context: Option<String>,
    pub history: Vec<String>,
    pub history_index: Option<usize>,
    pub completion_candidates: Vec<CommandSpec>,
    pub candidate_index: usize,
    pub selected_command: Option<CommandSpec>,
    pub placeholder_bindings: Vec<PlaceholderBinding>,
    pub placeholder_offsets: Vec<usize>,
    pub active_placeholder: Option<usize>,
    pub choice_candidates: Vec<String>,
    pub choice_index: Option<usize>,
    pub phase: InputPhase,
}

impl Default for InputState {
    fn default() -> Self {
        Self::new()
    }
}

impl InputState {
    pub fn new() -> Self {
        Self {
            buffer: String::new(),
            cursor: 0,
            placeholder_cursor: None,
            active_context: None,
            history: Vec::new(),
            history_index: None,
            completion_candidates: Vec::new(),
            candidate_index: 0,
            selected_command: None,
            placeholder_bindings: Vec::new(),
            placeholder_offsets: Vec::new(),
            active_placeholder: None,
            choice_candidates: Vec::new(),
            choice_index: None,
            phase: InputPhase::Idle,
        }
    }

    pub fn reset(&mut self) {
        self.buffer.clear();
        self.cursor = 0;
        self.placeholder_cursor = None;
        self.command_reset();
    }

    pub fn add_history(&mut self, entry: String) {
        self.history.push(entry);
        self.history_index = None;
    }

    pub fn step(&mut self, key: InputKey) {
        match key {
            InputKey::Char(ch) => {
                let idx = self.cursor.min(self.buffer.len());
                self.buffer.insert(idx, ch);
                self.cursor = idx + ch.len_utf8();
            }
            InputKey::Backspace => {
                if self.cursor > 0 {
                    let idx = self.cursor - 1;
                    self.buffer.remove(idx);
                    self.cursor = idx;
                }
            }
            InputKey::Delete => {
                if self.cursor < self.buffer.len() {
                    self.buffer.remove(self.cursor);
                }
            }
            InputKey::Left => {
                self.cursor = self.cursor.saturating_sub(1);
            }
            InputKey::Right => {
                if self.cursor < self.buffer.len() {
                    self.cursor += 1;
                }
            }
            InputKey::Home => {
                self.cursor = 0;
            }
            InputKey::End => {
                self.cursor = self.buffer.len();
            }
            InputKey::Up => {
                if let Some(idx) = self.history_index {
                    if idx > 0 {
                        self.history_index = Some(idx - 1);
                    }
                } else if !self.history.is_empty() {
                    self.history_index = Some(self.history.len() - 1);
                }
                if let Some(idx) = self.history_index {
                    self.buffer = self.history[idx].clone();
                    self.cursor = self.buffer.len();
                }
            }
            InputKey::Down => {
                if let Some(idx) = self.history_index {
                    if idx + 1 < self.history.len() {
                        self.history_index = Some(idx + 1);
                        if let Some(idx) = self.history_index {
                            self.buffer = self.history[idx].clone();
                            self.cursor = self.buffer.len();
                        }
                    }
                }
            }
            InputKey::CtrlW => {
                while self.cursor > 0 {
                    let prev = self.buffer.chars().nth(self.cursor - 1).unwrap_or(' ');
                    let idx = self.cursor - 1;
                    self.buffer.remove(idx);
                    self.cursor = idx;
                    if prev.is_whitespace() {
                        break;
                    }
                }
            }
            InputKey::Tab | InputKey::Enter => {}
        }
    }

    pub fn command_reset(&mut self) {
        self.phase = InputPhase::Idle;
        self.completion_candidates.clear();
        self.candidate_index = 0;
        self.selected_command = None;
        self.placeholder_bindings.clear();
        self.placeholder_offsets.clear();
        self.active_placeholder = None;
        self.choice_candidates.clear();
        self.choice_index = None;
        self.placeholder_cursor = None;
    }

    pub fn rebuild_buffer(&mut self) {
        self.placeholder_offsets.clear();
        if let Some(cmd) = &self.selected_command {
            let mut buffer = cmd.template.clone();
            for binding in &self.placeholder_bindings {
                buffer.push(' ');
                let start = buffer.len();
                let value = binding.display();
                buffer.push_str(&value);
                self.placeholder_offsets.push(start);
            }
            self.buffer = buffer.trim_end().to_string();
        }
        self.cursor = if let Some(idx) = self.active_placeholder {
            if let Some(start) = self.placeholder_offsets.get(idx) {
                let binding = &self.placeholder_bindings[idx];
                let disp = if binding.value.is_empty() {
                    format!("<{}>", binding.spec.name)
                } else {
                    binding.value.clone()
                };
                let disp_len = disp.len();
                let inner = self.placeholder_cursor.unwrap_or(binding.value.len());
                start + inner.min(disp_len)
            } else {
                self.buffer.len()
            }
        } else {
            self.buffer.len()
        };
    }
}
