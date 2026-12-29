//! Stops the model engine when the app that started it goes away. See `engine::process::guard`.

use engine::process::guard::{GUARD_FAILED, Order, run};

fn main() {
    let code = Order::from_args(std::env::args_os().skip(1))
        .and_then(|order| run(&order))
        .unwrap_or_else(|e| {
            eprintln!("engine-guard: {e}");
            GUARD_FAILED
        });
    std::process::exit(code);
}
