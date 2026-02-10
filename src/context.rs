use std::fmt;

/// 区分不同命令源的上下文定义。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandContext {
    /// 上下文唯一标识，如 `lldb`、`internal`、`bp` 等。
    pub id: String,
    /// 默认前缀，仅在渲染器需要时提示。
    pub prefix: Option<String>,
    /// 描述信息（用于 Palette / tooltip）。
    pub description: String,
    /// 当前上下文的匹配策略。
    pub matching: MatchingMode,
    /// 补全提示，比如 `lldb>`、`bp save <addr>`。
    pub completion_hint: Option<String>,
}

impl CommandContext {
    /// 创建简单上下文。
    pub fn new(id: impl Into<String>, description: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            prefix: None,
            description: description.into(),
            matching: MatchingMode::Prefix,
            completion_hint: None,
        }
    }

    /// 为该上下文添加前缀提示（例如 `lldb> `、`:` 等）。
    pub fn with_prefix(mut self, prefix: impl Into<String>) -> Self {
        self.prefix = Some(prefix.into());
        self
    }

    /// 设置匹配策略（前缀/模糊），方便在不同渲染器中调整过滤体验。
    pub fn with_matching(mut self, matching: MatchingMode) -> Self {
        self.matching = matching;
        self
    }
}

impl fmt::Display for CommandContext {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({})", self.id, self.description)
    }
}

/// 匹配策略。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MatchingMode {
    /// 以前缀匹配。
    Prefix,
    /// 模糊/包含匹配。
    Fuzzy,
}
