fn main() {
    if let Err(error) = get_clipboard::cli::run() {
        eprintln!("Error: {error:#}");
        std::process::exit(1);
    }
}
