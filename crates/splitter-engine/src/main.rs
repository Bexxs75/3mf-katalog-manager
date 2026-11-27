//! `mf-splitter-engine`: started by the 3MF Katalog Manager, speaks the line
//! protocol on standard input and output until `shutdown` or end of input.

fn main() {
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        None => {}
        Some("--version") => {
            println!(
                "{} {}",
                splitter_protocol::ENGINE_NAME,
                splitter_engine::VERSION
            );
            return;
        }
        Some(_) => {
            eprintln!(
                "usage: {} [--version]  (speaks a JSON line protocol on stdin/stdout)",
                splitter_protocol::ENGINE_NAME
            );
            std::process::exit(2);
        }
    }
    let stdin = std::io::stdin();
    let code = splitter_engine::serve(
        stdin.lock(),
        std::io::stdout(),
        splitter_engine::Config::from_env(),
    );
    std::process::exit(code);
}
