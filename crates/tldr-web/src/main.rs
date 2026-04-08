mod adoption;
mod server;

use clap::Parser;

#[derive(Parser)]
#[command(name = "tldr-web", version, about = "Web UI for tldr run logs.")]
struct Cli {
    /// Port to listen on
    #[arg(long, default_value = "3141")]
    port: u16,

    /// Addresses to bind to (comma-separated, e.g. "127.0.0.1,10.3.37.4")
    #[arg(long, default_value = "127.0.0.1")]
    bind: String,
}

#[tokio::main]
async fn main() {
    let cli = Cli::parse();
    let addrs: Vec<String> = cli
        .bind
        .split(',')
        .map(|s| format!("{}:{}", s.trim(), cli.port))
        .collect();
    server::run(&addrs).await;
}
