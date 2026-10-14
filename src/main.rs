fn main() {
    if let Err(e) = tanki::run::run() {
        if !matches!(e, tanki::error::Error::Unreachable(_)) {
            eprintln!("tanki: {e}");
        }
        std::process::exit(match e {
            tanki::error::Error::Unreachable(_) => 2,
            _ => 1,
        });
    }
}
