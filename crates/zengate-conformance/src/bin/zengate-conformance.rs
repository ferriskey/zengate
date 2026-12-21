use std::env;
use std::fs;
use std::process::ExitCode;
use std::time::Duration;

use zengate_client::BearerToken;
use zengate_conformance::harness::{Harness, HttpTransport, Options};

const USAGE: &str = "usage: zengate-conformance <pdp-identifier> [--probe <evaluation.json>] [--allow-http] [--json]

Environment:
  ZENGATE_TOKEN  bearer token sent to the PDP (also enables the 401 check)

Exit status: 0 when every MUST check passes, 1 otherwise, 2 on usage error.";

struct Args {
    identifier: String,
    probe: Option<String>,
    allow_http: bool,
    json: bool,
}

fn parse_args() -> Result<Args, String> {
    let mut identifier = None;
    let mut probe = None;
    let mut allow_http = false;
    let mut json = false;
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--probe" => probe = Some(args.next().ok_or("--probe needs a file")?),
            "--allow-http" => allow_http = true,
            "--json" => json = true,
            "-h" | "--help" => return Err(String::new()),
            value if !value.starts_with('-') && identifier.is_none() => {
                identifier = Some(value.to_owned())
            }
            other => return Err(format!("unknown argument {other}")),
        }
    }
    Ok(Args {
        identifier: identifier.ok_or("missing <pdp-identifier>")?,
        probe,
        allow_http,
        json,
    })
}

async fn run(args: Args) -> Result<bool, Box<dyn std::error::Error>> {
    let mut options = Options::new()?;
    if let Some(path) = &args.probe {
        options.probe = serde_json::from_str(&fs::read_to_string(path)?)?;
    }
    options.token = env::var("ZENGATE_TOKEN")
        .ok()
        .filter(|token| !token.is_empty())
        .map(BearerToken::new);
    let transport = HttpTransport::new(args.allow_http, Duration::from_secs(10))?;
    let report = Harness::new(transport, args.identifier, options)
        .run()
        .await;
    if args.json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        print!("{report}");
    }
    Ok(report.is_conformant())
}

#[tokio::main]
async fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(args) => args,
        Err(message) => {
            if !message.is_empty() {
                eprintln!("{message}");
            }
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    match run(args).await {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::from(2)
        }
    }
}
