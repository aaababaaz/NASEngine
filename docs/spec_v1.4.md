
# 自然动作语法 (NAS) v1.3 - 为大型语言模型设计的直观状态管理语言

**版本：v1.3**
**更新说明**：本版本基于 v1.1 进行针对性优化，聚焦 schema 机制的自举一致性和最小主义进步：推翻 v1.1 中 identifier-based 的“<identifier> : <约束> <类型>” 声明格式，转向**纯 NAS 赋值语法**（操作符 `=` 等 + 点/索引路径），将 schema 规则存储在 `__nas__.schema.<路径>.__attr` 树中（每个节点可选属性，如 type、constraint string）。统一约束到单一 `constraint` string（逗号分隔，如 "required,const"；默认 "" = optional non-const）；引入 `__attr` 隔离（主状态空间禁定义/访问 `__attr`，保持数据纯净）；增强动态性（无 __attr = 默认 "any" / optional）；细化验证 fallback（递归祖先 + array [0] 模板）。注释语法简化：仅 `//` 作为纯文档化注释（多行通过连续行实现，无 `///` 块语法；无聚合到 schema，仅用于意图说明）。这些变更强化 NAS 自举（schema 用 NAS 写，无外部格式）、隔离（data vs meta）和兼容（v1.1 旧声明解析映射到 __attr）。其他核心机制（如操作符、路径、null 处理、`any` 类型、const 深冻结、+= / -= 类型严格）不变。新增/修正内容已标记在相关节中（以 **(v1.2 新增/修正)** 标识）。描述信息仅通过 __attr.description 显式赋值（string，多行 `\n`），注入 JSONC 多行 `//` 前置/行尾。嵌套支持多层，灵活无额外限制；兼容 v1.1 全（旧 schema 自动映射）。路径拼接澄清：schema 块内相对路径直接子（e.g., `__nas__.schema.user:` 内 `ID.__attr` → `__nas__.schema.user.ID.__attr`，无重复）。

## 目录
- [1. 问题背景](#1-问题背景)
- [2. 设计哲学](#2-设计哲学)
- [3. 语法规范](#3-语法规范)
  - [A. 赋值与创建 (`=`)](#a-赋值与创建-)
  - [B. 增加与添加 (`+=`)](#b-增加与添加-+)
  - [C. 减少与移除 (`-=`)](#c-减少与移除--)
  - [D. 上下文块 (`<上下文路径>:` + 缩进)](#d-上下文块-context-path--缩进)
  - [E. 结构定义 (`schema`)](#e-结构定义-schema)
  - [F. 注释 (`//`)](#f-注释--)
  - [G. JSON 输出规范](#g-json-输出规范)
- [4. 总结](#4-总结)
- [5. 错误处理](#5-错误处理)  // (v1.3 整合新增：基于提案的错误报告机制)

## 1. 问题背景
传统的模型变量更新机制依赖复杂指令格式和多种动词（如 `_.set`、`_.assign`、`_.add`、`_.remove`），这容易导致大型语言模型 (LLM) 在生成更新指令时出错。为解决此问题，设计了自然动作语法 (Natural Action Syntax, NAS)，一种领域特定语言 (DSL)。NAS 利用 LLM 已熟悉的语法模式（如编程语言中的赋值操作符），简化状态管理和减少错误。v1.2 进一步自举 schema 定义，确保规则用 NAS 核心语法写，而非特殊声明，提升一致性。

## 2. 设计哲学
NAS 的核心是复用常见编程语言中的赋值和算术操作符（如 `=`、`+=`、`-=`），以匹配 LLM 在代码和文本中形成的语法模式。主要原则包括：

- **直接定义与创建**：无需预声明路径，支持动态添加字段。
- **路径支持**：路径使用点 (`.`) 表示嵌套，并支持数组索引访问（如 `[0]`、`[1]`），允许精确操作数组元素。索引为非负整数，支持动态计算（但在静态NAS中为字面量）。**(v1.3 新增)**：支持数组索引的点号语法，允许使用 `.0`、`.1`、`.2` 等作为 `[0]`、`[1]`、`[2]` 的等价语法（如 `items.0.__attr` 等价于 `items[0].__attr`）。点号语法仅在路径被声明为数组类型时有效，否则 `.0` 被解析为普通字段名。
- **上下文块**：使用 `<上下文路径>:` + 缩进处理批量操作，提高可读性。
- **结构定义 (`schema`)**：可选验证机制，提供类型检查、必需字段和常量约束，而不强制使用。schema 遵循最小主义：通过纯 NAS 赋值自举到 `__nas__.schema` 树（e.g., `__nas__.schema.user.ID.__attr.type = "string"`），每个节点可选属性（默认 "any" / optional）；深层结构通过点/索引路径递归定义。新增 `any` 类型，支持无类型验证的灵活字段。不支持跨层扁平路径（如 `核心状态.生命值`），以确保结构化声明。**(v1.2 新增/修正)**：schema 完全用 NAS 操作符自举（推翻 v1.1 "identifier : 约束 类型"，转 __attr 树）；统一约束到 `constraint` string（e.g., "required,const"；默认 "" = optional non-const）；__attr 全可选（无 = 动态 any）；主空间禁 `__attr`（隔离 meta）；描述仅显式赋值 __attr.description（string，多行 `\n`）。array [0] 模板 fallback 未定义 [i]；兼容 v1.1 旧映射（e.g., "required string" → `__attr.constraint = "required"; type = "string"`）。相对路径拼接无重复（块前缀 + 直接子）。
- **注释支持**：单行 `//` 注释用于文档化意图和逻辑分组。**(v1.2 新增/修正)**：简化仅 `//`（无 `///` 块语法）；连续 `//` 行作为多行注释（纯文档，无聚合到 schema，仅用于意图说明）。
- **JSON 输出**：带缩进的 JSONC 格式（JSON with Comments），注入 schema 描述作为前置/行尾注释（仅针对定义字段），提升可读性。内部状态保持纯数据，输出注释仅用于可视化和调试。**(v1.2 新增/修正)**：注入从 `__nas__.schema.<路径>.__attr.description` split `\n` → 多行 `//` 前置（字段）；const 后置 `// const 冻结`；null optional 过滤或后置 `// 已删除 (optional)`。无 __attr → 无注入（纯值）。
- **`null` 值处理**：作为忽略或删除信号。在所有操作中，`null` 触发内部标记，并在输出阶段递归过滤（忽略 `null` 值、键或数组元素），实现删除或无操作效果。
- **`const` 约束**：应用于字段及其子结构，实现深冻结。一旦设置，禁止任何修改，包括子路径操作（类似于深不可变性）。继承到子路径（递归）。**(v1.2 新增/修正)**：统一在 `constraint` string 中 "const"（默认无；初设允许，后冻结）。组合如 "required,const"。
- **路径与缩进**：路径统一视为相对路径，所有输入自动拼接上下文前缀。使用 YAML 风格缩进定义块结构（以 `:` 结尾开始块，空格缩进嵌套）。数组索引路径（如 `arr[0]`）无缝集成，支持嵌套（如 `obj.arr[1].sub`）。schema 声明用点/索引路径赋值，但 __attr 隔离主状态。**(v1.2 新增/修正)**：schema 操作路径如 `__nas__.schema.user:`（块用 `:` 开始）；主路径禁 `.__attr`（报错）；相对拼接：块内直接子（e.g., `ID.__attr` → user.ID.__attr）。
- **语句规范**：每个语句（操作、注释或块定义）以换行符 (`\n`) 结束。块内指令分行处理，不支持一行式紧凑语法。推荐 2 空格缩进，避免 Tab 或混合。
- **schema 作用域**：全局定义，仅影响整体验证；支持嵌套（多层自由）。对于数组索引，schema 验证数组整体类型 + [0] fallback，但不验证具体索引（索引访问视为动态操作）。**(v1.2 新增/修正)**：从 `__nas__.schema.<路径>.__attr` 读取验证（递归祖先/子；无 = any）；constraint string split "," 检查 "required" / "const"；相对路径无重复。

NAS 强调简洁性、一致性和 LLM 友好性，确保状态更新无歧义且高效。通过数组索引访问、`any` 类型和严格的点/索引-based schema 自举，进一步提升对复杂数据结构的灵活处理能力。**(v1.2 新增/修正)**：__attr 树自举使 schema 像 NAS 主状态（赋值路径），最小主义（可选属性，constraint string 简单）；仅 `//` 注释纯文档（扔掉 `///`，无聚合）；隔离禁主 `__attr` 防止污染；约束字符串逗号分隔统一（e.g., "required" / "const" / "required,const"）；动态 fallback ([0] / any) 增强扩展；描述显式赋值（split 注入）；相对拼接澄清（无重复）。

## 3. 语法规范
NAS 核心由三个操作符组成：`=`、`+=` 和 `-=`。路径使用点 (`.`) 表示嵌套，并支持数组索引访问，包括方括号语法（如 `角色.乌鸦.携带物品[0]`）和点号语法（如 `角色.乌鸦.携带物品.0`），其中 `[index]` 为方括号包围的非负整数字面量（e.g., `[0]`、`[5]`），`.index` 为点号后跟非负整数字面量（e.g., `.0`、`.5`）。**(v1.3 新增)**：点号语法 `.0`、`.1`、`.2` 等与方括号语法 `[0]`、`[1]`、`[2]` 完全等价，提供更自然的书写方式。索引路径可嵌套，支持精确修改数组元素。若索引超出范围，`=` 创建/扩展数组，`+=`/`-=` 要求数组存在但忽略无效索引。支持上下文块和 `schema` 定义，用于批量操作和验证。块可嵌套，作用域通过缩进叠加。**(v1.2 新增/修正)**：schema 用 `__nas__.schema.user:` 块 + 赋值（如 `ID.__attr.constraint = "required"`）；验证从 __attr 读取（fallback any）；主路径预检查禁 `.__attr`（报错）；相对路径直接子（无重复）。

NAS 支持单行注释 (`//`)，从 `//` 到行尾，不影响执行。可置于行首、指令后或块内/外，支持连续多行作为文档。**(v1.2 新增/修正)**：仅 `//`（扔掉 `///`）；连续行纯多行注释，无聚合/导出，仅文档意图。

**语句结束规范**：每个语句必须以 `\n` 结束。块通过缩进定义内部内容，每行一个语句。

**缩进规范**：使用空格（YAML 风格）。块以 `:` 结尾开始，后续缩进行表示嵌套；去缩进结束块。解析器基于相对缩进判断，确保一致性。数组索引不影响缩进，仅作为路径组成部分。**(v1.2 新增/修正)**：schema 块如 `__nas__.schema.user:`（用 `:` 开始，相对内直接子路径，如 `ID.__attr` → user.ID.__attr）。

### A. 赋值与创建 (`=`)
- **用途**：设置或覆写值，包括创建新路径或删除。支持数组索引路径，直接设置/替换特定元素。
- **关键特性**：唯一可创建不存在路径的操作符；自动创建缺失部分（包括扩展数组以容纳索引）。允许动态添加未定义字段。`null` 用于删除：内部标记路径为删除，在输出阶段递归忽略（移除键值对、空数组元素或空对象）。若路径不存在，`null` 无操作。受 schema 约束（如 constraint "required" 或 "const" 禁止删除）。若路径在 const 冻结子结构内，操作禁止。对于数组索引，若索引超出当前长度，自动填充 `null`（输出过滤）；设置 `null` 移除该元素并挤压数组。**(v1.2 新增/修正)**：验证从 `__nas__.schema.<路径>.__attr` 读取（type / constraint string；无 __attr → any / optional ok）；主路径含 `.__attr` 报错 "无效 __attr: 仅 schema 允许"（不执行）。
- **执行过程**：
  1. 解析路径（包括索引），导航状态树；预检查禁主 `__attr`。**(v1.2 新增/修正)**。
  2. 验证 __attr 约束 (split constraint 检查 "required" / "const") 和 const 冻结（fallback any）。递归子（object/array）。
  3. 内部更新：标记为 `null` 删除，清理空父对象/数组。
  4. 块结束时验证（如缺失 required）。
  5. 输出阶段：忽略 `null` 标记（e.g., `{"c": null}` → `{}`；数组 `[null, 2]` → `[2]`）。
- **示例**：
  ```nas
  // 设置一个数值
  角色.乌鸦.核心状态.生命值 = 90  // 验证 __attr.type="number" ok

  // 设置一个字符串
  世界.天气 = "晴朗"

  // 创建并设置一个新属性（动态 any）
  角色.乌鸦.装备.夜视仪 = "已装备"

  // 数组索引赋值：设置第一个物品（方括号语法）
  角色.乌鸦.携带物品[0] = "医疗包"  // [0] fallback __attr

  // 数组索引赋值：设置第一个物品（点号语法，v1.3 新增）
  角色.乌鸦.携带物品.0 = "医疗包"  // 等价于上方语法

  // 数组索引删除：移除第二个元素（方括号语法）
  角色.乌鸦.携带物品[1] = null  // optional ok，挤压

  // 数组索引删除：移除第二个元素（点号语法，v1.3 新增）
  角色.乌鸦.携带物品.1 = null  // 等价于上方语法

  // 删除：移除键
  角色.乌鸦.装备.夜视仪 = null

  世界.天气 = null

  // 禁主 __attr（v1.2 新增/修正）
  // 生命值.__attr.type = "number"  // 报错: 无效 __attr
  ```
  - **执行结果状态**（带缩进 JSONC 表示，忽略 `null`；假设初始携带物品为 `["钥匙"]`，索引[1] 超出则扩展）：
    ```jsonc
    {
      "世界": {}
      // 天气 已删除，不复存在
      "角色": {
        "乌鸦": {
          "携带物品": ["医疗包"]
          // 夜视仪 已删除，不复存在
        }
      }
    }
    ```

### B. 增加与添加 (`+=`)
- **用途**：
  1. 数值增量（支持索引路径：增量特定数组元素中的数值）。
  2. 向数组添加元素（若路径为数组根，追加到末尾；若为索引路径，替换/增量该元素）。
- **约束**：目标必须存在且类型匹配（数值或数组）；不能创建新变量。若右值为 `null`，无操作（内部暂追加但输出过滤）。若路径在 const 冻结子结构内，操作禁止。**(v1.2 新增/修正)**：继承 v1.1 类型严格（number + number）；验证从 __attr.type / constraint 读取（split 检查 "const"；fallback any）；数组根 += any（fallback [0] 验证新元素）；主 `__attr` 禁。
- **执行过程**（数组 + `null` 或索引）：
  1. 定位目标（数组根或索引元素）；预查禁主 `__attr`。**(v1.2 新增/修正)**。
  2. 验证存在、__attr.type/constraint (split) 和 const 冻结。右值类型检查：数值目标要求 number 右值（增量）；非数值目标（e.g., string）+ 非 number 右值 → 报错（不支持转换）。数组索引：number 元素 → number 增量；否则替换 + 类型验证（schema required/optional）。
  3. 内部更新：追加/增量元素（`null` 暂存）；类型不匹配抛出错误。
  4. 输出阶段：过滤 `null` 元素（e.g., `[null, "item"]` → `["item"]`；索引 `null` 移除并挤压）。
- **示例**：
  ```nas
  // 数值增加（类型匹配）
  角色.乌鸦.当前经验 += 10  // __attr.type="number" ok

  // 向数组添加元素（根路径，any 追加）
  角色.乌鸦.携带物品 += "医疗包"  // fallback [0] 验证

  // 数组索引增量：假设[0] 为数值，增加它
  角色.乌鸦.携带物品[0] += 5  // number ok

  // 添加 null：无操作
  角色.乌鸦.携带物品 += null  // 过滤

  // 索引添加 null：移除该索引元素
  角色.乌鸦.携带物品[1] += null  // 挤压

  // 类型不匹配报错示例（继承 v1.1）
  // 角色.乌鸦.携带物品[0] += 10  // 若[0] string，报错：类型不匹配

  // 数组索引替换（非增量，用 =）
  角色.乌鸦.携带物品[0] = 15  // __attr.type 匹配
  ```

### C. 减少与移除 (`-=`)
- **用途**：
  1. 数值减量（支持索引路径：减量特定数组元素中的数值）。
  2. 从数组移除首个匹配元素（若路径为数组根，移除匹配项；若为索引路径，减量/移除该元素）。
- **约束**：目标必须存在且类型匹配；移除仅首个匹配项，数组自动挤压。若右值为 `null`，无操作。若路径在 const 冻结子结构内，操作禁止。对于数组索引：若索引存在且为数值，执行减量；否则视为移除该元素（挤压）。数组根 `-=` 移除匹配值。**(v1.2 新增/修正)**：继承 v1.1 类型严格（number - number）；验证从 __attr 读取（split constraint 检查 "const"；fallback any）；数组根 -= any（fallback [0]）；主 `__attr` 禁。
- **执行过程**（数组 - `null` 或索引）：
  1. 定位目标（数组根或索引元素）；预查禁主 `__attr`。**(v1.2 新增/修正)**。
  2. 验证存在、__attr.type/constraint (split) 和 const 冻结。右值类型检查：number 目标要求 number 右值（减量）；非匹配 → 报错。
  3. 内部更新：移除/减量匹配（`null` 忽略）；类型不匹配抛出错误。
  4. 挤压数组。
  5. 输出阶段：过滤剩余 `null`。
- **示例**：
  ```nas
  // 数值减少（类型匹配）
  角色.乌鸦.核心状态.生命值 -= 20  // number ok

  // 从数组移除元素（根路径）
  角色.乌鸦.携带物品 -= "用过的钥匙"  // 匹配移除

  // 数组索引减量：假设[0] 为数值，减少它
  角色.乌鸦.携带物品[0] -= 5  // number ok

  // 移除 null：无操作
  角色.乌鸦.携带物品 -= null

  // 索引移除：移除该索引元素
  角色.乌鸦.携带物品[1] -= "物品"  // 匹配挤压

  // 类型不匹配报错示例（继承 v1.1）
  // 角色.乌鸦.携带物品[0] -= 5  // 若[0] string，报错：类型不匹配
  ```

### D. 上下文块 (`<上下文路径>:` + 缩进)
- **用途**：简化批量操作同一路径下的指令，减少重复路径，提高可读性。`<上下文路径>` 作为根路径，提供批量上下文。支持数组索引路径自动前缀。
- **语法**：
  ```nas
  <上下文路径>:
    // ... 内部指令 ...
  ```
  - 块以 `:` 结尾开始，缩进行内部指令；去缩进结束块。
- **关键特性**：
  1. 路径自动前缀：块内所有路径视为相对，自动拼接 `<上下文路径>`（无论是否以 `.` 开头）。数组索引路径（如 `[0]`）直接拼接（e.g., 块 `携带物品:` 内 `[0] = "item"` 解析为 `携带物品[0]`）。
  2. 作用域限于缩进内容内；支持嵌套（内部路径基于外层完整路径）。
  3. 操作受全局 schema 验证；块结束时应用 `null` 过滤。**(v1.2 新增/修正)**：块结束检查 __attr.constraint ("required" in split)（缺失警告，继续）；schema 块相对拼接直接子（e.g., `__nas__.schema.user:` 内 `ID.__attr` → user.ID.__attr，无重复）。
- **示例**：
  ```nas
  角色.乌鸦:
    .装备.武器 = "动能手枪"

    装备.护甲 = "强化夹克"

    .装备.武器 = null  // 若 optional ok

  // 数组上下文示例
  角色.乌鸦.携带物品:
    [0] = "医疗包"  // 拼接携带物品[0]

    [1] += null     // 移除挤压

  // schema 块示例（v1.2 新增/修正）
  __nas__.schema.user:
    ID.__attr.type = "string"  // → user.ID.__attr
    ID.__attr.constraint = "required"
  ```

#### 嵌套上下文块示例
```nas
角色.乌鸦:
  .位置 = "赛博都市"

  .货币 = 1500

  // 嵌套块用于“装备”
  装备:
    .武器 = "动能手枪"

    护甲 = "强化纤维夹克"

    .义体.手臂 = "螳螂刀"

  // 嵌套块用于“核心状态”
  核心状态:
    .生命值 = 100

    能量 = 80

// 块结束；后续需完整路径
角色.乌鸦.核心状态.生命值 -= 10

// 数组索引示例（完整路径）
角色.乌鸦.携带物品[0] = "新钥匙"
```

### E. 结构定义 (`schema`)
- **用途**：声明路径下属性蓝图，用于指导指令生成和验证操作。不强制预定义；允许直接创建未声明路径。验证包括类型检查、必需字段和常量约束。schema 为全局定义，影响整体状态验证。存储在 `__nas__.schema` 树（初始 `{ "__nas__": {"schema": {}} }`），每个路径节点有可选 `__attr` 对象（默认 any / optional）。深层结构通过点/索引路径递归赋值。array 整体 `__attr.type = "array"`；[0] 模板 fallback 未定义 [i]。**(v1.2 新增/修正)**：完全自举用 NAS 赋值（e.g., `__nas__.schema.user:` 内 `ID.__attr.constraint = "required"` → `__nas__.schema.user.ID.__attr`）；__attr 属性全可选（type / constraint string / description）；统一 constraint string（逗号分隔 "required" / "const" / "required,const"）；主禁 `__attr`（meta 隔离）；描述仅显式 `description = "text\n多行"`（无注释聚合）。兼容 v1.1：旧 "ID : const string" 解析映射到 `__attr.constraint = "const"; type = "string"`（警告弃旧）。路径拼接：块内直接子（e.g., `ID.__attr` → user.ID.__attr，无重复）。
- **语法**：
  ```nas
  // 顶层 schema 块（块语法：__nas__.schema.user:）
  __nas__.schema.user:
    // 相对块前缀 (__nas__.schema.user): __attr → user.__attr (整体)
    __attr.type = "object"
    __attr.constraint = "required"
    __attr.description = "用户模型：顶级结构\n包括子字段"  // 显式多行描述

    // 字段：相对 user.ID.__attr
    ID.__attr.type = "string"
    ID.__attr.constraint = "const"
    ID.__attr.description = "唯一ID：设置后冻结"

    // 嵌套块：定义子路径（相对 __nas__.schema.user）
    core:
      // 子相对 core.__attr → user.core.__attr
      __attr.type = "object"
      __attr.constraint = "required"
      __attr.description = "核心状态：管理生命值\n必需初始化"

      // 子字段：相对 core.life.__attr → user.core.life.__attr
      life.__attr.type = "number"
      life.__attr.constraint = "required"
      life.__attr.description = "生命值：0-100\n低于0死亡"

    // 数组整体：相对 user.items.__attr
    items.__attr.type = "array"
    items.__attr.constraint = ""
    items.__attr.description = "物品列表：动态数组\n用[0] fallback"

    // [0] 模板：相对 user.items[0].__attr（方括号语法）
    items[0].__attr.type = "object"
    items[0].__attr.constraint = ""
    items[0].__attr.description = "物品模板：fallback动态"

    // [0] 模板：相对 user.items.0.__attr（点号语法，v1.3 新增）
    items.0.__attr.type = "object"  // 等价于上方语法
    items.0.__attr.constraint = ""
    items.0.__attr.description = "物品模板：fallback动态（点号语法）"

    // 自定义 [1] 覆盖：相对 user.items[1].__attr（方括号语法）
    items[1].__attr.constraint = "required"

    // 自定义 [1] 覆盖：相对 user.items.1.__attr（点号语法，v1.3 新增）
    items.1.__attr.constraint = "required"  // 等价于上方语法

  // 嵌套 schema 示例（独立块，如 __nas__.schema.user.equip:）
  __nas__.schema.user.equip:
    // 相对 equip.__attr → user.equip.__attr
    __attr.type = "object"
    __attr.constraint = ""
    __attr.description = "装备子模块：武器义体\n可选自定义"

    // 子字段：相对 equip.weapon.__attr → user.equip.weapon.__attr
    weapon.__attr.type = "string"
    weapon.__attr.constraint = "required"
    weapon.__attr.description = "主要武器"
  ```
  - 每个赋值、嵌套块必须分行，以 `\n` 结束。
  - `<路径>`：点/索引相对子路径（e.g., `ID` 或 `items[0]`），块前缀 + 相对拼接（e.g., 内 `ID.__attr` → user.ID.__attr）。
  - **`__attr` 上下文块 (v1.4 新增)**：支持 `__attr:` 结尾的块，内部可直接对 `type`, `constraint`, `description` 赋值。**仅允许在 schema 空间使用**，主状态空间禁止。
  - `__attr.type`：`"string" | "number" | "boolean" | "array" | "object" | "any"`（默认 "any"）。
  - `__attr.constraint`：string（默认 "" = optional non-const）；值 "required" (必需) / "const" (深冻结) / "required,const" (组合)。解析: split "," , trim 检查关键词。
  - `__attr.description`：string（默认 ""）；用 `\n` 多行，纯显式赋值（无注释聚合）。
  - 嵌套块：缩进行子块（e.g., `core:` → 前缀.user.core）；子内相对子前缀（e.g., 内 `life.__attr` → user.core.life.__attr）。
- **关键特性**：
  1. **约束**：
     - `constraint = "const"` 或含 "const"：常量属性（初始设置后不可修改；递归深冻结：对象子/数组元素禁操作）。初设允许（验证 type），后抛错。默认无。不支持 any（需 type）。
     - `constraint = "required"` 或含 "required"：必需（必须非 null/缺失；块结束检查）。默认 ""（optional，允许 null 删除）。
     - 组合：e.g., "required,const"（必需 + 冻结）。
  2. **类型**：`"string" | "number" | "boolean" | "array" | "object" | "any"`（默认 "any"，无验证）。
     - `any`：跳过类型检查，允许任意（包括混合、null）。含 "required" any 确保存在；"" any 灵活。数组/对象 any 子元素/属性同。**(v1.2 新增/修正)**：+= / -= 在 any 下仍需目标类型匹配（e.g., number any 要求 number 右值）。
  3. **描述信息**：__attr.description（可选 string，多行 `\n`）；用于 LLM 指导/输出注入。不影响验证。**(v1.2 新增/修正)**：仅显式赋值（e.g., `description = "text\n行2"`）；导出 split → 多行 `//` 前置字段行；删除 optional null：后置 "已删除 (optional)" + 原描述。
  4. **验证机制**：主操作时检查 __attr（递归祖先/子 + fallback）；无 __attr → any / optional ok。`null` 仅无 "required" 允许；动态添加 = optional。块结束：含 "required" 缺失警告（继续）。array：整体 type="array" + constraint；[i] fallback [0] / any；索引扩展填充 null（optional 挤压）。const ("const" in split) 递归深冻结。meta (__nas__.schema) 操作跳过验证（避循环）。主 `__attr` 预报错。**(v1.2 新增/修正)**：constraint string split "," (trim) 检查关键词（O(1)）；fallback 树状（O(深度)）；array [0] 模板增强动态；继承 v1.1 += / -= 严格 + 块结束；无注释聚合（纯文档）；相对拼接无重复。
  5. **直接定义支持**：用 `=` 创建主路径（即使无 __attr）；动态添加扩展，包括 [i]。
  6. **与上下文集成**：全局 __nas__.schema 树；块相对简化赋值（e.g., 内 `ID.__attr.constraint = "required"`）。多次赋值覆盖。
  7. **嵌套支持**：点/索引递归（e.g., `equip[0].weapon.__attr`）；验证独立子但继承祖先 const。混合动态/定义。`null` 过滤递归。描述递归注入（从 __attr）。array 索引 fallback [0]。**(v1.2 新增/修正)**：嵌套用块相对（e.g., `equip:` 内 `weapon.__attr` → user.equip.weapon.__attr）；兼容 v1.1 identifier（映射到路径.__attr，e.g., "const" → "const"）；禁主 `__attr` 确保纯数据；constraint string 简单逗号分隔，无 object。
  8. **`__attr` 块语法支持 (v1.4 新增)**：
     在 schema 定义中，可以使用 `__attr` 作为上下文块，简化属性赋值。例如 `ID.__attr:` 下缩进定义 type 和 constraint。这与扁平写法完全等价，但更易读。主状态路径禁止使用 `__attr` 块。

- **示例**（使用 v1.4 `__attr` 块语法优化；包含 any 和数组索引；__attr 自举、string constraint、显式描述、fallback；相对路径无重复）：
  假设初始状态为空对象 `{}`，__nas__.schema 为空。
  ```nas
  __nas__.schema.user:
    // 整体用户模型描述：通过显式赋值
    __attr.type = "object"  // → user.__attr.type
    __attr.constraint = "required"
    __attr.description = "用户模型：顶级结构\n包括ID和状态"

    // ID字段（相对 user.ID.__attr）
    ID.__attr.type = "string"
    ID.__attr.constraint = "const"
    ID.__attr.description = "唯一ID：设置后冻结"

    // 嵌套核心状态（子块 core: → user.core）
    core:
      __attr.type = "object"  // → user.core.__attr
      __attr.constraint = "required"
      __attr.description = "核心状态：管理生命值\n必需初始化"

      // 生命值（相对 user.core.life.__attr）
      life.__attr.type = "number"
      life.__attr.constraint = "required"
      life.__attr.description = "生命值：0-100\n低于0死亡"

    // 备注 any（相对 user.note.__attr）
    note.__attr.type = "any"
    note.__attr.constraint = ""
    note.__attr.description = "备注：任意类型\n支持对象或数组"

    // 数组物品（相对 user.items.__attr）
    items.__attr.type = "array"
    items.__attr.constraint = ""
    items.__attr.description = "物品列表：动态数组\n用[0] fallback"

    // [0] 模板（相对 user.items[0].__attr）
    items[0].__attr.type = "object"
    items[0].__attr.constraint = ""
    items[0].__attr.description = "物品模板：fallback动态"

    // [1] 覆盖（相对 user.items[1].__attr）
    items[1].__attr.constraint = "required"

  // 操作（验证从 __attr）
  user:
    ID = "unique_user"  // const ok

    core.life = 100  // required number ok

    note = {"type": "复杂"}  // any ok

    items = []  // array ok

    items += "医疗包"  // 追加 fallback [0]

    note = null  // optional ok

  user.core.life += 20  // number 严格 ok

  // 索引
  user.items[1] = null  // [1] required? "" ok
  ```
  **执行结果状态**（带缩进 JSONC，注入从 __attr.description；忽略 `null`）：
  ```jsonc
  {
    // 用户模型：顶级结构
    // 包括ID和状态
    "user": {
      // 唯一ID：设置后冻结 const冻结
      "ID": "unique_user",
      "core": {
        // 核心状态：管理生命值
        // 必需初始化
        "life": 120
        // 生命值：0-100
        // 低于0死亡
      },
      // 物品列表：动态数组
      // 用[0] fallback
      "items": ["医疗包"]
      // 物品模板：fallback动态
      // 备注 已删除 (optional)
      // 备注：任意类型
      // 支持对象或数组
    }
  }
  ```
  **验证示例**：
  - 成功：含 "required" / "const" 符合（split）；note any ok；[1] 覆盖 fallback "required"。相对拼接：`ID.__attr` → user.ID.__attr（无重复）。
  - 错误：遗漏 core.life → 块结束: 缺失必需 core.life ("required")。
  - 错误：ID = null → const 禁止 ("const")。
  - 成功：items[999] = "远端" → fallback [0] any，扩展过滤。
  - 错误：主 ID.__attr = ... → 无效 __attr。
  - 错误：items[0] += 10（string type）→ 类型不匹配。
  - **(v1.2 新增/修正)**：块内直接子路径（e.g., `ID.__attr` / `items[0].__attr`）；嵌套 `core:` 内 `life.__attr` → user.core.life.__attr；兼容 v1.1 映射无重复。

### 数组索引点号语法 (v1.3 新增)

#### 语法说明
v1.3 引入了数组索引的点号语法，作为方括号语法的等价替代：

- **方括号语法**：`items[0].__attr`、`user.items[1].name`、`data[5].value`
- **点号语法**：`items.0.__attr`、`user.items.1.name`、`data.5.value`

两种语法在解析和执行时完全等价，生成相同的内部路径结构。

#### 使用规则
1. **等价性**：`.0` 等价于 `[0]`，`.1` 等价于 `[1]`，依此类推
2. **类型限制**：点号语法仅在路径被声明为数组类型时有效
3. **字段名冲突**：如果路径未被声明为数组类型，`.0` 被解析为普通字段名
4. **混合使用**：可以在同一表达式中混合使用两种语法

#### 示例对比
```nas
// 方括号语法
user.items[0].name = "sword"
user.items[0].damage = 10
user.items[1].__attr.type = "object"

// 等价的点号语法（v1.3 新增）
user.items.0.name = "sword"
user.items.0.damage = 10
user.items.1.__attr.type = "object"

// 混合使用（完全合法）
user.items[0].name = "sword"
user.items.0.damage = 10  // 点号语法与方括号语法混合
```

#### Schema 定义中的使用
```nas
__nas__.schema.user:
  items.__attr:
    type = "array"

  // 方括号语法定义模板 + __attr 块
  items[0].__attr:
    type = "object"
    constraint = "required"

  // 等价的点号语法 + __attr 块
  items.0.__attr:
    type = "object"
    constraint = "required"
```

#### 设计哲学
点号语法的引入是为了提供更自然的书写方式，特别是在某些场景下：
- 书写更简洁：`items.0` 比 `items[0]` 少两个字符
- 视觉更清晰：避免了方括号的视觉干扰
- 符合直觉：对于熟悉对象属性访问的开发者来说更自然

#### 嵌套 schema 示例（包含 any 和 v1.2 __attr string constraint、显式描述、fallback；相对路径无重复）
```nas
__nas__.schema.user:
  // 用户扩展结构
  __attr.type = "object"  // → user.__attr
  __attr.constraint = "required"
  __attr.description = "用户数据：扩展角色\n包括装备属性"

  name.__attr.type = "string"  // → user.name.__attr
  name.__attr.constraint = "required"
  name.__attr.description = "角色显示名称"

  level.__attr.type = "number"  // → user.level.__attr
  level.__attr.constraint = "required"
  level.__attr.description = "角色等级：影响能力\n从1递增"

  // 嵌套装备（子块 equip: → user.equip）
  equip:
    __attr.type = "object"  // → user.equip.__attr
    __attr.constraint = ""
    __attr.description = "装备：武器义体\n可选自定义"

    weapon.__attr.type = "string"  // → user.equip.weapon.__attr
    weapon.__attr.constraint = "required"
    weapon.__attr.description = "主要武器"

    armor.__attr.type = "any"  // → user.equip.armor.__attr
    armor.__attr.constraint = ""
    armor.__attr.description = "防护：字符串或对象\n动态扩展值"

    // 多层义体（嵌套 body: → user.equip.body）
    body:
      __attr.type = "object"  // → user.equip.body.__attr
      __attr.constraint = "required"
      __attr.description = "义体：手臂腿部\n增强"

      arm.__attr.type = "string"  // → user.equip.body.arm.__attr
      arm.__attr.constraint = ""
      arm.__attr.description = "手臂类型"

      leg.__attr.type = "string"  // → user.equip.body.leg.__attr
      leg.__attr.constraint = "required"
      leg.__attr.description = "腿部：影响移动\n必须初始化"

  // 并行属性（子块 attr: → user.attr）
  attr:
    __attr.type = "object"  // → user.attr.__attr
    __attr.constraint = ""
    __attr.description = "属性：力量敏捷\n定义模块"

    strength.__attr.type = "number"  // → user.attr.strength.__attr
    strength.__attr.constraint = "required"

    agility.__attr.type = "any"  // → user.attr.agility.__attr
    agility.__attr.constraint = ""
    agility.__attr.description = "敏捷：数值或数组\n灵活 [数值, 修饰]"

  // 动态备注（相对 user.note.__attr）
  note.__attr.type = "string"
  note.__attr.constraint = ""

// 操作
user:
  name = "user"

  level = 1

  .equip.weapon = "枪"  // required ok (user.equip.weapon)

  .equip.armor = {"type": "强化", "val": 50}  // any ok

  .equip.body.arm = "刀"  // optional ok

  .equip.body.leg = "推进"  // required ok

  .attr.strength = 15

  .attr.agility = [10, 20]  // any ok

  note = null

  // 动态索引
  .equip.access[0] = "镜"  // fallback [0] any ok (equip object)

  .attr.strength += 5  // number ok
```
**执行结果状态**（带缩进 JSONC，注入从 __attr.description；忽略 `null`）：
```jsonc
{
  // 用户数据：扩展角色
  // 包括装备属性
  "user": {
    // 角色显示名称
    "name": "user",
    // 角色等级：影响能力
    // 从1递增
    "level": 1,
    "equip": {
      // 装备：武器义体
      // 可选自定义
      // 主要武器
      "weapon": "枪",
      // 防护：字符串或对象
      // 动态扩展值
      "armor": {
        "type": "强化",
        "val": 50
      },
      "body": {
        // 义体：手臂腿部
        // 增强
        // 手臂类型
        "arm": "刀",
        // 腿部：影响移动
        // 必须初始化
        "leg": "推进"
      },
      "access": ["镜"]
      // 物品模板：fallback动态 (fallback from equip object)
    },
    "attr": {
      // 属性：力量敏捷
      // 定义模块
      // 力量属性
      "strength": 20,
      // 敏捷：数值或数组
      // 灵活 [数值, 修饰]
      "agility": [10, 20]
    },
    // note 已删除 (optional)
  }
}
```
**验证示例**：
- 成功：含 "required" 符合（split）；armor / agility any ok；access 动态 fallback equip object any。相对拼接：`name.__attr` → user.name.__attr；equip: 内 `weapon.__attr` → user.equip.weapon.__attr（累加，无重复）。
- 错误：遗漏 .equip.body.leg → 缺失必需 body.leg ("required")。
- 错误：const 子修改 → 深冻结 ("const")。
- 成功：any 混合无错。
- 错误：主 __attr → 无效。
- 错误：strength += "加成" → 不匹配。
- **(v1.2 新增/修正)**：嵌套 equip: 内 weapon.__attr → user.equip.weapon.__attr；[0] 相对 items[0]；constraint "" / "required" / "const" / "required,const" split trim (e.g., "required,const" → both true)。

### F. 注释 (`//`)
- **用途**：提供非执行性文档化，支持单行或连续多行注释分组指令、解释逻辑或指导 LLM 生成值。增强可读性和维护性。
- **语法**：
  ```nas
  // <注释文本>  // 单行，从 // 到行尾；连续多行视为扩展文档
  ```
  - 支持行首、指令后或块内/外。多行通过连续 `//` 行实现（仅文本）。纯文档，无特殊处理。
- **关键特性**：
  1. 无执行影响：忽略，仅用于阅读或 LLM 提示。
  2. LLM 友好：利用常见模式，帮助生成结构化指令（包括索引路径）。
  3. 集成：与所有元素结合（e.g., 上下文内、`schema` 块说明）。
  4. 约束：任意文本，但不中断语法。缩进注释视为块内分组。
- **示例**：
  ```nas
  // 初始化角色状态
  角色.乌鸦:
    .生命值 = 100  // 设置初始值，验证 number

    .经验 += 50    // 增加经验，number 匹配

  // 数组操作说明
  // 使用索引[0] fallback 修改首物品
  // 支持动态扩展
  角色.乌鸦.携带物品[0] = "包"

  // v1.4 示例：schema 块内连续注释（纯文档，无聚合）
  __nas__.schema.user:
    // 此块定义用户 ID schema
    // 相对路径 ID.__attr → user.ID.__attr
    ID.__attr:
      type = "string"
      constraint = "const"
      // 显式描述：唯一标识
      description = "用户 ID：唯一"
  ```

### G. JSON 输出规范
- **用途**：执行 NAS 后，提供可视化状态表示，便于调试和 LLM 指导。数组索引操作在输出中序列化为标准数组（无索引元数据）。
- **关键特性**：
  - **格式**：带缩进的 JSONC（JSON with Comments），纯数据（无 bloat）。支持 `//` 行尾注释，兼容常见 JSONC 解析器（如 VS Code 或 JSONC 库）。数组输出为标准 JSON 数组，过滤后挤压无空隙。**(v1.2 新增/修正)**：注入从 `__nas__.schema.<路径>.__attr.description` split `\n` → 多行 `//` 前置（字段行）；统一 `//`（无 `/* ... */`）。
  - **注释注入**：自动添加 `// <描述字符串>` 注释，仅针对有 __attr 的非忽略字段；嵌套递归注入。注释来源于 __attr.description（显式）。数组元素若 fallback [0] __attr，可注入；未定义无注释。未定义字段（无 __attr）无注释；过滤后附着剩余。**(v1.2 新增/修正)**：description → 前置多行 `//` 字段行（e.g., `\n// 多1\n// 多2\n"key": value`）；含 "const" 后置 `// const 冻结`。删除无 "required" null：过滤键，但后置 “// <路径> 已删除 (optional)\n// 原描述...” （调试，原描述从 __attr）。无 __attr / 空 → 无注入。注释纯文档不影响。
  - **递归 `null` 过滤**：输出时忽略所有 `null`（键/元素/标记），e.g., `{"key": null}` → `{}`；`[null, "item"]` → `["item"]`（挤压，包括索引删除后）。空数组 `[]` 保留，空对象 `{}` 保留。数组索引操作不影响输出结构（纯序列化）。注释在过滤后保持附着剩余结构。
  - **const 状态**：输出不显式标记（纯数据），验证日志可选记录 “const 冻结”。
- **执行过程**：
  1. 内部状态递归遍历（包括数组索引）。
  2. 过滤 `null` 关联（挤压数组）。
  3. 序列化缩进 JSONC + 注入（从 __attr，仅非 null；递归 fallback [0]）。**(v1.2 新增/修正)**：split `\n` 多行 `//` 前置；后置 const ("const" in split) / 删除标记。
  4. 输出纯可视化，不影响执行/存储。
- **示例**：参见 E 节集成示例，输出过滤 `null` 后纯净，使用 JSONC 带前置多行 `//` 从 description + 后置标记（如 const 冻结）。数组如 `["医疗包"]` 无索引痕迹；动态字段（如 access[0]）fallback 注入 [0] description 如果适用。

## 4. 总结
自然动作语法 (NAS) v1.4 通过复用 `=`、`+=`、`-=` 等通用操作符，结合上下文块（包括新增的 `__attr` 块）、`schema` 自举、注释（仅 `//` 纯文档）、数组索引访问（包括方括号和点号语法）和带注释 JSONC 输出，在简洁性和完备性间取得平衡。它支持深度嵌套、精确数组操作（索引访问/修改 + [0] fallback）、集合操作、数值增量和动态扩展，统一 `null` 为忽略信号（内部标记 + 输出过滤），确保删除/添加一致。优化路径解析（包括索引）和 const 深冻结，提升不可变性保障。schema 自举为 NAS 赋值，并支持 `__attr` 上下文块，强化了统一性和可读性；`any` / fallback 提供灵活性而不牺牲验证。状态输出纯数据，但可视化 JSONC 带缩进 + 多行 `//` 注释 + `null` 压缩，提升调试友好度。NAS v1.4 是逻辑一致、行为可预测且 LLM 友好的状态管理语言。

## 5. 错误处理
NAS v1.3 整合了错误报告提案，旨在提供简洁的成功信息、详细的错误诊断和清晰的状态展示。错误处理机制遵循以下设计原则：
1. **简洁的成功信息**：不要淹没在细节中。
2. **详细的错误信息**：使用 ariadne 格式，带源代码上下文。
3. **清晰的状态展示**：JSONC 格式，易于理解。
4. **可操作的建议**：告诉 LLM 如何修正。

### 整体结构
错误报告的输出格式为：
```
[可选] === Execution Trace ===
✓ Line X: code (old -> new)  // comment

[Ariadne 默认输出]

=== Current State ===
{JSONC with schema comments}
```

### 1. Execution Trace（成功步骤）
**格式**：
```
=== Execution Trace ===
✓ Line [行号]: [代码] ([旧值] -> [新值])  // [注释]
```

**示例**：
```
=== Execution Trace ===
✓ Line 2: user.name = "Alice" (undefined -> "Alice")  // 设置玩家名称
✓ Line 3: user.age = 25 (undefined -> 25)  // 设置初始年龄
✓ Line 5: user.stats.hp = 100 (undefined -> 100)  // 生命值设置为满值
```

**要点**：
- 注释在行尾（如果有）。
- 保持 LLM 写代码时的自然格式。
- 显示值的变化（old -> new）。

### 2. Ariadne 错误报告
**调用方式**（参考 Rust 实现）：
```rust
use ariadne::{Report, ReportKind, Label, Source};

let report = Report::build(ReportKind::Error, (), span.start)
    .with_message(error_message)
    .with_label(Label::new(span).with_message(detail))
    .with_note(note)
    .with_help(help)
    .finish();

report.write(Source::from(source), &mut output).unwrap();
```

**不干预其输出格式，使用 ariadne 的默认行为。**

### 3. Current State（JSONC）
**格式**：
```jsonc
{
  "field": value  // description | type: X, constraint
}
```

**示例**：
```jsonc
{
  "user": {
    // 玩家名称 | type: string, required
    "name": "Alice",
    // 年龄 | type: number
    "age": 25,
    "stats": {
      // 生命值：0-100 | type: number, required
      "hp": 100
    }
  }
}
```

**注释来源**：
- 从 `__nas__.schema.<path>.__attr.description` 读取。
- 格式：`// [description] | type: [type], [constraint]`。
- 如果没有 schema，则无注释。

### 完整示例
```
=== Execution Trace ===
✓ Line 2: user.name = "Alice" (undefined -> "Alice")  // 设置玩家名称
✓ Line 3: user.age = 25 (undefined -> 25)  // 设置初始年龄
✓ Line 5: user.stats.hp = 100 (undefined -> 100)  // 生命值设置为满值

Error: Type mismatch
  --> script.nas:6:18
  |
5 | user.stats.hp = 100  // 生命值设置为满值
6 | user.stats.mp = "fifty"  // 魔法值
  |                 ^^^^^^^ expected number, found string
  |
  = note: user.stats.mp requires type number
  = help: Change to: user.stats.mp = 50

=== Current State ===
{
  "user": {
    // 玩家名称 | type: string, required
    "name": "Alice",
    // 年龄 | type: number
    "age": 25,
    "stats": {
      // 生命值：0-100 | type: number, required
      "hp": 100
    }
  }
}
```

### 实现要点
#### ExecStep 结构（参考 Rust）
```rust
struct ExecStep {
    line: usize,
    code: String,
    result_desc: String,
    comment: Option<String>,
}
```

#### Trace 生成（参考 Rust）
```rust
for step in trace {
    write!(&mut buf, "✓ Line {}: {} ({})",
        step.line, step.code, step.result_desc).unwrap();

    if let Some(comment) = &step.comment {
        write!(&mut buf, "  // {}", comment).unwrap();
    }
    writeln!(&mut buf).unwrap();
}
```

#### JSONC 生成（参考 Rust）
```rust
fn state_to_jsonc(&self) -> String {
    // 1. 遍历 state
    // 2. 对每个字段，查找 __nas__.schema.<path>.__attr
    // 3. 如果有 description/type/constraint，注入为注释
    // 4. 格式：// [description] | type: [type], [constraint]
}
```

### 特殊情况
#### 无成功步骤（第一行就错误）
```
Error: Parse error
  --> script.nas:1:3
  |
1 | x +== 10
  |   ^^^ unexpected token
  |
  = help: Did you mean: x += 10

=== Current State ===
{}
```

#### 无注释的步骤
```
=== Execution Trace ===
✓ Line 2: x = 10 (undefined -> 10)
✓ Line 3: x += 5 (10 -> 15)
```

#### 无 schema 的状态
```jsonc
{
  "x": 15
}
```