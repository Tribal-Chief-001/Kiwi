use clap::Parser;
use kiwi::cli::Cli;
use kiwi::engine;
use kiwi::safety::{WindowsTimerGuard, restore_terminal, setup_panic_hook, setup_signal_handlers};

fn main() {
    // Install panic hook early to ensure terminal cursor restoration on any crash
    setup_panic_hook();

    // Lock NT timer quantum to 1.0ms on Windows (no-op on Linux/macOS)
    let _timer_guard = WindowsTimerGuard::new();

    let cli = Cli::parse();

    let runtime_res = if cli.server || cli.connections > 1 {
        let workers = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(2)
            .min(cli.connections.clamp(2, 8));
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(workers)
            .enable_all()
            .build()
    } else {
        // Single-thread Tokio runtime for minimal RSS and low-overhead event loop
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
    };

    let runtime = match runtime_res {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("[!] Failed to build Tokio runtime: {}", e);
            std::process::exit(1);
        }
    };

    if cli.server {
        let port = cli.port.unwrap_or(8080);
        runtime.block_on(async {
            setup_signal_handlers();
            if let Err(e) = kiwi::engine::server::run_server(port).await {
                eprintln!("[!] Kiwi daemon error: {}", e);
                std::process::exit(1);
            }
        });
        return;
    }

    runtime.block_on(async {
        setup_signal_handlers();

        if let Err(e) = engine::run_benchmark(&cli).await {
            if !cli.is_json_effective() && !cli.is_plain_effective() {
                restore_terminal();
            }
            eprintln!("[!] Kiwi benchmark failed: {}", e);
            std::process::exit(1);
        }
    });
}
