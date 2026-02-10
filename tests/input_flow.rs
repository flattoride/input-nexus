use input_nexus::{InputController, InputKey, InputPhase, command_set};

fn build_controller() -> InputController {
    let specs = command_set![
        "br_add" => "lldb" => "br add <addr> [comment]" => "添加断点",
        "br_del" => "lldb" => "br del <id>" => "删除断点",
        "continue" => "lldb" => "continue" => "继续运行",
    ];
    InputController::with_registry(specs)
}

#[test]
fn tab_selects_command_then_enters_placeholder_editing() {
    let mut controller = build_controller();
    controller.handle_key(InputKey::Char('b'));
    controller.handle_key(InputKey::Tab);
    assert_eq!(controller.state().phase, InputPhase::SelectingCommand);
    controller.handle_key(InputKey::Enter);
    assert_eq!(controller.state().phase, InputPhase::EditingPlaceholder);
    assert_eq!(controller.state().placeholder_bindings.len(), 2);
    assert_eq!(controller.state().active_placeholder, Some(0));
}

#[test]
fn backspace_steps_out_after_placeholder_clears() {
    let mut controller = build_controller();
    controller.handle_key(InputKey::Char('b'));
    controller.handle_key(InputKey::Tab);
    controller.handle_key(InputKey::Enter);
    controller.handle_key(InputKey::Char('1'));
    controller.handle_key(InputKey::Char('2'));
    // 删除一位后仍在占位编辑阶段
    controller.handle_key(InputKey::Backspace);
    assert_eq!(controller.state().phase, InputPhase::EditingPlaceholder);
    // 再删除一位后（占位内容为空）仍保持占位编辑阶段
    controller.handle_key(InputKey::Backspace);
    assert_eq!(controller.state().phase, InputPhase::EditingPlaceholder);
    // 占位为空时再按一次 Backspace 才会退出占位编辑并回到 Idle
    controller.handle_key(InputKey::Backspace);
    assert_eq!(controller.state().phase, InputPhase::Idle);
    assert!(controller.state().selected_command.is_none());
}

#[test]
fn tab_without_match_returns_suggestions_only() {
    let mut controller = build_controller();
    controller.handle_key(InputKey::Char('x'));
    let result = controller.handle_key(InputKey::Tab);
    assert_eq!(controller.state().phase, InputPhase::Idle);
    match result {
        input_nexus::state::InputResult::Suggestions(s) => assert!(s.is_empty()),
        other => panic!("expected Suggestions, got {other:?}"),
    }
}
