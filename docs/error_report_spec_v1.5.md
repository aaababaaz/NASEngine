# Error Report Spec v1.5 (Draft)

目标：把 NAS 执行反馈变成对 LLM/DM 更“像批改卷子”的高信噪比视图；同时保持与 v1.4 的“法无禁止皆可为（默认 any + optional）”哲学一致。

本文件定义 **Annotated Script（不可执行 / display & debug 用）** 的格式与规则。可执行的 state dump 见 `__nas__.settings.report.format = "nas"`（NAS Dump）。

---

## 1. 术语

- **script**：用户/LLM 写入的原始 NAS 文本（按行编号，1-based）。
- **statement**：一条赋值或一个块头（`path:`）。
- **schema node**：`__nas__.schema.<path>.__attr` 对应的 schema 节点（可缺省）。
- **constraint**：`__attr.constraint`（逗号分隔）；仅关心 `required` / `const`。
- **anomaly**：不会使执行失败，但可能暗示 typo/误伤/不一致的情况（例如 `hit=0`、动态加列、深链创建、类型变动等）。

---

## 2. Annotated Script：整体结构

Annotated Script 以 **原始源码逐行**为主体，要求：

1) **逐行保留**缩进、空行、块结构与行尾注释（例如 `a = 1 // ok`）。
2) 每行都输出一个“状态前缀” + 行号：`<prefix> [<line>] <原始行内容>`
3) 允许在某行的上方插入若干 `//` 注释行，用于描述、schema/type/constraint、warning/error、以及 table 变更摘要。

补充（当前 v1.5 决策）：
- Annotated Script **永远强制带 schema 注释**（更像 debug view），不受 `__nas__.settings.report.annotate` 控制。
- 所有 Error/Warning/Schema 注释固定放在对应行的**上方**；行尾仅保留原脚本自带的 `// ...` 注释。

推荐分节（在 `nas_report` 文本里）：

- `=== Annotated Script ===`
- `=== Ariadne Error Report ===`（仅在有 error 时输出；保留精确定位/LLM+开发者调试价值）
- `=== Current State ===`（或 `=== Current State (Unavailable) ===` 仅在无有效 state 时）

> `Execution Trace` 视为调试用内部结构，不再作为面向 LLM/DM 的主报告段落（避免“阴阳怪气的指示改进”风格）。如需保留，可作为可选调试开关单独输出。
>
> `Ariadne Error Report` 也是给 LLM/DM debug 用的：提供更精确的 span/列号/高亮，便于定位“为什么这一行被判错”。主反馈仍以 `Annotated Script` 为准；Ariadne 作为附录补充细节。

---

## 3. 行前缀语义

| 前缀 | 含义 |
|---:|:---|
| `✓` | 该行对应 statement 成功执行，且无 anomaly |
| `⚠` | statement 成功执行，但出现 anomaly（或该行收到 warning 注释） |
| `✗` | 该行对应 statement 失败（Parsing/Validation/Execution） |
| `-` | 中性：空行、纯注释、块头（未触发/无事件）或在 atomic 模式下“未执行到”的行（保持“试卷”完整性与行号对齐） |

> `-` 的目标是保持“行号对齐”，让人能把报表直接映射回原脚本。

---

## 4. 注释注入（固定放在对应行的上方）

### 4.1 schema description

若 schema 节点存在 `__attr.description`，在对应行上方插入：

```nas
// <description line 1>
// <description line 2>
```

### 4.2 constraint

- 若 schema `constraint` 含 `required` / `const`，插入：

```nas
// | constraint: required,const
```

- `optional` 为默认值，不显示（低噪声；符合“法无禁止皆可为”）。

### 4.3 schema + value diff

默认格式（建议用 `|` 分隔，利于正则/工具二次解析）：

```nas
// | schema: <type> | value: <old> -> <new>
```

规则：
- “缺失/不存在”在展示上统一按 `null` 处理（不区分 missing vs null）。
- 仅当 **发生类型变动** 时，在 old/new 值后追加类型提示：`"x"(string)`、`0.9(number)`、`[...] (array)`、`{...}(object)`、`null(null)`。
- `null` 不参与“类型变动”判定（避免首次写入过吵）：`null -> 200` 默认不加 `(number)`。

---

## 5. Table 条件更新（`table[cond].field...`）

### 5.1 statement 行（摘要）

在 statement 行上方插入摘要（示例）：

```nas
// | table | hit=3 | path: meta.confidence | op: = 0.9
```

其中：
- `hit`：命中行数（满足条件的 rows）。
- statement 行前缀默认 `✓`；若出现 anomaly（例如 `hit=0`、dynamic column、created path、type change 等）则升级为 `⚠`。
- `hit=0`：属于 warning + no-op（不触发 validation error）。

### 5.2 变更记录（Markdown table）

当 `hit>0` 且实际发生了修改时，在 statement 附近输出一个 Markdown 表（用于快速审阅是否误伤）。

**行选择**
- 只列出 **实际发生修改** 的 rows（所以表行数可能小于 `hit`）。

**列选择**
- 列集合取“变更表中 rows 的 key 并集”（固定列，不 shrink）。
- 目标路径是深链（如 `meta.confidence`）时，应额外包含一个“虚拟列”表示目标路径本身，以便展示 `old → new`（实现细节允许与真实列并存）。

**列顺序**
- `schema.fields_order > 首行 key 顺序 > 其余行首次出现顺序`。

**单元格展示**
- 缺失单元格展示为 `null`。
- 未变列：只显示当前值（不写 `x → x`）。
- 发生变化的单元格：显示 `old → new`；若类型变动，按 4.3 规则追加类型提示。
- 动作提示不新增 `note` 列；而是作为单元格后缀注释：
  - `null → 10 // created \`hp\``
  - `"high"(string) → 0.9(number) // type change`
- `created <path>` 的判定基于“写入前 key/path 是否存在”（而不是 `old == null`）。

---

## 6. 与现有 v1.4 机制的兼容点

- 默认 schema 缺省：`type=any` + `constraint=""(optional)`；Annotated Script 不应因缺少 schema 而变得啰嗦。
- `required` 缺失提示：**Critical Error**（常在块结束触发），应映射到块头行号并以 `✗` 呈现。
- `const` 违反：属于 error（`✗`），并给出清晰的 “immutable/const” 提示。

---

## 7. 示例

完整 mock 示例见 `docs/error_report_demo.md`。

---

## 8. 与 NAS Dump 的关系（重合与边界）

- **Annotated Script**：以“原始 NAS script”为主体（逐行保留），在其上方注入 schema/错误/警告/批量变更表；不可执行，面向 LLM/DM。
- **NAS Dump**（`report.format="nas"`）：以“最终 state”为主体，输出可执行 NAS（blocks + assignments）；允许注入 schema 注释；不携带 `✓/✗/⚠/- [line]` 前缀。
- 两者会复用相同的“注释注入/值格式化”能力（description/constraint/type/value 等），但目的不同：一个是“批改试卷”，一个是“可执行快照”。
