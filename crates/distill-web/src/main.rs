mod server;

use clap::Parser;

#[derive(Parser)]
#[command(name = "distill-web", version, about = "Web UI for distill run logs.")]
struct Cli {
    /// Port to listen on
    #[arg(long, default_value = "3141")]
    port: u16,
}

#[tokio::main]
async fn main() {
    let cli = Cli::parse();
    server::run(cli.port).await;
}
