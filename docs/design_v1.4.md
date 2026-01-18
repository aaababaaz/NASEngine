# NAS Engine v1.4 架构设计文档

## 1. 核心设计哲学
NAS v1.4 采用 **无状态执行模型 (Stateless Execution Model)** 和 **统一约束违反 (Unified Constraint Violation)** 错误处理机制。

### 1.1 无状态执行
*   **纯函数**: 引擎核心被重构为纯函数 `execute(Input) -> Output`。
*   **引用透明**: 相同的 `Input` (脚本 + 初始状态) 永远产生相同的 `Output` (最终状态 + 报告)。
*   **Schema 即状态**: Schema 定义不再是外部上下文，而是存储在 `__nas__.schema` 状态树中。这使得 Schema 的定义、修改和回滚完全遵循标准的数据操作逻辑，利用底层不可变数据结构实现事务安全性。

### 1.2 统一错误模型
所有错误（无论是语法解析错误还是运行时 Schema 校验错误）都被视为 **约束违反 (Constraint Violation)**。
*   **Evidence**: 错误携带“物证”（Token, Value, Type），而非简单的字符串消息。
*   **Structured**: 错误报告是结构化的数据 (`NasError` struct)，便于程序化分析和 LLM 修复建议生成。
*   **Contextual**: 包含源码位置 (`Location`)、上下文路径 (`current_context`) 和源码片段 (`source_line`)。

## 2. 数据结构

### 2.1 State
状态是对 `serde_json::Value` 的轻量级封装，提供了两个视图：
*   `to_json()`: 用户视图，自动过滤 `__nas__` 等元数据。
*   `to_full_json()`: 完整视图，包含 Schema 和元数据，用于调试和持久化。

### 2.2 ExecutionOutput
*   `final_state`: 执行后的新状态（如果成功）。
*   `error`: 结构化的 `NasError`（如果失败）。
*   `diff`: 状态变更差异 (`StateDiff`)，精确描述 Added/Removed/Modified 的路径和值。
*   `trace`: 执行步骤的线性追踪日志。

## 3. 编译器级报告 (LLM Friendly)
`create_report` 函数生成一个包含以下部分的综合报告：
1.  **Execution Trace**: 成功执行的步骤序列，显示值变更 (Old -> New)。
2.  **Diagnostics**: 使用 `ariadne` 生成的代码级错误标注。
3.  **Current State (JSONC)**: 最终状态的 JSONC 表示，**自动注入 Schema 描述作为注释**。这为 LLM 提供了极其丰富的上下文，使其能在一个上下文中看到数据、结构定义和错误位置。

## 4. 安全性
*   **__nas__ 守卫**: 执行器层强制禁止对 `__nas__` 路径的非 Schema 定义操作，确保元数据安全。
*   **Const 约束**: Schema 支持 `const` 约束，实现数据的深冻结（Deep Freeze）。