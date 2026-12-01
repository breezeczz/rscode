#![cfg_attr(windows, windows_subsystem = "windows")]
#[cfg(windows)]
use rscode::{backup, editor, platform, workspace_search};
#[cfg(windows)]
mod workbench;
#[cfg(windows)]
fn launch() -> Result<(), String> {
    use std::{ffi::OsStr, path::PathBuf};
    let mut args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.as_slice() == [OsStr::new("--list-commands")] {
        println!(
            "{}",
            serde_json::to_string(&workbench::command_ids()).unwrap()
        );
        return Ok(());
    }
    let mut user_data = None;
    if let Some(i) = args.iter().position(|s| s == OsStr::new("--user-data-dir")) {
        if i + 1 >= args.len() {
            return Err("--user-data-dir requires a path".into());
        }
        args.remove(i);
        user_data = Some(PathBuf::from(args.remove(i)));
    }
    if args.first().is_some_and(|a| a == OsStr::new("--benchmark")) {
        if args.len() != 3 {
            return Err("Usage: rscode --benchmark <file> <report.json>".into());
        }
        return workbench::run(
            vec![PathBuf::from(&args[1])],
            Some((&args[2]).into()),
            None,
            None,
        );
    }
    if args
        .first()
        .is_some_and(|a| a == OsStr::new("--layout-check"))
    {
        if args.len() != 6 {
            return Err("Usage: rscode --layout-check <folder> <file> <editor|split|search|brackets|margins|wrap-indicator|wrap-scroll|heights|height-zoom|height-decor|height-zones|height-split> <scale> <report.json>".into());
        }
        let scale = args[4]
            .to_string_lossy()
            .parse::<f64>()
            .map_err(|e| e.to_string())?;
        if !matches!(scale, 1.0 | 1.5) {
            return Err("Expected 1 or 1.5".into());
        }
        return workbench::run(
            vec![(&args[1]).into(), (&args[2]).into()],
            None,
            Some(workbench::CheckOptions {
                scene: args[3].to_string_lossy().into(),
                scale,
                output: (&args[5]).into(),
            }),
            None,
        );
    }
    workbench::run(
        args.into_iter().map(PathBuf::from).collect(),
        None,
        None,
        user_data,
    )
}
#[cfg(windows)]
fn main() {
    if let Err(e) = launch() {
        rfd::MessageDialog::new()
            .set_title("rsCode")
            .set_description(e)
            .show();
    }
}
#[cfg(not(windows))]
fn main() {
    eprintln!("The rsCode workbench requires Windows.");
}
