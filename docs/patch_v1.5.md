# NAS Patch v1.5 (Draft)

> 目的：先把 v1.4 之后“已经出现/正在实现”的行为差异与开关记录下来，后续再合入正式 spec 文档。

## 1) Runtime 未言说假设（Host Framework）

- NAS `current` 状态会被外部框架保证**始终置顶于 LLM 的最后消息序列**（LLM 写 NAS 时，读到的一定是最新状态）。
- 外部框架保证上下文里**只有一个** NAS `current` 实例（不存在“过期变量表”与多版本合并问题）。

## 2) `__nas__.settings`（LLM 自配置开关）

- `__nas__.settings.transaction_atomic_mode: bool`（默认 `true`）
  - `true`：原子执行；遇到解析/执行错误即中止后续语句（仍可产出 trace/错误报告）。
  - `false`：非原子执行；允许“边写边错”，继续执行后续语句并累计 trace/violations（适用于 DM 叙事与变量表记录并行）。
- `__nas__.settings.table.warn_dynamic_column: bool`（默认 `false`）
  - `true`：当条件更新动态创建新列（如 `users[age>30].senior = true`）时，向 trace 写入 `Warning`（防 typo/列漂移）。
- `__nas__.settings.report.format: "jsonc" | "toon" | "nas"`（默认 `"jsonc"`）
  - `"nas"`：以**可执行 NAS 语句** dump 当前状态（使用 blocks + assignments；不输出 multi-line `{...}` / `[...]` literal，以符合 v1.4 “\\n 是硬分隔符”的约束）。
- `__nas__.settings.report.compact: bool`（默认 `false`）
- `__nas__.settings.report.annotate: bool`（默认 `false`）
  - `true`：当 `format="toon"` 或 `format="nas"` 时，输出会在每个键前注入 schema 注释（`__attr.description` 与 `type/constraint` 元信息），用于 LLM 读取与调试。
- `__nas__.settings.toon.force_tabular_arrays: bool`（默认 `true`）
  - `true`：当 schema 声明为 table（`__attr.type="table"`）时，即使行是 sparse/non-uniform，也优先输出 TOON tabular arrays（缺失 cell 输出为 `null` 以保持列对齐）。
  - `false`：遵循 TOON spec 的 tabular detection（要求所有行键集合一致）；否则回退到 “Objects as List Items” 的展开列表格式。

## 3) Table / 条件路径语义（TOON 借鉴）

内部 Table 表示（v1.5 方向）：
- **唯一表示：JSON array-of-objects（NoSQL 风格）**：`users = [{"id":1,"name":"Alice"}, ...]`
- 仅在输出时（`format="toon"`）渲染为 TOON tabular arrays（`key[N]{fields}:` + rows）。当 `__nas__.settings.toon.force_tabular_arrays=true`（默认）时，缺失 cell 输出为 `null` 以保持列对齐。
- **不兼容旧格式**：`{"__type":"table","fields","rows"}` 不再被引擎当作 table（它只是普通 object；不会被迁移/投影）。
  - 理由：该格式会引入 “table vs object” 的二义性（object 被追加任意 key 时语义崩坏），且与 schema 路径同构原则冲突。
  - v1.5 约定：table 的“类型声明”只通过 `__nas__.schema.<path>.__attr.type = "table"` 来表达（而不是靠数据里的 `__type` tag）。

补充（LLM ergonomics）：
- 当脚本通过 `@TABLE{...}` 创建 table 时，引擎会自动写入/补全：
  - `__nas__.schema.<path>.__attr.type = "table"`（若未显式定义）
  - `__nas__.schema.<path>.__attr.fields_order = ["id","name",...]`（若未显式定义；字段顺序来自 `@TABLE{...}`）
- 空数组歧义（array vs table）：
  - 对 `+=`：若目标是空数组，默认按 **array push** 处理；只有 schema 显式 `type="table"` 时才按 “table row add” 处理。
- 对条件路径 `path[cond]...`：若 `path` 是空数组且 schema 未声明 table，则视为 **Not a Table**（避免把普通 list 误当 table 而 silent no-op）。
- 空行（row）处理：
  - table 行使用 sparse object 表示：cell 为 `null` 时不会在 row object 中存储该 key（等价于 unset）
  - 若一次更新后某条 row 变成空对象 `{}`（所有列都被 unset），该 row 会被自动移除（视为 row-level `null` / delete）
- Schema “后写”与类型转换约束：
  - 允许先写数据、后补 schema；但当把 `__nas__.schema.<path>.__attr.type` 设为 `"table"` 时，若该路径已存在数据，则其必须是 `[]` 或 array-of-objects，否则立刻报错（避免把普通 array/object “强制解释为 table” 造成未定义行为）。

条件路径（示例：`users[age>18].name = "Adult"`）补充规则：
- **0 匹配不再静默**：当条件匹配 0 行时，向 trace 写入 `Warning`，语句视为 no-op。
- **0 匹配不触发校验错误**：为了避免“无目标更新”导致误报（尤其在 DM/PL 并行写入时）。
- 条件表达式逻辑运算支持两种写法（等价）：
  - `AND` / `&&`
  - `OR` / `||`
  - 优先级：比较操作符 > AND/&& > OR/||
- 条件表达式支持括号分组：`(cond)`
- 条件字段支持深字段路径：`meta.confidence > 0.8`（对 object cell 查询）
- 安全性：缺失字段不会被当作 `null`；条件里引用“任何行都不存在的字段路径”将直接报错（防 typo / 防意外批量更新）
- `+=` / `-=`（table cell）遵循 NAS 语义：
  - number：算术增减
  - array：push / remove-first
  - 其他类型：报错
- 语句级一致性：对多行匹配的 `+=/-=` 建议先计算后应用，避免“半更新”。

## 4) Open Questions（需要用 mock 场景推演）

### Q1: Table schema 形状（两种写法）

**A. 扁平路径（当前实现/测试使用）**
`__nas__.schema.users.age.__attr.type = "number"`

**B. `fields` 显式字段表（更 TOON 化）**
`__nas__.schema.users.__attr.fields.age.__attr.type = "number"`

### Q2: Nested object / nested table 的“可约束性”

这里的关键不是“能不能写 schema”，而是 **能不能在不重写整颗 cell 的前提下做局部更新并让 schema 生效**。

Mock 场景 1：关键记忆表（object cell）
```nas
mem = @TABLE{key, val, meta}: ["npc:guard", "Hostile", {"source":"dm","confidence":0.8}]

// 期望：meta.source required string；meta.confidence number
// 更新：mem[key="npc:guard"].meta.confidence = 0.9
```
- 如果条件路径只允许 `.field`（单段），则更新必须写成整对象替换：
  - `mem[key="npc:guard"].meta = {"source":"dm","confidence":0.9}`
  - 这要求引擎具备“递归 schema 校验 object/table/array”的能力，否则 nested 约束形同虚设。
- 如果允许条件路径在 `.field` 之后继续链式（如 `.meta.confidence`），则需要引擎支持“对 row cell 内部路径”的读改写与 schema 定位。

Mock 场景 2：nested table（table cell）
```nas
npcs = @TABLE{id, loot}: [1, @TABLE{item,qty}: ["Potion",2;];]
// 期望：loot 是 table，并能约束 loot.qty 为 number
```
- A/B 两种 schema 形状都能表达，但**执行侧**需要：
  1) 支持对 nested table cell 的类型校验（`type="table"`），以及
  2) 选择“整 cell 替换 + 递归校验”或“深入 cell 更新 + 精确定位 schema”。

> 结论：schema 形状（A/B）会影响“实现递归校验/字段枚举”的便利性，但真正决定 nested 约束是否有效的是：**table 条件路径是否允许深链式更新**与/或**是否实现递归校验**。

### Q3: 条件更新遇到“字段不存在”时的行为（动态列 vs 严格列）

`docs/NAS_with_NoSQL.md` 当前写的是：匹配行更新时若 `<field>` 不存在，应**动态添加列**（并为历史行补 `null`）。但当前引擎实现更偏严格：当匹配行存在且列名不在 `fields` 列表内时直接报错（`Table Column Missing`）。

需要明确：
- 是否允许 `users[age>30].senior = true` 这种“边用边加列”的写法？
- 若允许：schema 如何跟进（无 schema → any / optional；有 schema → 先要求 schema 定义再允许创建？）
- 若不允许：是否需要一个 `__nas__.settings.table.missing_column = "error" | "add"` 之类的开关？

### Q4: 递归校验与 required 缺失提示（LLM 友好性）

`docs/spec_v1.4.md` 描述里包含：
- 写入时对 object/array 进行**递归子结构**校验（schema 定义的子节点）
- 块结束对 `required` 缺失进行**warning**（不阻断）

v1.5 当前实现选择的是 **“渐进写入 + 块/脚本结束 warning”**：
- 写入时：对 object/array/table 的**已出现子节点**做递归校验（type/const/required(null) 等），不强制一次写齐所有 required 子字段（更贴合 LLM 增量补全）。
- 块结束与脚本结束：根据 schema 扫描该 scope 下的 required 节点，缺失则向 trace 写入 `Warning`（不阻断）。

备注：
- table 的 required 检查以“列”为单位聚合（按缺失行数提示），避免逐行刷屏；更深层的 row 内 required（object cell）目前不做块结束扫描（需要逐行遍历，后续可按性能再补）。

### Q5: NAS Dump（可执行 vs Debug 展示）

v1.5 已引入 `report.format = "nas"` 作为 **可执行** 的状态 dump（复制出来可再执行以重建 state）。

但 LLM 实际调试/纠错时，往往更需要一种 **不可执行但高信噪比** 的 “trace-as-script” 展示：
- 以“上次 raw NAS 代码”为主体，逐行加上前缀（如 `✓ [line]` / `✗ [line]` / `- [line]`），保留原缩进/块结构。
- 将错误信息、warning、以及 `(old -> new)` 这类 diff 信息改为 `//` 注释贴在对应行附近（最大化可读性）。
- 若 schema 有 `description/type/constraint`，也允许以 `//` 注入在相关行上方（与 `report.annotate` 对齐）。

需要决定：
- 该 debug 视图是替代 `=== Execution Trace ===`，还是新增一个 section（例如 `=== Annotated Script ===`）？
- 是否要新增独立开关（例如 `__nas__.settings.report.trace_view = "trace" | "script"`），以避免默认报告过长？

## 5) v1.5 叙事一致性补充（LLM / DM 使用视角）

如果文档未显式描述，v1.5 先以“LLM 写记忆变量表 + DM 叙事一致性”为优先原则：

### 5.1 Schema 形状：优先 A（避免歧义 + 最自然）

- 目标：**只要保证不歧义，就按 A（路径同构）走**，因为 LLM 最容易写对：把数据路径前加 `__nas__.schema.`，尾加 `.__attr`。
- 统一口径（建议写进 v1.5）：**Object 与 Table 在 schema 的“字段/列”表达上保持同构**：
  - object：子字段挂在子路径（`user.core.life.__attr...`）
  - table：列也挂在子路径（`users.age.__attr...`）
  - table 的“列集合/顺序”是数据层 `@TABLE{...}` 的 `fields`，schema 只负责约束与描述。

> 这样 nested table / nested object 都能用同一套 schema 递归定位，减少“table 是特例”的心智负担。

### 5.2 Nested Table（无歧义的路径解释规则）

Nested table 不是新语法点，关键是**路径解释必须确定性**。建议规则（左到右）：
- 语法上允许同一路径出现多段 `[...]`（多层 batch 匹配），且这是 nested table 更新的必要前提。
- `[...]`（Condition 段）**永远只作用于“当前值是 table 的那一层”**，表示对该 table 的行集做 batch 匹配。
- `table[cond].col`：`col` 解释为该 table 的**列名**；`col` 之后的 `.a.b[0]...` 解释为**该 cell 值内部的嵌套路径**。
- 若 cell 本身是 table，则允许继续出现下一段 `[...]`，形成“嵌套 batch 更新”：

```nas
npcs[id=1].loot[item="Potion"].qty += 1
// 解释：先匹配 npcs 行，再取 loot 列的 nested table，再匹配 nested 行，最后更新 qty 列
```

这套规则保证：
- object 的 `.meta.confidence` 与 table 的 `.loot[item=...].qty` 都是确定性的
- 不会出现“同一段语法既可能是 object 字段又可能是 table 列”的二义性（由当前值类型/table-op 位置决定）

### 5.3 动态列（法无禁止皆可，但要尽量防 typo）

- 允许 `users[age>30].senior = true` 这种“边用边加列”写法：
  - 若 schema 未定义：视为 `any / optional`
  - 若 schema 已定义：按 schema 校验
- 叙事一致性视角建议：**动态加列可以执行，但最好给 LLM 一个 trace warning**（例如 “Dynamic column created: senior”），避免错别字悄悄变成新列破坏记忆一致性；可通过 `__nas__.settings.table.warn_dynamic_column = true` 开启。

## 6) 深链式更新（create-or-update，但禁止“类型强制改写”）

v1.5 明确：deep update 支持 `create-or-update`，但 **只允许在“缺失/为空”的中间节点上创建容器**，禁止把既有的原子值强行改写成 object/array 来继续深入。

- ✅ 允许：`mem[key="k"].meta.confidence = 0.9`
  - 前提：`meta` 为 `null/缺失` 或 `object`（若缺失则自动创建 object）
- ✅ 允许：`mem[key="k"].meta = {any type}`（直接写整个字段，类型可变）
- ❌ 不允许：先 `a.b = 2`，后 `a.b.c = "qwerty"`（`b` 不是 object/array，deep update 必须报错）
