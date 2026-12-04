// Always a windowed program: no console window opens (also when started from Explorer).
#![windows_subsystem = "windows"]
//! NapkinUML: a small UML diagram editor.
//!
//! Options:
//!   --screenshot <file.png>  draw about 120 frames, save the window as PNG and exit
//!   --new                    start with an empty project (used by Window > New Window)
//!   --diagram <n>            open the n-th example diagram first (0-13)
//!   <file.umlp>              open a saved project
//!   <folder>                 the source folder the AI Assistant (Claude Code) may read,
//!                            like `code .`: `napkinuml .`
//!   --ai <request> --ai-out <out.umlp> [<file.umlp>] [<folder>]
//!                            ask the AI agent (as set in the AI Assistant) to draw or change
//!                            the first diagram, save the result and exit without a window;
//!                            the agent's reply goes to <out.umlp>.txt
//!   --mcp-stdio              pass MCP messages between standard input/output and the MCP
//!                            server of the running window (Application Options > MCP Server)

mod ai;
mod app;
mod assoc;
mod conn_create;
mod emf;
mod mindlayout;
mod fonts;
mod i18n;
mod model;
mod palette;
mod picture;
mod offscreen;
mod print;
mod render;
mod seq;
mod mcp;
mod settings;
mod update;

use std::path::PathBuf;

fn main() -> eframe::Result<()> {
    let mut screenshot: Option<PathBuf> = None;
    let mut empty = false;
    let mut open: Option<PathBuf> = None;
    let mut workspace: Option<PathBuf> = None;
    let mut start_diagram: Option<usize> = None;
    let mut ai_request: Option<String> = None;
    let mut ai_out: Option<PathBuf> = None;
    let mut mcp_stdio = false;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--screenshot" => screenshot = args.next().map(PathBuf::from),
            "--new" => empty = true,
            "--ai" => ai_request = args.next(),
            "--ai-out" => ai_out = args.next().map(PathBuf::from),
            "--mcp-stdio" => mcp_stdio = true,
            "--diagram" => start_diagram = args.next().and_then(|n| n.parse().ok()),
            other if !other.starts_with("--") => match launch_arg(other) {
                LaunchArg::Workspace(p) => workspace = Some(p),
                LaunchArg::Project(p) => open = Some(p),
            },
            _ => {}
        }
    }

    if mcp_stdio {
        mcp::stdio_bridge(settings::Settings::load().mcp_port);
        return Ok(());
    }

    if let (Some(req), Some(out)) = (ai_request, ai_out) {
        let s = settings::Settings::load();
        let msg = match ai::headless(&s, &req, open.as_deref(), workspace.as_deref(), &out) {
            Ok(m) => m,
            Err(e) => format!("ERROR: {e}"),
        };
        let _ = std::fs::write(out.with_extension("umlp.txt"), msg);
        return Ok(());
    }

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("NapkinUML")
        .with_inner_size([1360.0, 820.0])
        .with_icon(std::sync::Arc::new(app_icon()))
        .with_min_inner_size([800.0, 500.0]);
    if screenshot.is_some() {
        // never steal focus from the person while a check runs
        viewport = viewport.with_active(false);
        #[cfg(target_os = "windows")]
        {
            viewport = viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    }

    // The window comes back where it was last closed (eframe `persistence`);
    // a screenshot check neither uses nor overwrites that saved place.
    #[allow(unused_mut)]
    let mut options = eframe::NativeOptions {
        viewport,
        run_and_return: false,
        persist_window: screenshot.is_none(),
        ..Default::default()
    };
    #[cfg(target_os = "macos")]
    if screenshot.is_some() {
        options.event_loop_builder = Some(Box::new(|builder| {
            use winit::platform::macos::EventLoopBuilderExtMacOS;
            builder.with_activate_ignoring_other_apps(false);
        }));
    }

    eframe::run_native("NapkinUML", options, Box::new(move |cc| Ok(Box::new(app::UmlApp::new(cc, screenshot, empty, open, workspace, start_diagram)))))
}

/// What a plain command-line argument names.
enum LaunchArg {
    /// A folder: the source folder the AI Assistant may read (absolute).
    Workspace(PathBuf),
    /// Anything else: a project file to open.
    Project(PathBuf),
}

fn launch_arg(arg: &str) -> LaunchArg {
    let p = PathBuf::from(arg);
    match p.canonicalize() {
        Ok(abs) if abs.is_dir() => LaunchArg::Workspace(abs),
        _ => LaunchArg::Project(p),
    }
}

/// The window and taskbar icon, from the pictures in icons/ (the Mac picture on macOS).
fn app_icon() -> egui::IconData {
    #[cfg(target_os = "macos")]
    let bytes: &[u8] = include_bytes!("../icons/napkin-uml-1024.png");
    #[cfg(not(target_os = "macos"))]
    let bytes: &[u8] = include_bytes!("../icons/napkin-uml-256.png");
    match image::load_from_memory_with_format(bytes, image::ImageFormat::Png) {
        Ok(img) => {
            let img = img.to_rgba8();
            let (width, height) = img.dimensions();
            egui::IconData { rgba: img.into_raw(), width, height }
        }
        Err(_) => egui::IconData::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_argument_is_the_workspace() {
        let dir = std::env::temp_dir();
        match launch_arg(dir.to_str().unwrap()) {
            LaunchArg::Workspace(p) => assert_eq!(p, dir.canonicalize().unwrap()),
            LaunchArg::Project(_) => panic!("a folder must be the workspace"),
        }
    }

    #[test]
    fn dot_is_the_current_folder() {
        match launch_arg(".") {
            LaunchArg::Workspace(p) => assert_eq!(p, std::env::current_dir().unwrap().canonicalize().unwrap()),
            LaunchArg::Project(_) => panic!("\".\" must be the workspace"),
        }
    }

    #[test]
    fn anything_else_is_a_project_file() {
        assert!(matches!(launch_arg("missing.umlp"), LaunchArg::Project(p) if p == PathBuf::from("missing.umlp")));
    }
}
