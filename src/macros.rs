/// 解析一条命令模板，生成 `CommandSpec`。
#[macro_export]
macro_rules! command_spec {
    ($id:expr, $context:expr, $template:expr, $description:expr) => {
        $crate::command::parse_command_spec($id, $context, $template, $description)
    };
}

/// 解析多条命令模板，返回 `Vec<CommandSpec>`，常用于批量加载。
#[macro_export]
macro_rules! command_set {
    ($( $id:expr => $context:expr => $template:expr => $desc:expr ),+ $(,)?) => {{
        vec![
            $(
                $crate::command_spec!($id, $context, $template, $desc)
            ),+
        ]
    }};
}

/// 将一组模板直接注册到 `InputController`（或其他实现了 `register_command` 的对象）。
#[macro_export]
macro_rules! register_templates {
    ($controller:expr, [$( $id:expr => $context:expr => $template:expr => $desc:expr ),* $(,)? ]) => {
        $(
            $controller.register_command($crate::command_spec!($id, $context, $template, $desc));
        )*
    };
}
