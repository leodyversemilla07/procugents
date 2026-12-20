use laravel::Application;
use serde_json::json;
use tokio::io::{AsyncBufReadExt, BufReader};

use crate::protocols;

/// Serve MCP JSON-RPC over standard input and output.
#[laravel::console::command("mcp:stdio", long_running)]
pub async fn stdio(app: &Application) -> laravel::Result<()> {
    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    while let Some(line) = lines.next_line().await? {
        let Ok(body) = serde_json::from_str(&line) else {
            println!(
                "{}",
                json!({"jsonrpc":"2.0","error":{"code":-32700,"message":"Parse error"},"id":null})
            );
            continue;
        };
        if let Some(response) = app.scope(async || protocols::rpc(body, true).await).await {
            println!("{response}");
        }
    }
    Ok(())
}
