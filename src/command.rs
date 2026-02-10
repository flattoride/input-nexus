use std::fmt;

/// 描述模板占位符（`<addr>`/`<comment>`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlaceholderSpec {
    /// 占位名称。
    pub name: String,
    /// 描述/提示。
    pub description: String,
    /// 默认值（可用于 Tab 填充）。
    pub default: Option<String>,
    /// 是否为必填字段。
    pub required: bool,
    /// 可选值列表（用于渲染器提供选择/过滤）。
    pub choices: Vec<String>,
}

impl PlaceholderSpec {
    /// 创建占位符。
    pub fn new(name: impl Into<String>, description: impl Into<String>, required: bool) -> Self {
        Self {
            name: name.into(),
            description: description.into(),
            default: None,
            required,
            choices: Vec::new(),
        }
    }

    /// 设置默认值。
    pub fn with_default(mut self, default: impl Into<String>) -> Self {
        self.default = Some(default.into());
        self
    }

    /// 设置可选值。
    pub fn with_choices(mut self, choices: Vec<String>) -> Self {
        self.choices = choices;
        self
    }
}

/// 单条命令定义。
#[derive(Clone, Debug)]
pub struct CommandSpec {
    pub id: String,
    pub context_id: String,
    /// Optional group label for UI grouping (e.g. "Scripts", "LLDB Builtin", "ASLR").
    pub group: Option<String>,
    pub template: String,
    pub description: String,
    pub placeholders: Vec<PlaceholderSpec>,
    pub allows_empty_result: bool,
}

impl CommandSpec {
    /// 构建基本模板。
    pub fn new(
        id: impl Into<String>,
        context_id: impl Into<String>,
        template: impl Into<String>,
        description: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            context_id: context_id.into(),
            group: None,
            template: template.into(),
            description: description.into(),
            placeholders: Vec::new(),
            allows_empty_result: false,
        }
    }

    /// Set a UI grouping label for this command.
    pub fn with_group(mut self, group: impl Into<String>) -> Self {
        self.group = Some(group.into());
        self
    }

    /// 设置占位符。
    pub fn with_placeholders(mut self, placeholders: Vec<PlaceholderSpec>) -> Self {
        self.placeholders = placeholders;
        self
    }

    /// 允许执行时不写入任何值。
    pub fn with_allows_empty(mut self, allows: bool) -> Self {
        self.allows_empty_result = allows;
        self
    }

    /// 简单匹配策略，匹配模板前缀或包含。
    pub fn matches(&self, input: &str) -> bool {
        let lower = input.to_ascii_lowercase();
        let template = self.template.to_ascii_lowercase();
        template.starts_with(&lower) || template.contains(&lower)
    }

    /// 渲染默认展示（`br add <addr>` 等）。
    pub fn preview(&self) -> String {
        if self.placeholders.is_empty() {
            self.template.clone()
        } else {
            let placeholders = self
                .placeholders
                .iter()
                .map(|p| {
                    if p.required {
                        format!("<{}>", p.name)
                    } else {
                        format!("[{}]", p.name)
                    }
                })
                .collect::<Vec<_>>()
                .join(" ");
            format!("{} {}", self.template, placeholders)
        }
    }
}

/// 解析命令模板字符串，提取 template 与占位符。
pub fn parse_command_spec(
    id: impl Into<String>,
    context_id: impl Into<String>,
    template_str: &str,
    description: impl Into<String>,
) -> CommandSpec {
    let tokens = template_str.split_whitespace();
    let mut base = Vec::new();
    let mut placeholders = Vec::new();
    for token in tokens {
        match token.chars().next() {
            Some('<') if token.ends_with('>') => {
                let name = token.trim_matches(|c| c == '<' || c == '>');
                placeholders.push(PlaceholderSpec::new(name, name, true));
            }
            Some('[') if token.ends_with(']') => {
                let name = token.trim_matches(|c| c == '[' || c == ']');
                placeholders.push(PlaceholderSpec::new(name, name, false));
            }
            _ => base.push(token),
        }
    }
    CommandSpec::new(id, context_id, base.join(" "), description).with_placeholders(placeholders)
}

impl fmt::Display for CommandSpec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} - {}", self.template, self.description)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_template_for_placeholders() {
        let spec = parse_command_spec("test", "ctx", "cmd sub <addr> [comment]", "desc");
        assert_eq!(spec.template, "cmd sub");
        assert_eq!(spec.placeholders.len(), 2);
        assert!(spec.placeholders[0].required);
    }
}
