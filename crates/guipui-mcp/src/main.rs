use std::process::ExitCode;

use guipui_mcp::attach::{attach, running};

const HELP: &str = "guipui-mcp list            applications that clients can attach to
guipui-mcp attach <name>   talks MCP with one over stdin and stdout";

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let done = match words[..] {
        ["list"] => running().map(|found| {
            for application in found {
                println!("{}-{}", application.name, application.process);
            }
        }),
        ["attach", name] => attach(name),
        _ => {
            eprintln!("{HELP}");
            return ExitCode::FAILURE;
        }
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("guipui-mcp: {why}");
            ExitCode::FAILURE
        }
    }
}
