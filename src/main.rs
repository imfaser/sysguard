use std::io::Write;
use anyhow::Result;
use rig::client::CompletionClient;
use rig::providers::openai::Client;
use std::sync::Arc;
use sysguard::agent::{ChatLogAnalysisDelegate, JobLogAnalysisDelegate};
use sysguard::llm::{LlmService, RigAdapter};
use sysguard::tools::{ToolRegistry, ReadLogTool, SearchPatternTool, SendAlertTool};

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

    let read_log = ReadLogTool::new(1000);
    let search_pattern = SearchPatternTool::new(100);
    let send_alert = SendAlertTool::new();

    let mut registry = ToolRegistry::new();
    registry.register(Arc::new(read_log));
    registry.register(Arc::new(search_pattern));
    registry.register(Arc::new(send_alert));

    let llm_adapter = RigAdapter::new(model, "mimo-v2-flash");
    let llm_service = LlmService::new(llm_adapter);

    let args: Vec<String> = std::env::args().collect();

    if args.contains(&"--job".to_string()) {
        let paths: Vec<String> = args.iter()
            .skip_while(|s| *s != "--job")
            .skip(1)
            .take_while(|s| !s.starts_with("--"))
            .cloned()
            .collect();

        let interval = args.iter()
            .find(|s| s.starts_with("--interval="))
            .and_then(|s| s.split('=').nth(1))
            .and_then(|n| n.parse().ok())
            .unwrap_or(60);

        let system_prompt = r#"你是一个日志分析助手。
定期检查日志文件，检测错误和警告。
发现问题时使用 send_alert 发送告警。"#;

        let mut delegate = JobLogAnalysisDelegate::new(
            llm_service,
            Arc::new(registry),
            system_prompt.to_string(),
            "job-001".to_string(),
        );

        println!("=== Log Monitor Job ===");
        println!("监控路径: {:?}", paths);
        println!("间隔: {} 秒\n", interval);

        let mut ticker = tokio::time::interval(tokio::time::Duration::from_secs(interval));

        loop {
            ticker.tick().await;

            for path in &paths {
                println!("\n检查日志: {}", path);

                let job_input = format!(r#"分析以下日志路径的日志文件，检测错误和警告：
path: {}
max_lines: 100"#, path);

                match delegate.run_once(&job_input).await {
                    Ok(response) => {
                        if response.is_empty() {
                            println!("未发现问题");
                        } else {
                            println!("分析结果: {}", response);
                        }
                    }
                    Err(e) => {
                        println!("错误: {}", e);
                    }
                }
            }
        }
    } else {
        let system_prompt = "你是一个日志分析助手。当用户发送日志内容时，你需要：\n1. 使用 read_log 工具读取日志\n2. 如果发现异常或错误，使用 send_alert 发送告警\n3. 提供分析和建议\n\n只回复最终分析结果，不要重复工具调用过程。";

        let mut delegate = ChatLogAnalysisDelegate::new(
            llm_service,
            Arc::new(registry),
            system_prompt.to_string(),
            "chat-001".to_string(),
        );

        println!("=== Log Analysis Chat ===\n");
        println!("输入 'quit' 退出\n");

        loop {
            print!("用户> ");
            std::io::stdout().flush()?;

            let mut input = String::new();
            std::io::stdin().read_line(&mut input)?;
            let input = input.trim();

            if input == "quit" {
                break;
            }

            match delegate.process(input).await {
                Ok(response) => println!("Agent> {}\n", response),
                Err(e) => println!("错误: {}\n", e),
            }
        }
    }

    Ok(())
}
