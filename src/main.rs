//! 主程序入口，用于演示 `nas_engine` 的功能。
//! v1.3: 展示 Schema 验证、数组操作和上下文块 (缩进敏感解析)。

use nas_engine::{NasEngine, NasParser};

fn main() {
    // 1. 创建一个 NAS 脚本字符串
    // 使用左对齐字符串以配合 trim() 逻辑
    let nas_script = r#"
// --- 定义 Schema (元数据) ---
__nas__.schema.user:
    // 定义 user.id 为常量字符串
    id.__attr.type = "string"
    id.__attr.constraint = "const"
    id.__attr.description = "用户唯一标识"

    // 定义 stats 为对象
    stats.__attr.type = "object"

    // 定义 inventory 为数组
    inventory.__attr.type = "array"

// --- 初始化数据 ---
user:
    id = "U-1001"
    name = "CyberPlayer"

    stats:
        hp = 100
        energy = 50

    // 初始为空数组
    inventory = []

// --- 执行逻辑操作 ---

// 修改属性 (绝对路径，无块)
user.stats.hp -= 20

// 数组操作
user.inventory += "Medkit"
user.inventory += "Ammo"

// 使用数组索引点号语法 (v1.3)
user.inventory.0 = "Advanced Medkit"
"#;

    println!("--- NAS 脚本 ---");
    println!("{}", nas_script);
    println!("-----------------");

    let parser = NasParser::new();

    let ast = match parser.parse(nas_script) {
        Ok(ast) => {
            println!("✅ 解析成功! ({} 条语句)", ast.len());
            ast
        }
        Err(e) => {
            eprintln!("❌ 解析失败: {}", e);
            return;
        }
    };

    let mut engine = NasEngine::new();

    match engine.execute(&ast) {
        Ok(_) => println!("\n✅ 执行成功!"),
        Err(e) => {
            eprintln!("\n❌ 执行失败: {}", e);
        }
    }

    println!("\n--- 最终状态 (State) ---");
    match serde_json::to_string_pretty(engine.state()) {
        Ok(json) => println!("{}", json),
        Err(e) => eprintln!("无法序列化状态: {}", e),
    }
}
        