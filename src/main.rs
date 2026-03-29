use anyhow::Result;
use sysguard::tools::{ReadLogTool, SearchPatternTool, Tool};

#[tokio::main]
async fn main() -> Result<()> {
    let read_log = ReadLogTool::new(100);
    let search = SearchPatternTool::new(100);

    let all_tools: Vec<Box<dyn Tool>> = vec![Box::new(read_log), Box::new(search)];

    println!("已注册 {} 个工具:", all_tools.len());
    for (i, tool) in all_tools.iter().enumerate() {
        println!("  {}. {}", i + 1, tool.name());
    }

    if let Some(read_log) = all_tools.first() {
        let result = read_log
            .execute(serde_json::json!({
                "path": "logs/app.log",
                "offset": 0,
                "limit": 50
            }))
            .await?;
        println!("\n执行结果: {:?}", result);
    }

    Ok(())
}
