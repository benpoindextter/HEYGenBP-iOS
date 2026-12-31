//! One place that makes HTTP clients, all using the system's TLS
//! (Security.framework on a Mac, SChannel on Windows).

use std::sync::Arc;
use std::time::Duration;

pub fn agent(read_secs: u64, write_secs: u64) -> ureq::Agent {
    let mut builder = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(30))
        .timeout_read(Duration::from_secs(read_secs))
        .timeout_write(Duration::from_secs(write_secs))
        .user_agent(concat!("VideoFalante/", env!("CARGO_PKG_VERSION")));
    match native_tls::TlsConnector::new() {
        Ok(tls) => builder = builder.tls_connector(Arc::new(tls)),
        Err(e) => eprintln!("TLS do sistema indisponível: {e}"),
    }
    builder.build()
}
