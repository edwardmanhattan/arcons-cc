//! `cargo run -p ops` — the operations app's command line.
//!
//! The order is the desk's: answer `--version`, `--self-check`, `--scenes` and `--compare` before
//! anything opens a log, a configuration or a window; then hand Rune its own flags. `--snap` and
//! `--scene` are Rune's, and a capture that swallowed them would succeed at producing nothing.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use ops::deployment::{self, Deployment, Refused};
use ops::http::Client;

const USAGE: &str = "\
  --self-check      what is configured, and whether the register can be read
  --credentials P   read this credential file instead of the one config.toml names
  --version         the version, no window
  --scenes          the scene names this binary can render, one per line
  --scene NAME      render a named scene (Rune's flag)
  --snap PATH       render a scene to a PNG with no window (Rune's flag)
  --compare PATH    compare --image against this golden, within the scene's golden bounds
  --image PATH      the capture --compare compares
  --tolerance N     how far one channel may differ, in 255ths
  --budget N        how many pixels may change by more than one step
  --rounding N      how many pixels may differ by exactly one step";

fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().skip(1).collect();

    // `--credentials` is ours; everything else is Rune's or a known flag below. Remove it before Rune
    // sees the arguments, and never put the path in a log line.
    if let Some(index) = args.iter().position(|arg| arg == "--credentials") {
        if index + 1 >= args.len() {
            return usage_error("--credentials needs a path");
        }
        let path = PathBuf::from(args.remove(index + 1));
        args.remove(index);
        deployment::set_credential_override(path);
    }

    match args.first().map(String::as_str) {
        Some("--version") => {
            println!("arcons ops {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Some("--self-check") => self_check(),
        Some("--scenes") => {
            for &(name, _) in ops::scene::SCENES {
                println!("{name}");
            }
            ExitCode::SUCCESS
        }
        Some("--compare") => compare(&args[1..]),
        Some("--image") => usage_error(
            "--image goes with --compare GOLDEN, e.g. \
             --compare fixtures/golden/ops/register.png --image out/ops-register.png",
        ),
        Some(flag) if flag.starts_with('-') => open(args),
        Some(flag) => {
            eprintln!("ops: unknown argument {flag}\n\n{USAGE}");
            ExitCode::from(64)
        }
        None => open(args),
    }
}

/// Open the window. The capture state and the scene catalog are the app's, not the screen's.
fn open(args: Vec<String>) -> ExitCode {
    ops::ui::run(args, ops::scene::sample, ops::scene::SCENES)
}

fn self_check() -> ExitCode {
    println!("client       arcons ops {}", env!("CARGO_PKG_VERSION"));
    let Some(dir) = ops::identity::config_dir() else {
        eprintln!("config       no config directory (set XDG_CONFIG_HOME or HOME)");
        return ExitCode::from(1);
    };
    println!("config       {}", dir.display());

    let deployment = match Deployment::load() {
        Ok(deployment) => deployment,
        Err(Refused::NoDeployment { .. } | Refused::HalfCredential) => {
            eprintln!("config       no deployment or half a credential");
            return ExitCode::from(1);
        }
        Err(Refused::Credential(refused)) => {
            eprintln!("credential   {refused}");
            return ExitCode::from(2);
        }
    };
    println!("deployment   {}", deployment.minos.base_url());

    let mut client = match Client::from_deployment(&deployment) {
        Ok(client) => client,
        Err(error) => {
            eprintln!("login        {error}");
            return ExitCode::from(3);
        }
    };
    println!("login        ok");

    match client.operations() {
        Ok(operations) => {
            println!("operations   {} live", operations.len());
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("operations   {error}");
            ExitCode::from(4)
        }
    }
}

/// `--compare GOLDEN --image PATH`: one ops capture against one ops golden.
///
/// The counting is `arcons_cc::verify::compare`, the same function the wall and the desk use; the bounds
/// are the ops scenes' and today start from the wall's ordinary defaults because no ops scene has been
/// measured on CI yet. A missing golden is not a comparison: it names the command that writes one.
fn compare(args: &[String]) -> ExitCode {
    let Some(golden) = args.first() else {
        return usage_error("--compare needs the golden's path");
    };
    if golden.starts_with('-') {
        return usage_error("--compare needs the golden's path first");
    }
    let golden = Path::new(golden);

    let mut image: Option<PathBuf> = None;
    let mut tolerance: Option<u8> = None;
    let mut budget: Option<usize> = None;
    let mut rounding: Option<usize> = None;
    let mut argv = args[1..].iter();
    while let Some(flag) = argv.next() {
        match flag.as_str() {
            "--image" => {
                let Some(value) = argv.next() else {
                    return usage_error("--image needs a path");
                };
                image = Some(PathBuf::from(value));
            }
            "--tolerance" => {
                let Some(value) = argv.next() else {
                    return usage_error("--tolerance needs a number");
                };
                match value.parse::<u8>() {
                    Ok(number) => tolerance = Some(number),
                    Err(_) => return usage_error("--tolerance is a number of 255ths, 0 to 255"),
                }
            }
            "--budget" => {
                let Some(value) = argv.next() else {
                    return usage_error("--budget needs a number");
                };
                match value.parse::<usize>() {
                    Ok(number) => budget = Some(number),
                    Err(_) => return usage_error("--budget is a number of pixels"),
                }
            }
            "--rounding" => {
                let Some(value) = argv.next() else {
                    return usage_error("--rounding needs a number");
                };
                match value.parse::<usize>() {
                    Ok(number) => rounding = Some(number),
                    Err(_) => return usage_error("--rounding is a number of pixels"),
                }
            }
            other => return usage_error(&format!("unknown flag {other} after --compare")),
        }
    }
    let Some(image) = image else {
        return usage_error("--compare needs --image PATH for the capture");
    };

    let scene = golden
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or_default();
    let mut bounds = ops::scene::bounds(scene);
    if let Some(number) = tolerance {
        bounds.tolerance = number;
    }
    if let Some(number) = budget {
        bounds.changed = number;
    }
    if let Some(number) = rounding {
        bounds.rounding = number;
    }

    if !golden.is_file() {
        eprintln!(
            "ops: no golden at {}: run scripts/capture-ops.sh --update-goldens {scene}",
            golden.display()
        );
        return ExitCode::FAILURE;
    }
    match arcons_cc::verify::compare(golden, &image, bounds) {
        Ok(comparison) => match comparison.verdict() {
            Ok(()) => {
                println!("{}", comparison.pass_line());
                ExitCode::SUCCESS
            }
            Err(reason) => {
                eprintln!("{}", comparison.fail_line(&reason));
                ExitCode::FAILURE
            }
        },
        Err(error) => {
            eprintln!("ops: {error}");
            ExitCode::FAILURE
        }
    }
}

fn usage_error(message: &str) -> ExitCode {
    eprintln!("ops: {message}\n\n{USAGE}");
    ExitCode::from(64)
}
