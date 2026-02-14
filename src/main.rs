//! 主程序入口，用于演示 `nas_engine` 的功能。
//! v1.4: 使用无状态 API (`execute`) 和统一报告生成器 (`create_report`)。

use nas_engine::{create_report, execute, ExecutionInput, State};

fn main() {
    // 1. 创建一个 NAS 脚本字符串
    // 使用左对齐字符串以配合 trim() 逻辑 (虽然 parser 现已支持 indentation 处理)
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

// 尝试非法操作 (用于演示错误报告)
// user.id = "modified" // 取消注释以查看 Const Error
// user.stats.hp = "low" // 取消注释以查看 Type Error
"#;

    println!("--- NAS 脚本 ---");
    println!("{}", nas_script);
    println!("-----------------");

    // 2. 准备执行上下文 (无状态)
    let initial_state = State::new();
    let input = ExecutionInput {
        script: nas_script.to_string(),
        initial_state,
    };

    // 3. 执行
    let output = execute(input);

    // 4. 生成统一报告 (Trace + Error + State with JSONC)
    // 这是一个对 LLM 极其友好的反馈格式
    let report = create_report(&output, nas_script);

    println!("\n{}", report);
}
