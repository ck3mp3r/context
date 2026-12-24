pub mod cli;

pub fn init() {
    // Install the default crypto provider for rustls.
    // This must be called before any reqwest Client is created
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
}
