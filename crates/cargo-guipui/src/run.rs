use std::process::{Command, Stdio};

fn described(command: &Command) -> String {
    command.get_program().to_string_lossy().into_owned()
}

/// Shows what it says as it says it.
pub fn show(command: &mut Command) -> Result<(), String> {
    let ended = command.status().map_err(|why| format!("{} couldn't be started: {why}", described(command)))?;
    if ended.success() { Ok(()) } else { Err(format!("{} didn't manage it", described(command))) }
}

pub fn heard(command: &mut Command) -> Result<String, String> {
    let ended = command.stderr(Stdio::inherit()).output();
    let ended = ended.map_err(|why| format!("{} couldn't be started: {why}", described(command)))?;
    if !ended.status.success() {
        return Err(format!("{} didn't manage it", described(command)));
    }
    Ok(String::from_utf8_lossy(&ended.stdout).into_owned())
}
