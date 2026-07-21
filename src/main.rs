fn main() {
    if let Err(e) = tanki::run::run() {
        std::process::exit(match e {
            tanki::error::Error::Unreachable(_) => 2,
            _ => 1,
        });
    }
}
