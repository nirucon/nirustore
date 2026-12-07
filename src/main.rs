//! NIRUSTORE: the update centre and app store of the NIRUX desktop.
mod app;
mod draw;
mod gui;
mod keymap;
mod worker;

use nirustore::model::{self, Source};
use std::sync::Arc;

const HELP: &str = "NIRUSTORE, updates and extras for the NIRUX desktop

Usage:
  nirustore [VIEW]           the window (one window: a second start raises it)
                             VIEW: updates, store, installed, history, fleet
  nirustore --updates        the window, on the Updates view (for the bar)
  nirustore --check [--json] [--offline]
                             check everything and print what can be updated
                             (exit 0: nothing, 10: updates waiting)
  nirustore --version

In the window: Tab or 1-4 and 6 switch views (6: the fleet), u updates everything, Return
updates or installs the selected item, Space marks, Delete removes,
/ searches (in Store just type), c shows release notes, F5 checks again,
Ctrl+Q quits. Nothing is installed without showing the commands first;
sudo asks for the password in the window and it is never stored.";

fn fail(msg: &str) -> ! {
    eprintln!("nirustore: {msg}");
    std::process::exit(1)
}

fn check(json: bool, offline: bool) {
    let sys: Arc<dyn nirustore::sys::Sys> = Arc::new(nirustore::sys::RealSys);
    let s = nirustore::check::all(sys, !offline, false);
    nirustore::check::save_cache(&s);
    let ups = s.updates();
    if json {
        let v = serde_json::json!({
            "distro": s.distro,
            "system": s.os_name,
            "updates": ups,
            "reboot": s.reboot(),
            "notes": s.notes(),
            "nirux": s.nirux(),
        });
        println!("{}", serde_json::to_string_pretty(&v).unwrap_or_default());
    } else {
        let sum = model::summarise(&ups);
        println!("{} ({})", s.os_name, s.distro.manager());
        println!("{}", model::headline(&sum, &ups));
        for src in Source::ALL {
            let g: Vec<_> = ups.iter().filter(|i| i.source == src).collect();
            if g.is_empty() {
                continue;
            }
            println!("\n{}", src.label());
            for i in g {
                let tags: Vec<String> = i.tags.iter().map(|t| t.label()).collect();
                println!(
                    "  {:<28} {:<36} {}",
                    i.name,
                    i.version_line(),
                    tags.join(" ")
                );
            }
        }
        if let Some(r) = s.reboot() {
            println!("\n{r}");
        }
        for n in s.notes() {
            println!("{n}");
        }
        for (p, d) in &s.parts {
            if !d.ok {
                println!("{}: {}", p.label().to_lowercase(), d.message);
            }
        }
    }
    std::process::exit(if ups.iter().any(|i| i.actionable()) {
        10
    } else {
        0
    });
}

/// NIRUX installs `nirux` and the extras in ~/.local/bin. A session started
/// from a display manager, a launcher or ssh may not have it in PATH: add it
/// (before any thread starts) so the checks and the runs find them.
fn add_local_bin_to_path() {
    let Some(home) = std::env::var_os("HOME") else {
        return;
    };
    let bin = std::path::Path::new(&home).join(".local/bin");
    let path = std::env::var_os("PATH").unwrap_or_default();
    if !bin.is_dir() || std::env::split_paths(&path).any(|p| p == bin) {
        return;
    }
    let mut parts = vec![bin];
    parts.extend(std::env::split_paths(&path));
    if let Ok(joined) = std::env::join_paths(parts) {
        std::env::set_var("PATH", joined);
    }
}

fn main() {
    nirukit::app::init("nirustore");
    add_local_bin_to_path();
    let started = std::time::Instant::now();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut view = app::View::Updates;
    match args.first().map(String::as_str) {
        Some("--version" | "-V") => {
            println!("NIRUSTORE {}", env!("CARGO_PKG_VERSION"));
            return;
        }
        Some("--help" | "-h") => {
            println!("{HELP}");
            return;
        }
        Some("--check") => {
            check(
                args.iter().any(|a| a == "--json"),
                args.iter().any(|a| a == "--offline"),
            );
            return;
        }
        Some(a) => match app::View::parse(a) {
            Some(v) => view = v,
            None => fail(&format!("unknown option or view {a} (try --help)")),
        },
        None => {}
    }
    const CLAIM: &str = "_NIRUSTORE_RUNNING";
    let (c, screen_no) = match x11rb::connect(None) {
        Ok(c) => c,
        Err(e) => fail(&format!("cannot open the display: {e}")),
    };
    let what = if args.is_empty() { "" } else { view.label() };
    if std::env::var_os("NIRUSTORE_MULTI").is_none()
        && gui::x::raise_running(
            &c,
            screen_no,
            CLAIM,
            gui::shell::request_prop(),
            &what.to_lowercase(),
        )
    {
        if gui::shell::trace_on() {
            eprintln!("trace|instance|raised");
        }
        return;
    }
    let screen = gui::x::screen_of(&c, screen_no);
    let sys: Arc<dyn nirustore::sys::Sys> = Arc::new(nirustore::sys::RealSys);
    let mut a = app::StoreApp::new(sys, view);
    if std::env::var_os("NIRUSTORE_TIMING").is_some() {
        eprintln!(
            "nirustore: state read after {:.1} ms",
            started.elapsed().as_secs_f64() * 1000.0
        );
    }
    let w = (screen.0 * 65 / 100).clamp(860, 1280) as u16;
    let h = (screen.1 * 72 / 100).clamp(580, 860) as u16;
    let opts = gui::shell::Opts {
        title: "NIRUSTORE",
        class: "nirustore",
        size: (w, h),
        pos: ((screen.0 - w as i32) / 2, (screen.1 - h as i32) / 2),
        min: (760, 520),
        kind: gui::x::Kind::Normal,
        icon: gui::icons,
        watch: Vec::new(),
        claim: Some(CLAIM),
        conn: Some((c, screen_no)),
    };
    if let Err(e) = gui::shell::run(&mut a, opts, started) {
        eprintln!("nirustore: {e}");
        std::process::exit(1);
    }
}
