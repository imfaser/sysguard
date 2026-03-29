use anyhow::Result;
use rig::client::CompletionClient;
use rig::providers::openai::Client;
use std::sync::Arc;
use sysguard::llm::RigAdapter;
use sysguard::tools::{SummarizeTool, Tool};

#[tokio::main]
async fn main() -> Result<()> {
    dotenvy::dotenv().ok();

    let api_key = std::env::var("OPENAI_API_KEY").expect("OPENAI_API_KEY not set");
    let base_url = std::env::var("OPENAI_BASE_URL").ok();

    let client: Client = if let Some(url) = base_url {
        Client::builder()
            .api_key(api_key)
            .base_url(url)
            .build()
            .map_err(|e| anyhow::anyhow!("Failed to create client: {}", e))?
    } else {
        Client::new(api_key).map_err(|e| anyhow::anyhow!("Failed to create client: {}", e))?
    };

    let model = client.completions_api().completion_model("mimo-v2-flash");
    let adapter = RigAdapter::new(model, "mimo-v2-flash");
    let summarize = SummarizeTool::new(Arc::new(adapter));

    let result = summarize
        .execute(serde_json::json!({
            "content": "系统启动成功\n用户登录\n检测到异常...
            Mar 29 03:15:02 node-prod-01 kernel: [12843.782105] NMI watchdog: BUG: soft lockup - CPU#7 stuck for 23s! [kworker/7:1:1239]
            ",
            "max_lines": 10
        }))
        .await?;

    println!("{:?}", result);
    Ok(())
}
