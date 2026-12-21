use std::env;

use cedar_policy::{Entities, PolicySet};
use tokio::net::TcpListener;
use zengate::cedar::CedarPdp;
use zengate::pdp::PdpRouter;
use zengate::types::PdpIdentifier;

const POLICIES: &str = include_str!("library.cedar");

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let address = env::var("ZENGATE_ADDR").unwrap_or_else(|_| "127.0.0.1:8080".to_owned());
    let identifier =
        env::var("ZENGATE_PDP").unwrap_or_else(|_| "https://pdp.example.com".to_owned());

    let policies: PolicySet = POLICIES.parse()?;
    let pdp = CedarPdp::new(policies, Entities::empty());
    let app = PdpRouter::new(pdp, PdpIdentifier::parse(&identifier)?).build();

    let listener = TcpListener::bind(&address).await?;
    println!("AuthZEN PDP for {identifier} listening on http://{address}");
    axum::serve(listener, app).await?;
    Ok(())
}
