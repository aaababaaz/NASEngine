//! 主程序入口，用于演示 `nas_engine` 的功能。

use nas_engine::{engine::NasEngine, parser::NasParser};

fn main() {
    // 1. 创建一个 NAS 脚本字符串
    let nas_script = r#"
    // 这是一个简单的 NAS 脚本示例
    角色.乌鸦.生命值 = 100
    角色.乌鸦.装备.武器 = "动能手枪"
    "#;

    println!("--- NAS 脚本 ---");
    println!("{}", nas_script);
    println!("-----------------");

    // 2. 创建解析器实例
    let parser = NasParser::new();

    // 3. 解析脚本
    let ast = match parser.parse(nas_script) {
        Ok(ast) => {
            println!("✅ 解析成功!");
            ast
        }
        Err(e) => {
            eprintln!("❌ 解析失败: {}", e);
            return;
        }
    };
    
    // 4. 创建引擎实例
    let mut engine = NasEngine::new();

    // 5. 执行解析后的 AST
    if let Err(e) = engine.execute(&ast) {
        eprintln!("❌ 执行失败: {}", e);
        return;
    }

    println!("\n✅ 执行成功!");
    
    // 6. 打印引擎的最终状态
    println!("\n--- 最终状态 ---");
    // 使用 serde_json 的 to_string_pretty 以获得更好的可读性
    // 修复: engine.state() 直接返回 &serde_json::Value，无需再访问 .0
    match serde_json::to_string_pretty(&engine.state()) {
        Ok(json) => println!("{}", json),
        Err(e) => eprintln!("无法序列化状态: {}", e),
    }
}
