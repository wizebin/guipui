use std::path::Path;
use std::process::{Command, Stdio};

/// Its name and what it was asked to do, without where it is or what with.
fn described(command: &Command) -> String {
    let program = Path::new(command.get_program()).file_name().unwrap_or_default().to_string_lossy().into_owned();
    let mut words = command.get_args().map(|word| word.to_string_lossy().into_owned()).peekable();
    if words.next_if(|word| word == "-s").is_some() {
        words.next();
    }
    match words.next().filter(|word| !word.starts_with('-')) {
        Some(doing) => format!("{program} {doing}"),
        None => program,
    }
}

fn failed(command: &Command) -> String {
    format!("`{}` failed. What it said is above", described(command))
}

/// Shows what it says as it says it.
pub fn show(command: &mut Command) -> Result<(), String> {
    let ended = command.status().map_err(|why| format!("{} couldn't be started: {why}", described(command)))?;
    if ended.success() { Ok(()) } else { Err(failed(command)) }
}

pub fn heard(command: &mut Command) -> Result<String, String> {
    let ended = command.stderr(Stdio::inherit()).output();
    let ended = ended.map_err(|why| format!("{} couldn't be started: {why}", described(command)))?;
    if !ended.status.success() {
        return Err(failed(command));
    }
    Ok(String::from_utf8_lossy(&ended.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use super::described;

    #[test]
    fn a_command_is_told_of_by_what_it_does() {
        assert_eq!(described(Command::new("/sdk/adb").args(["-s", "emulator-5554", "install", "-r"])), "adb install");
        assert_eq!(described(Command::new("open").args(["-a", "Simulator"])), "open");
    }
}
