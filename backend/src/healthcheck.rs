//! Client side of the container `HEALTHCHECK`. The runtime image has no shell and no curl.

use std::time::Duration;

use anyhow::ensure;

pub async fn run(port: u16) -> anyhow::Result<()> {
    let response = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(5))
        .build()?
        .get(format!("http://127.0.0.1:{port}/healthz"))
        .send()
        .await?;
    ensure!(
        response.status().is_success(),
        "unhealthy: {}",
        response.status()
    );
    Ok(())
}
