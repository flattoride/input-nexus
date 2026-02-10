use crossterm::{
    event::{self, DisableMouseCapture, EnableMouseCapture, Event as CEvent, KeyCode},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode},
};
use input_nexus::context::CommandContext;
use input_nexus::controller::InputController;
use input_nexus::register_templates;
use input_nexus::state::InputKey;
use ratatui::{
    Frame, Terminal,
    backend::CrosstermBackend,
    layout::{Constraint, Direction, Layout},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, List, ListItem, Paragraph, Wrap},
};
use std::io::{Result, stdout};
use std::time::Duration;

fn main() -> Result<()> {
    enable_raw_mode()?;
    let mut stdout = stdout();
    execute!(stdout, EnableMouseCapture)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    input_nexus::init_tracing("logs/input-nexus.log");
    let mut controller = InputController::new();
    controller.register_context(CommandContext::new("debugger", "调试器命令").with_prefix("dbg> "));
    controller.register_context(CommandContext::new("bp", "断点管理").with_prefix("bp "));
    controller.register_context(CommandContext::new("internal", "脚本/控制命令").with_prefix(":"));
    register_templates!(controller, [
        "connect" => "debugger" => "connect <url>" => "连接目标（示例）",
        "continue" => "debugger" => "continue" => "继续运行（示例）",
        "pause" => "debugger" => "pause" => "暂停（示例）",
        "disasm" => "debugger" => "disasm <addr> [count]" => "反汇编（示例）",
        "bp_save" => "bp" => "bp save <addr>" => "保存断点",
        "bp_unsave" => "bp" => "bp unsave <addr>" => "移除保存断点",
        "palette" => "internal" => ":palette" => "打开命令面板",
    ]);

    let res = run(&mut terminal, &mut controller);
    let _ = terminal.clear();
    disable_raw_mode()?;
    execute!(terminal.backend_mut(), DisableMouseCapture)?;
    terminal.show_cursor()?;
    res
}

fn run(
    terminal: &mut Terminal<CrosstermBackend<std::io::Stdout>>,
    controller: &mut InputController,
) -> Result<()> {
    loop {
        terminal.draw(|f| render(controller, f))?;
        if event::poll(Duration::from_millis(120))? {
            if let CEvent::Key(key_event) = event::read()? {
                if key_event.code == KeyCode::Char('c')
                    && key_event
                        .modifiers
                        .contains(crossterm::event::KeyModifiers::CONTROL)
                {
                    break;
                }
                let key = match key_event.code {
                    KeyCode::Char('w')
                        if key_event
                            .modifiers
                            .contains(crossterm::event::KeyModifiers::CONTROL) =>
                    {
                        InputKey::CtrlW
                    }
                    KeyCode::Char(ch) => InputKey::Char(ch),
                    KeyCode::Enter => InputKey::Enter,
                    KeyCode::Tab => InputKey::Tab,
                    KeyCode::Backspace => InputKey::Backspace,
                    KeyCode::Up => InputKey::Up,
                    KeyCode::Down => InputKey::Down,
                    _ => continue,
                };
                controller.handle_key(key);
            }
        }
    }
    Ok(())
}

fn render(controller: &InputController, f: &mut Frame) {
    let size = f.size();
    let vertical = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Length(3),
            Constraint::Percentage(62),
            Constraint::Length(3),
        ])
        .split(size);

    let header = Paragraph::new(Line::from(vec![Span::styled(
        "Input Nexus Story Demo",
        Style::default()
            .fg(Color::Yellow)
            .add_modifier(Modifier::BOLD),
    )]))
    .block(
        Block::default()
            .title(Span::raw("Ctrl+C 退出 · Tab 补全 · Up 历史"))
            .borders(Borders::ALL),
    )
    .wrap(Wrap { trim: true });
    f.render_widget(header, vertical[0]);

    let state = controller.state();
    let buffer = Paragraph::new(Line::from(vec![
        Span::styled("Buffer: ", Style::default().fg(Color::Blue)),
        Span::raw(&state.buffer),
    ]))
    .block(Block::default().title("当前输入").borders(Borders::ALL));

    let placeholder_text = if state.placeholder_bindings.is_empty() {
        vec![Line::from(Span::raw("暂无占位"))]
    } else {
        state
            .placeholder_bindings
            .iter()
            .enumerate()
            .map(|(idx, binding)| {
                let is_active = Some(idx) == state.active_placeholder;
                let label_style = if is_active {
                    Style::default()
                        .fg(Color::Green)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(Color::Magenta)
                };
                Line::from(vec![
                    Span::styled(format!("{:<8}", binding.spec.name), label_style),
                    Span::raw(" "),
                    Span::styled(binding.display(), Style::default().fg(Color::Yellow)),
                    Span::raw(" "),
                    Span::raw(&binding.spec.description),
                ])
            })
            .collect()
    };
    let placeholder = Paragraph::new(placeholder_text)
        .block(Block::default().title("占位提示").borders(Borders::ALL));

    let horizontal = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(vertical[1]);
    f.render_widget(buffer, horizontal[0]);
    f.render_widget(placeholder, horizontal[1]);

    let label_width = 8;
    let available = horizontal[0].width.saturating_sub(label_width as u16 + 2) as usize;
    let cursor_offset = state.cursor.min(available);
    let cursor_x = horizontal[0].x + 1 + label_width as u16 + cursor_offset as u16;
    let cursor_y = horizontal[0].y + 1;
    f.set_cursor(
        cursor_x.min(horizontal[0].x + horizontal[0].width - 1),
        cursor_y,
    );

    let bottom_chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(60), Constraint::Percentage(40)])
        .split(vertical[2]);

    let candidates: Vec<ListItem> = if state.completion_candidates.is_empty() {
        vec![ListItem::new(Line::from(Span::raw("暂无匹配")))]
    } else {
        state
            .completion_candidates
            .iter()
            .map(|spec| ListItem::new(Line::from(Span::raw(spec.preview()))))
            .collect()
    };
    let candidate_list = List::new(candidates)
        .block(Block::default().borders(Borders::ALL).title("候选命令"))
        .highlight_style(
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        );
    f.render_widget(candidate_list, bottom_chunks[0]);

    let history_items: Vec<ListItem> = if state.history.is_empty() {
        vec![ListItem::new(Line::from(Span::raw("暂无历史")))]
    } else {
        state
            .history
            .iter()
            .rev()
            .take(5)
            .map(|entry| ListItem::new(Line::from(Span::raw(entry.clone()))))
            .collect()
    };
    let history_list =
        List::new(history_items).block(Block::default().borders(Borders::ALL).title("历史记录"));
    f.render_widget(history_list, bottom_chunks[1]);

    let footer = Paragraph::new(Line::from(Span::raw(
        "🔹 试试输入 br → Tab → 0x2000 → Tab → Enter",
    )))
    .block(Block::default().borders(Borders::ALL));
    f.render_widget(footer, vertical[3]);
}
