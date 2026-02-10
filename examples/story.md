# Input Nexus 交互故事

以下是一个命令面板中的典型交互，帮助理解如何用 Input Nexus 构建 story-drive 示例。

1. **首次启动**：组件注册了以下命令：
   * `br add <addr> [comment]`（LLDB API）
   * `br del <id>`（LLDB API）
   * `bp save <addr>`（本地保存）
   * `continue`、`connect`（lldb context）

2. **输入 `br`**，系统调用 `InputController.suggest("br")`：
   * 完成候选：`br add`, `br del`, `bp save`（按 context 分组）。
   * `InputState.completion_candidates` 填入前三条，`placeholder_bindings` 记录 `<addr>` 等占位。
   * 渲染层在 UI 上显示候选列表与占位提示。

3. **按下 Tab**（`InputKey::Tab`）：
   * Input Nexus 自动选择首个候选 `br add <addr>`.
   * Buffer 变为 `br add `，`cursor` 跳至 `<addr>` 位置。
   * `placeholder_bindings` 记录 `<addr>`，渲染层在该字段下展示 `请输入地址`。

4. **输入 `0x2000` 并再次 Tab**：
   * `InputState` 将 `<addr>` 绑定为 `0x2000`，Tab 跳转到 `[comment]` 占位。
   * 若未输入 comment，默认值可提示 `可选描述`。
   * `InputResult::Suggestions` 可以包含 `bp save 0x2000`，供用户选择。

5. **历史浏览**：
   * 按 `Up` 键，`InputState.step(InputKey::Up)` 从 `history` 抽出 `br add 0x1000 --note`。
   * 强调历史作为 source，为未来的补全供参考（score/权重可扩展）。

6. **执行命令**：
   * Enter 后 `InputController.handle_key(InputKey::Enter)` 返回 `InputResult::Completed("br add 0x2000 --force")`。
   * `App` 或其他消费者根据 `CommandContext` 决定是调用 LLDB API 还是内部逻辑。

7. **动态注册**：
   * 运行时注册 `CommandContext` `bp` 及多个 script `CommandSpec`，让 `suggest` 整合在一个数据驱动上下文。
   * 再也不需要渲染层拆分字符串，所有匹配集中于 Input Nexus。
