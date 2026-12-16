//! 原生收集诊断。命令行入口在单实例检查和图形窗口初始化之前运行。

pub const ARG: &str = "--collect-diagnostics";

pub fn requested(mut args: impl Iterator<Item = String>) -> bool {
    args.any(|arg| arg == ARG)
}

/// 应用内按钮启动一次独立的收集进程，当前岛仔可以继续运行。
pub fn launch() -> std::io::Result<()> {
    std::process::Command::new(std::env::current_exe()?)
        .arg(ARG)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_explicit_switch_starts_collection() {
        assert!(requested(
            ["daozai.exe".to_string(), ARG.to_string()].into_iter()
        ));
        assert!(!requested(
            ["daozai.exe".to_string(), "--settings".to_string()].into_iter()
        ));
    }
}
