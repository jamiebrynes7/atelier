use clap::Parser;

#[derive(Parser)]
#[command(
    name = "atelier",
    version,
    about = "Orchestrate coding agents across many repositories",
    arg_required_else_help = true
)]
struct Cli {}

fn main() {
    Cli::parse();
}
