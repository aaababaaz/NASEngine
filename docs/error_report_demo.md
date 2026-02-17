# Error Report Demo v1.5 (Draft)

目的：用一个“典型失败脚本”来对齐 **面向 LLM/DM 的报错报告格式**（`Annotated Script`：像批改试卷一样指出成功/警告/失败）。

> 假设：本示例在 `transaction_atomic_mode = false`（非原子）下运行，这样可以同时看到“成功写入 + 报错行”。

---

## 1) 输入：LLM 写下的 NAS（原始脚本）

```nas
// schema（为了演示 description/type 注译）
__nas__.schema.a.__attr.type = "number"
__nas__.schema.a.__attr.constraint = "required"
__nas__.schema.a.__attr.description = "示例：根级数值"
__nas__.schema.b.__attr.type = "object"
__nas__.schema.b.c.__attr.description = "示例：上下文块"
__nas__.schema.b.c.s.o.__attr.type = "string"
__nas__.schema.b.c.s.o.__attr.constraint = "required,const"
__nas__.schema.b.c.s.o.__attr.description = "示例：叶子字段 o"

a = 200 // ok

b.c:
   awgaigig
   y:
   s:
     o="gg"
   a:
     l:
      e
     t: yh
     p gh
       oo
     z:
        e=3

d = 300

// 常见 LLM 错误：multi-line object literal（v1.4 禁止）
player = {
```

---

## 2) 目标：Annotated Script（不可执行 / LLM/DM Debug View）

原则：
- 以 **原始源码** 为主体（逐行保留缩进/空行/块结构）。
- 每行加 “状态前缀”：`✓` 成功、`✗` 错误、`⚠` 警告（anomaly）、`-` 中性（块头/空行/未触发）。
- 把 `(old -> new)`、warning、error、schema 的 `description/type/constraint` 都注入成 `//` 注释：
  - 优先放在“对应行的上方”（更醒目、更像“批改卷子”）。
  - `(old -> new)` 优先并入“元信息注释行”，减少行尾噪声。
- 原始脚本行尾的注释（例如 `a = 200 // ok`）**必须保留**并显示在该行。

元信息注释行（候选格式 v1.5）：
- `// | schema: <type> | value: <old> -> <new>`
- “缺失/不存在”在展示上**一律按 `null` 处理**（简化阅读；不区分 missing vs null）。
- `constraint` 展示（候选）：
  - 若 schema 约束包含 `required/const`，则显示：`// | constraint: required,const`
  - `optional` 为默认值，不显示（“法无禁止皆可为”；低噪声）
- 仅在**发生类型变动**时追加类型提示（`null` 不参与“类型变动”判定，避免首写入过吵）：
  - type 未变：`// | schema: number | value: 200 -> 201`
  - type 发生变化：`// | schema: any | value: 200(number) -> "200"(string)`
- Annotated Script **永远强制带 schema 注释**（更像 debug view；当前不受 `__nas__.settings.report.annotate` 控制）。

> 注意：下面是“期望长相”的 mock，具体字段（例如 old/new）取决于最终实现。

```nas
// 示例：根级数值
// | constraint: required
// | schema: number | value: null -> 200
✓ [9]  a = 200 // ok

- [11]
// 示例：上下文块
- [12] b.c:
// Error: Parsing(Unrecognized syntax: `awgaigig`.)
✗ [13]    awgaigig
// Warning: Empty block: y :
⚠ [14]    y:
- [15]    s:
// 示例：叶子字段 o
// | constraint: required,const
// | schema: string | value: null -> "gg"
✓ [16]      o="gg"

- [17]    a:
- [18]      l:
// Error: Parsing(Unrecognized syntax: `e`.)
✗ [19]       e
// Error: Parsing(Unrecognized syntax: `t : yh`.)
✗ [20]      t: yh
// Error: Parsing(Unrecognized syntax: `p gh`.)
✗ [21]      p gh
// Error: Parsing(Unexpected indentation block.)
✗ [22]        oo

- [23]      z:
// | schema: any | value: null -> 3
✓ [24]         e=3

- [25]
// | schema: any | value: null -> 300
✓ [26] d = 300

- [27]
// Error: Parsing(Multiline value literal is not supported; `\n` ends the statement. Use blocks (...) Offending line: `player = {`.)
✗ [29] player = {
```

### 2.1) Table 条件更新：`hit` + 变更表（mock）

目标：当一条语句命中多行时，除了 `hit=<n>`，还要给一个**紧凑的变更记录**（便于 LLM/DM 快速核对“批量更新是否误伤”）。

输入（原始脚本）：

```nas
mem[key="k"].meta.confidence = 0.9
```

期望输出（Annotated Script）：

```nas
// | table | hit=3 | path: meta.confidence | op: = 0.9
⚠ [42] mem[key="k"].meta.confidence = 0.9
```

变更记录（Markdown table，示意）：

> 注：不额外增加 `note` 列（避免“非 table 列”混入）；动作提示以 `// ...` 的形式追加在“发生变化的单元格”后面。

| row | key | meta.confidence |
|---:|:---|:---|
| 0 | "k" | 0.2 → 0.9 |
| 3 | "k" | null → 0.9 // created `meta.confidence` |
| 5 | "k" | "high"(string) → 0.9(number) // type change |

规则（v1.5 口径草案）：
- `hit`: 命中行数；变更表只列出**实际发生修改**的 rows（所以表行数可能小于 `hit`）。
- 变更表的列固定存在；缺失单元格展示为 `null`（不 shrink、不截断）。
- 该语句行的前缀默认 `✓`；若出现 anomaly（例如 `hit=0`、dynamic column、created path、type change 等）则升级为 `⚠`。
- `created <path>` 的判定：基于“写入前 key/path 是否存在”（而不是 `old == null`）。展示层仍统一把缺失显示为 `null`。

### 2.2) `required` 块结束缺失：Critical Error（mock）

背景：schema 标注了必需字段，但脚本在一个 block 结束时仍缺失该字段。

输入（原始脚本）：

```nas
// 假设 schema：user.ID 为 required
user:
  name = "Alice"
```

期望输出（Annotated Script）：

```nas
// Error: Missing required: user.ID
✗ [2] user:
✓ [3]   name = "Alice"
```

> 备注：`required` 缺失在 v1.5 视为 Critical Error（不是 warning）。行号锚定在 block 头（因为没有显式的 block end 行）。

### 2.3) `const` 违反：不可变字段被修改（mock）

输入（原始脚本）：

```nas
// 假设 schema：user.ID 为 string + const
user.ID = "A"
user.ID = "B" // should fail (const)
```

期望输出（Annotated Script）：

```nas
// | constraint: const
// | schema: string | value: null -> "A"
✓ [2] user.ID = "A"

// | constraint: const
// Error: Validation(Const Check): const (immutable)
✗ [3] user.ID = "B" // should fail (const)
```

### 2.4) `=== Ariadne Error Report ===`（附录 / 细节定位用）

说明：Annotated Script 是给 LLM/DM “批改试卷式”读的；Ariadne 作为附录保留更精确的 span/列号/高亮信息，便于定位“这一行为什么被判错”。

示意（mock，非严格输出）：

```text
=== Ariadne Error Report ===
Error: Runtime Error: Validation(Const Check)
  ┌─ script.nas:3:1
  │
3 │ user.ID = "B"
  │ ^ Expected constraint("const (immutable)"), Found operation("Modify")
```

#### 2.1.1) 变更表「固定列集合」如何选（mock）

这里用一个更“冲突明显”的例子来对齐「变更表到底展示哪些列」。

输入：

```nas
npcs[name="Bandit" AND faction="Red"].hp += 10
```

假设（示意数据）：
- schema/数据里每个 row 都有稳定主键 `id`，但条件表达式里没有直接用 `id`。
- 条件里用到的字段是：`name`、`faction`；被写入字段是：`hp`。
- 另外 row 里可能还有别的列（例如 `level`、`tags`），但条件/写入并未涉及。

**方案 C（你当前倾向）：固定列 = 变更表中 rows 的“列名并集”（每个 row 自己拥有的 key 都要完整显示）**

列集合（示意） = `["id","name","faction","level","tags","hp"]`（来自 row#5/#8 的 key 并集）。

| row | id | name | faction | level | tags | hp |
|---:|---:|:---|:---|---:|:---|:---|
| 5 | 2 | "Bandit" | "Red" | 3 | ["rogue"] | 80 → 90 |
| 8 | 9 | "Bandit" | "Red" | null | null | null → 10 // created `hp` |

优点（LLM/DM 视角）：
- 一眼看到“这条批量更新实际改到了哪些实体”（即使条件没写 key 字段，也能从行内容判断）。
- row 内其它列不会被隐藏，从叙事一致性角度更安全（避免“误伤但看不出来”）。

已确认（v1.5 口径草案）：
- 列顺序：`schema.fields_order > 首行 key 顺序 > 其余行首次出现顺序`
- 未变列：只显示当前值（不写 `x → x`）
- 动作提示：不增加 `note` 列，提示以 `// ...` 追加在“发生变化的单元格”后
- 缺失单元格：展示为 `null`

---

## 3) 对比：NAS Dump（可执行 / state dump 用）

这里对应 `__nas__.settings.report.format = "nas"`（把“当前 state” dump 为可执行 NAS）。

约束：
- 必须可执行（不带 `✓/✗/- [line]` 这种前缀）。
- 允许 `//` 注释（例如 `report.annotate=true` 时注入 schema 注释）。
- 不输出 multi-line `{...}` / `[...]` literal（用 blocks 表达 object/array）。

示意（mock）：

```nas
// 示例：根级数值
// | type: number
a = 200

b:
  c:
    s:
      // 示例：叶子字段 o
      // | type: string
      o = "gg"
    a:
      z:
        e = 3

d = 300
```

---

## 4) 已确认（v1.5 口径草案）

1) `- [line]`：只用于空行/纯注释/块头/未触发/atomic 未执行到的行（保持“试卷”完整性与行号对齐）。
2) Error/Warning 注释：固定放在对应行的**上方**；行尾仅保留原脚本自带的 `// ...` 注释。
3) Annotated Script 的 schema 注释：**永远强制带**（当前不受 `__nas__.settings.report.annotate` 控制）。
4) `required` 块结束缺失：**Critical Error**（`✗`），锚定到 block 头行号。
