# NAS Table 类型与 NoSQL 条件路径扩展（v1.5 对齐）

**版本**: v1.5  
**日期**: 2026-02-16  
**状态**: Implemented（nas_engine）

---

## 1. 设计原则

### 1.1 单行原子性（核心约束）

**NAS 的根本设计**：
- 每个指令必须在单行内
- `Newline` Token 用于指令的原子化隔离
- 多行是人类习惯，不是 LLM 习惯
- LLM 对单行和多行的处理成本相同

**因此**：
- 所有 Table 定义必须单行
- 所有操作必须单行
- 不存在"可读性优化"的多行形式

---

## 2. 动机

### 2.1 当前问题

**Token Bloat（令牌膨胀）**：
```nas
users = [{"id": 1, "name": "Alice", "role": "admin", "age": 30}, {"id": 2, "name": "Bob", "role": "user", "age": 25}, {"id": 3, "name": "Charlie", "role": "user", "age": 35}]
```
- 字段名在每个对象中重复
- 大量结构标记（`{`, `}`, `"`, `:`, `,`）占用 token
- 对于 N 行 M 列的表格，字段名重复 N 次

**操作不安全**：
```nas
users[1].role = "admin"  // 需要知道精确索引，容易选错行
users[1] = null          // 删除操作繁琐，需要手动查找索引
```

**批量操作困难**：
```nas
// 如何更新所有 role="user" 的行？需要逐个操作
users[0].status = "active"
users[2].status = "active"
// ... 容易遗漏或出错
```

### 2.2 目标

1. **减少 Token 消耗**：表格化数据减少 50-70% token
2. **提高操作安全性**：基于条件的行操作，而非索引
3. **保持单行原子性**：符合 NAS 的 Newline 隔离原则
4. **NoSQL 风格**：直观的条件表达式，LLM 友好

---

## 3. Table 类型定义

### 3.1 语法

```
<path> = @TABLE{<field1>,<field2>,...}: [<row1>; <row2>; ...; <rowN>;]
```

**规则**：
- `@TABLE` 关键字标识 Table 类型
- `@TABLE` 会把表存储为**对象数组**（array-of-objects），并在 schema 缺失时确保：
  - `__nas__.schema.<path>.__attr.type = "table"`
  - `__nas__.schema.<path>.__attr.fields_order = [...]`（取自 `{...}` 字段顺序；不会覆盖已有显式定义）
- `{field1,field2,...}` 声明字段列表（逗号分隔）
- `: [...]` 包裹所有行数据
- 每行用 `;` 分隔
- 每行内的值用 `,` 分隔
- 最后一行的 `;` 可选
- **整个语句必须在单行内**

### 3.2 示例

**基本定义**：
```nas
npcs = @TABLE{id,name,hp,level,faction}: [1,Guard,100,5,friendly; 2,Bandit,80,3,hostile; 3,Merchant,50,1,neutral;]
users = @TABLE{id,name,role,age}: [1,Alice,admin,30; 2,Bob,user,25; 3,Charlie,user,35;]
items = @TABLE{id,name,quantity,price}: [1,Sword,5,99.99; 2,Shield,3,49.99; 3,Potion,20,5.00;]
```

**空 Table**：
```nas
empty_table = @TABLE{id,name}: []
```

### 3.3 字段和值编码

**字段名**：
- 遵循 NAS 键命名规则（§7.3）
- 可以是 unquoted（`^[A-Za-z_][A-Za-z0-9_.]*$`）或 quoted
- 字段名不能重复

**值**：
- 遵循 NAS 值编码规则（§7.2）
- 支持：字符串、数字、布尔、null、数组、对象、Table
- 需要引号时必须引号（如包含逗号、分号、特殊字符）

**引号示例**：
```nas
data = @TABLE{id,name,desc}: [1,Item,"A sword, very sharp"; 2,Tool,"Multi-purpose;useful"; 3,Note,"Contains: info";]
```

### 修正：§3.3 字段和值编码

#### 字段名（支持 Unicode）

**字段名规则**：
- 遵循 NAS 键命名规则（§7.3）
- **支持完整的 Unicode 字符集**（中文、日文、韩文、emoji 等）
- 可以是 unquoted 或 quoted

**Unquoted 字段名**：
- 可以包含 Unicode 字母、数字、下划线、点号
- 不能以数字开头
- 不能包含特殊字符（`,`, `;`, `:`, `[`, `]`, `{`, `}`, `=`, 等）

**需要引号的情况**：
- 包含空格
- 包含特殊字符（逗号、分号、冒号、括号等）
- 以数字开头
- 包含 emoji（建议引号，虽然技术上可能不需要）

#### Unicode 字段名示例

**中文字段**：
```nas
用户表 = @TABLE{用户ID,姓名,年龄,部门}: [1,张三,30,技术部; 2,李四,25,人事部; 3,王五,35,财务部;]
用户表[姓名="张三"].年龄 = 31
用户表[部门="技术部"].级别 = "高级"
```

**日文字段**：
```nas
キャラクター = @TABLE{ID,名前,HP,レベル}: [1,ガード,100,5; 2,バンディット,80,3;]
キャラクター[名前="ガード"].HP -= 20
```

**混合语言**：
```nas
商品 = @TABLE{id,name,数量,価格,category}: [1,Sword,5,99.99,武器; 2,Potion,20,5.00,消耗品;]
商品[category="武器"].discount = 0.1
```

**带引号的特殊字段**：
```nas
数据 = @TABLE{id,"状态🔥","等级⭐","备注(重要)"}: [1,active,5,"VIP用户";]
```

#### Schema 定义（Unicode 字段）

```nas
__nas__.schema.用户表:
  __attr:
    type = "table"
    fields_order = ["用户ID","姓名","年龄","部门"]

  用户ID.__attr:
    type = "number"
    constraint = "required"
  姓名.__attr:
    type = "string"
    constraint = "required"
  年龄.__attr.type = "number"
  部门.__attr.type = "string"
```

### 3.4 类型灵活性

Table 字段可以是任何 NAS 值类型，包括：
- 基本类型：字符串、数字、布尔、null
- 复合类型：数组、对象
- Table 类型：嵌套 Table（递归支持）

**示例**：
```nas
complex = @TABLE{id,name,tags,meta}: [1,Item1,[tag1,tag2],{"key":"val"}; 2,Item2,[tag3],{"key":"val2"};]
```

---

## 4. 条件路径语法

### 4.1 语法

```
<table_path>[<condition>] = null
<table_path>[<condition>].<col_path> <op> <value>
```

**条件表达式**：
```
<field_path> <comparison_op> <value>
<condition> AND <condition>
<condition> OR <condition>
<condition> && <condition>
<condition> || <condition>
(<condition>)
```

**比较操作符**：
- `=` / `==` : 等于
- `!=` : 不等于
- `>` : 大于
- `<` : 小于
- `>=` : 大于等于
- `<=` : 小于等于

**逻辑操作符**：
- `AND` / `&&` : 逻辑与
- `OR` / `||` : 逻辑或
- 优先级：比较操作符 > AND/&& > OR/||
- 括号：支持 `(condition)` 改变优先级

**字段路径（`<field_path>`）**：
- 允许深字段：`meta.confidence > 0.8`
- 字段名支持 Unicode（如 `状态🔥 = "active"`）
- 如果字段名包含保留词/特殊字符，建议用引号：`"OR" = 1`

**`<col_path>`（深链式更新）**：
- `<col_path>` 的第一段必须是列名（field）
- 其后允许任意 NAS 路径段（`.a.b[0]...`），表示对 cell 内部结构的深链式更新
- 同一路径中允许出现多段 `[...]`：每一段 `[...]` 只作用于“当前那一层 table”（确定性，左到右）

### 4.2 示例

**单条件操作**：
```nas
users[name="Alice"].role = "superadmin"
users[age>25].status = "senior"
users[id=2] = null
npcs[faction="hostile"].hp -= 20
items[quantity<10].alert = true
```

**多条件操作**：
```nas
users[role="admin" AND age>25].level = "senior_admin"
users[status="active" OR status="pending"].notify = true
npcs[level>5 AND faction="friendly"].rank = "elite"
items[category="weapon" AND price>50].premium = true
```

**批量操作**：
```nas
users[role="user"].status = "active"
users[role="user"].permissions = "read"
users[role="user"].level = 1
npcs[faction="hostile"].hostile_flag = true
items[quantity<10].restock_needed = true
```

---

## 5. 操作语义

**前置条件（Table 识别）**：
- 条件路径只对 “table” 生效
- `[]` 在语义上是**歧义**的（array vs table）：空数组默认是普通 array；只有 schema 声明 `type="table"` 时才当作空表处理
- 非空对象数组（`[{"id":1}, ...]`）可被实现当作 table 推断，但推荐仍用 schema 固化意图

### 5.1 条件匹配更新

```nas
table[condition].<col_path> = <value>
```

**执行逻辑**：
1. 遍历 Table 的所有行
2. 对每行求值 `condition`
3. 对所有匹配行，更新 `<col_path>` 为 `<value>`
4. 如果没有匹配行：写入 trace 的 Warning，并视为 no-op（不触发校验错误）
5. 如果列不存在：创建该列（动态添加列；可选 trace Warning 见 `__nas__.settings.table.warn_dynamic_column`）
6. 深链式更新遵循“严格 create-or-update”：
   - 中间路径不存在/为 null：允许创建所需容器（object/array）
   - 中间路径已存在且类型冲突（例如标量→object）：报错（避免 `a.b = 2` 后又写 `a.b.c = 3`）
   - 直接覆盖是允许的（例如 `a.b = []`）

**示例**：
```nas
users[age>30].senior = true  // 为匹配行添加新字段
```

### 5.2 条件删除

```nas
path[condition] = null
```

**执行逻辑**：
1. 遍历 Table 的所有行
2. 对每行求值 `condition`
3. 删除所有匹配行
4. Table 自动压缩（行索引重新排列）
5. 如果没有匹配行，操作无效（不报错）

**示例**：
```nas
npcs[hp<=0] = null  // 删除所有死亡的 NPC
users[status="inactive"] = null  // 删除所有不活跃用户
```

### 5.3 增量操作

```nas
path[condition].<field> += <value>
path[condition].<field> -= <value>
```

**执行逻辑**：
1. 遍历 Table 的所有行
2. 对每行求值 `condition`
3. 对所有匹配行，应用 `+=` 或 `-=` 操作
4. 遵循 NAS 的 `+=`/`-=` 类型规则：
   - 数值：增量/减量
   - 数组：添加/移除元素
   - 其他类型：报错

**示例**：
```nas
npcs[faction="friendly"].level += 1  // 所有友好 NPC 升级
items[category="weapon"].price -= 10  // 所有武器降价
users[role="admin"].permissions += "delete"  // 添加权限（如果 permissions 是数组）
```

### 5.4 添加行

```nas
path += [<value1>,<value2>,...]
```

**执行逻辑**：
1. 对 Table 执行行追加（追加到末尾）
2. 行可用两种形式：
   - `+= [v1,v2,...]`：按字段顺序映射成对象行（字段顺序见 §6.2）
   - `+= {"id": 1, "name": "Guard"}`：直接追加对象行（缺失字段视为未提供）
3. 如有 schema，对写入的列做类型/约束验证；不匹配则报错
4. 若字段顺序未知（例如空表且没有 `fields_order`/`@TABLE{...}`），`+= [..]` 会报错

**示例**：
```nas
npcs += [4,Wizard,120,10,friendly]
users += [4,David,user,28]
items += [5,Helmet,2,79.99]
```

### 5.5 条件求值规则

**类型比较**：
- 数值比较：按数值大小
- 字符串比较：按字典序（lexicographic）
- 布尔比较：`true > false`
- null 比较：`null` 只等于 `null`
- 类型不匹配：条件为 false（不报错）
- **缺失字段**：缺失字段不会被当作 `null`；任何比较都为 false（避免 `field = null` 意外匹配缺失字段）

**逻辑操作符**：
- `AND` / `&&`：两个条件都为 true
- `OR` / `||`：至少一个条件为 true
- 短路求值：`AND/&&` 左侧为 false 时不求值右侧；`OR/||` 左侧为 true 时不求值右侧

---

## 6. Schema 集成

### 6.1 Schema 定义

**使用嵌套上下文块**：
```nas
__nas__.schema.npcs:
  __attr:
    type = "table"
    fields_order = ["id","name","hp","level","faction"]

  id.__attr:
    type = "number"
    constraint = "required"
  name.__attr:
    type = "string"
    constraint = "required"
  hp.__attr.type = "number"
  level.__attr.type = "number"
  faction.__attr.type = "string"
```

**字段类型可以是任何 NAS 类型**：
```nas
__nas__.schema.complex_table:
  __attr:
    type = "table"
    fields_order = ["id","tags","meta","nested_table"]

  id.__attr.type = "number"
  tags.__attr.type = "array"
  meta.__attr.type = "object"

  nested_table:
    __attr:
      type = "table"
      fields_order = ["sub_id","sub_name"]

    sub_id.__attr.type = "number"
    sub_name.__attr.type = "string"
```

### 6.2 验证规则

**Table 级别**：
- 类型必须是 `"table"`
- Table 的“表”身份来自 schema：`__nas__.schema.<path>.__attr.type = "table"`
- Schema 可后写，但不会做“隐式强制转换”：当把某路径的 `type` 设为 `"table"` 时，若该路径已存在数据，则必须是 `[]` 或 array-of-objects；否则立即报错（避免把普通 array 误当 table）。
- 字段定义是可选的（无定义 = 动态字段）
- 空数组 `[]` 默认视为普通 array；需要 schema `type="table"` 才能作为空表参与条件操作与 `+= [..]`
- 字段顺序（用于 `+= [..]` 与 TOON 输出）优先级：
  1) `__nas__.schema.<path>.__attr.fields_order`
  2) `__nas__.schema.<path>.__attr.fields` 的 key 顺序（兼容写法）
  3) canonical A：`__nas__.schema.<path>.<field>` 的直接子节点顺序（排除 `__attr`）
  4) 现有行的 key 先后顺序（first-seen）

**字段级别**：
- 每个字段可以有类型约束（`type`）
- 每个字段可以有 `required`/`const` 约束（`constraint`）
- 类型可以是：`"string"`, `"number"`, `"boolean"`, `"array"`, `"object"`, `"table"`, `"any"`

**操作验证**：
- 添加行时验证字段类型和约束
- 更新字段时验证类型
- 条件操作时验证目标字段
- 动态添加字段时，如果无 schema 定义，允许任意类型
- `@TABLE{...}` 会在 schema 中“确保”该路径是 table，并在缺失时写入 `fields_order`（不会覆盖已有显式 schema）

---

## 7. 完整示例

### 7.1 游戏 NPC 管理

```nas
npcs = @TABLE{id,name,hp,level,faction}: [1,Guard,100,5,friendly; 2,Bandit,80,3,hostile; 3,Merchant,50,1,neutral;]
npcs[faction="hostile"].hp -= 20
npcs[faction="friendly"].level += 1
npcs[hp<=0] = null
npcs += [4,Wizard,120,10,friendly]
npcs[level>5].rank = "elite"
```

### 7.2 用户管理

```nas
users = @TABLE{id,name,role,age,status}: [1,Alice,admin,30,active; 2,Bob,user,25,active; 3,Charlie,user,35,inactive;]
users[name="Alice"].role = "superadmin"
users[role="user"].status = "active"
users[age>30].level = "senior"
users[status="inactive"] = null
users += [4,David,user,28,active]
users[role="admin"].permissions = "full"
```

### 7.3 物品库存

```nas
items = @TABLE{id,name,quantity,price,category}: [1,Sword,5,99.99,weapon; 2,Shield,3,49.99,armor; 3,Potion,20,5.00,consumable;]
items[quantity<10].alert = true
items[category="weapon"].discount = 0.1
items[price>50].premium = true
items += [4,Helmet,2,79.99,armor]
items[category="consumable"].stackable = true
```

### 7.4 复杂条件

```nas
users = @TABLE{id,name,role,age,dept}: [1,Alice,admin,30,IT; 2,Bob,user,25,HR; 3,Charlie,admin,35,IT;]
users[role="admin" AND dept="IT"].access = "full"
users[age>30 OR role="admin"].seniority = "high"
users[dept="IT" AND age<30].training = "required"
users[role="admin" AND age>30].executive = true
```

### 7.5 嵌套结构示例

```nas
guilds = @TABLE{id,name,treasury}: [1,Warriors,1000; 2,Mages,1500;]
guilds[name="Warriors"].treasury += 500
guilds[treasury>1200].wealthy = true
```

---

## 8. 实现要点

### 8.1 Lexer 扩展

**新增 Token**：
- `@TABLE` 关键字
- `;` 作为行分隔符（在 Table 值上下文中）
- 条件操作符：`=`, `!=`, `>`, `<`, `>=`, `<=`（在条件表达式上下文中）
- 逻辑操作符：`AND`, `OR`

**注意**：
- `=` 在不同上下文中有不同含义：
  - 赋值操作符：`path = value`
  - 条件比较符：`path[field=value]`
- 需要上下文敏感的词法分析

### 8.2 Parser 扩展

**AST 扩展**：
```rust
enum Value {
    // ... 现有类型
    Table {
        fields: Vec<String>,
        rows: Vec<Vec<Value>>,
    }
}

enum PathSegment {
    Ident(String),
    Quoted(String),
    Index(usize),
    Condition(ConditionExpr),  // 新增
}

enum ConditionExpr {
    Comparison {
        field: String,
        op: ComparisonOp,
        value: Value,
    },
    And(Box<ConditionExpr>, Box<ConditionExpr>),
    Or(Box<ConditionExpr>, Box<ConditionExpr>),
}

enum ComparisonOp {
    Eq,    // =
    Ne,    // !=
    Gt,    // >
    Lt,    // <
    Ge,    // >=
    Le,    // <=
}
```

**Table 值解析**：
```rust
fn parse_table_value() -> Result<Value, ParseError> {
    expect("@TABLE")?;
    let fields = parse_brace_list()?; // {f1,f2,...}
    expect(":")?;
    expect("[")?;
    let rows = parse_semicolon_separated_rows()?;
    expect("]")?;
    Ok(Value::Table { fields, rows })
}

fn parse_semicolon_separated_rows() -> Result<Vec<Vec<Value>>, ParseError> {
    let mut rows = Vec::new();
    loop {
        if peek("]") { break; }
        let row = parse_comma_separated_values()?;
        rows.push(row);
        if peek(";") {
            consume(";");
        } else {
            break;
        }
    }
    Ok(rows)
}
```

**条件路径解析**：
```rust
fn parse_path_segment() -> Result<PathSegment, ParseError> {
    if peek("[") {
        consume("[");
        let condition = parse_condition_expr()?;
        expect("]")?;
        Ok(PathSegment::Condition(condition))
    } else {
        // ... 现有的 Ident/Quoted/Index 解析
    }
}

fn parse_condition_expr() -> Result<ConditionExpr, ParseError> {
    let left = parse_comparison()?;
    if peek("AND") {
        consume("AND");
        let right = parse_condition_expr()?;
        Ok(ConditionExpr::And(Box::new(left), Box::new(right)))
    } else if peek("OR") {
        consume("OR");
        let right = parse_condition_expr()?;
        Ok(ConditionExpr::Or(Box::new(left), Box::new(right)))
    } else {
        Ok(left)
    }
}

fn parse_comparison() -> Result<ConditionExpr, ParseError> {
    let field = parse_ident()?;
    let op = parse_comparison_op()?;
    let value = parse_value()?;
    Ok(ConditionExpr::Comparison { field, op, value })
}
```

### 8.3 执行引擎

**条件求值**：
```rust
use std::collections::HashMap;

type Row = HashMap<String, Value>; // row = object
type Table = Vec<Row>;             // table = array-of-objects

fn eval_condition(
    cond: &ConditionExpr,
    row: &Row
) -> bool {
    match cond {
        ConditionExpr::Comparison { field, op, value } => {
            let Some(left) = row.get(field) else {
                return false; // 字段不存在，条件为 false
            };
            compare(left, op, value)
        }
        ConditionExpr::And(left, right) => {
            eval_condition(left, row) && eval_condition(right, row)
        }
        ConditionExpr::Or(left, right) => {
            eval_condition(left, row) || eval_condition(right, row)
        }
    }
}

fn compare(left: &Value, op: &ComparisonOp, right: &Value) -> bool {
    match (left, right) {
        (Value::Number(l), Value::Number(r)) => {
            match op {
                ComparisonOp::Eq => l == r,
                ComparisonOp::Ne => l != r,
                ComparisonOp::Gt => l > r,
                ComparisonOp::Lt => l < r,
                ComparisonOp::Ge => l >= r,
                ComparisonOp::Le => l <= r,
            }
        }
        (Value::String(l), Value::String(r)) => {
            match op {
                ComparisonOp::Eq => l == r,
                ComparisonOp::Ne => l != r,
                ComparisonOp::Gt => l > r,
                ComparisonOp::Lt => l < r,
                ComparisonOp::Ge => l >= r,
                ComparisonOp::Le => l <= r,
            }
        }
        (Value::Bool(l), Value::Bool(r)) => {
            match op {
                ComparisonOp::Eq => l == r,
                ComparisonOp::Ne => l != r,
                ComparisonOp::Gt => l > r,
                ComparisonOp::Lt => l < r,
                ComparisonOp::Ge => l >= r,
                ComparisonOp::Le => l <= r,
            }
        }
        (Value::Null, Value::Null) => {
            matches!(op, ComparisonOp::Eq)
        }
        _ => false, // 类型不匹配，条件为 false
    }
}
```

**条件操作执行**：
```rust
fn execute_condition_update(
    table: &mut Table,
    cond: &ConditionExpr,
    field: &str,
    value: &Value
) -> Result<(), NasError> {
    for row in table.iter_mut() {
        if eval_condition(cond, row) {
            // value = null -> remove the key; otherwise set/update (dynamic columns allowed)
            if matches!(value, Value::Null) {
                row.remove(field);
            } else {
                row.insert(field.to_string(), value.clone());
            }
        }
    }
    Ok(())
}

fn execute_condition_delete(
    table: &mut Table,
    cond: &ConditionExpr
) -> Result<(), NasError> {
    table.retain(|row| !eval_condition(cond, row));
    Ok(())
}
```

---

## 9. JSONC 输出

### 9.1 状态表示（v1.5）

```jsonc
{
  "__nas__": {
    "schema": {
      "npcs": { "__attr": { "type": "table", "fields_order": ["id","name","hp","level","faction"] } }
    }
  },
  "npcs": [
    {"id": 1, "name": "Guard", "hp": 100, "level": 5, "faction": "friendly"},
    {"id": 2, "name": "Bandit", "hp": 80, "level": 3, "faction": "hostile"},
    {"id": 3, "name": "Merchant", "hp": 50, "level": 1, "faction": "neutral"}
  ]
}
```

**关键点**：
- Table 不使用数据标签（如 `__type`）来区分；避免 table/object 歧义
- `{"__type":"table","fields","rows"}` 在 v1.5 中只是普通 object（不按 table 解释）
- Table 行是 **sparse object**：cell 为 `null` 等价于 unset（row 中不存该 key）；若一条 row 被 unset 到空对象 `{}`，该 row 会被自动移除（视为 row-level delete）

### 9.2 字段顺序（`fields_order`）

- `@TABLE{id,name,hp}: [...]` 会在 schema 中自动写入 `fields_order = ["id","name","hp"]`（若缺失）
- 当输出 TOON 或执行 `+= [v1,v2,...]` 时，会优先使用 `fields_order` 来稳定列顺序

---

## 10. 与现有 NAS 的兼容性

### 10.1 向后兼容

- 现有的数组语法不受影响
- 现有的对象语法不受影响
- Table 是新增的值类型
- 条件路径是路径语法的扩展，不影响现有路径解析
- v1.5 不再把 `{"__type":"table","fields","rows"}` 当作 Table（它只是普通 object）

### 10.2 混合使用

```nas
game:
  npcs = @TABLE{id,name,hp}: [1,Guard,100; 2,Bandit,80;]
  items = @TABLE{id,name,qty}: [1,Sword,5; 2,Potion,10;]
  config:
    difficulty = "normal"
    max_players = 4

game.npcs[name="Guard"].hp -= 20
game.items[qty<10].status = "low"
game.config.difficulty = "hard"
```

### 10.3 与普通数组的互操作

Table 和普通数组是不同的类型，不能直接互换。但可以通过操作转换：

```nas
// Table 转数组（需要显式操作，实现定义）
users_array = users  // 可能自动转换为对象数组

// 数组转 Table（需要显式语法，未来扩展）
// users_table = @TABLE{id,name} FROM users_array
```

---

## 11. 限制和约束

### 11.1 设计限制

1. **单行原子性**：所有指令必须单行，不存在多行形式
2. **不支持复杂 SQL**：无子查询、JOIN、聚合函数（SUM/COUNT/AVG）
3. **不支持读取**：NAS 不提供 SELECT 语句（只写不读）
4. **条件求值限制**：条件表达式中的值必须是字面量，不支持字段间比较（如 `[age>level]`）

### 11.2 长度管理

- 不声明 Table 长度（无 `[N]` 语法）
- LLM 负责管理行数
- 类似 C 语言的数组，不进行边界检查
- 添加/删除行时自动调整

### 11.3 性能考虑

- 条件操作是 O(n) 线性扫描
- 对于大型 Table，可能需要索引优化（Phase 4）
- 建议 Table 行数控制在合理范围（< 1000 行）

---

## 12. 实现优先级

### Phase 1（核心功能）

**必需实现**：
- `@TABLE{fields}: [rows]` 语法解析
- Table 值类型的 AST 表示
- 基本条件路径：`=`, `!=`, `>`, `<`, `>=`, `<=`
- 单条件操作：更新、删除、增量
- 添加行操作（`+=`）

**测试覆盖**：
- 基本 Table 定义和解析
- 单条件过滤和更新
- 类型比较（数值、字符串、布尔）
- 空 Table 处理

### Phase 2（增强功能）

**实现内容**：
- 复杂条件：`AND`, `OR`
- 括号支持（可选）
- 动态字段添加
- 嵌套 Table 支持（递归解析）

**测试覆盖**：
- 多条件组合
- 逻辑操作符优先级
- 嵌套 Table 的定义和操作

### Phase 3（Schema 集成）

**实现内容**：
- Table 类型的 schema 定义
- 字段类型验证
- 约束检查（required/const）
- 添加行时的类型验证

**测试覆盖**：
- Schema 定义和验证
- 类型不匹配错误
- 约束违反错误

### Phase 4（优化）

**实现内容**：
- 索引加速（可选）
- 大型 Table 的性能优化
- 批量操作优化

---

## 13. 错误处理

### 13.1 解析错误

- **语法错误**：`@TABLE` 后缺少 `{fields}` 或 `: [rows]`
- **字段重复**：字段列表中有重复的字段名
- **行长度不匹配**：某行的值数量与字段数量不符
- **未闭合**：缺少 `]` 或 `;`

### 13.2 运行时错误

- **类型不匹配**：添加行时值类型与 schema 不符
- **约束违反**：违反 required/const 约束
- **字段不存在**：条件表达式引用的字段路径在当前 Table 的任何行中都不存在（报错，避免 typo 导致意外批量更新）
- **操作符类型错误**：对非数值字段使用 `+=`/`-=`

### 13.3 错误报告格式

遵循 NAS 的统一错误报告格式（Execution Trace + ariadne + Current State）：

```
=== Execution Trace ===
✓ Line 2: npcs = @TABLE{id,name,hp}: [1,Guard,100; 2,Bandit,80;]  // 定义 NPC 表

Error: Type mismatch
  --> script.nas:3:1
  |
3 | npcs += [3,Wizard,"invalid"]
  |                   ^^^^^^^^^ expected number, found string
  |
  = note: field 'hp' requires type number
  = help: Change to: npcs += [3,Wizard,120]

=== Current State ===
{
  "npcs": [
    {"id": 1, "name": "Guard", "hp": 100},
    {"id": 2, "name": "Bandit", "hp": 80}
  ]
}
```

---

## 14. 总结

### 14.1 核心价值

1. **Token 效率**：表格化数据减少 50-70% token 消耗
2. **操作安全**：条件过滤，不依赖索引，减少人为错误
3. **单行原子性**：符合 NAS 的 Newline 隔离设计原则
4. **NoSQL 风格**：直观的条件表达式，LLM 容易理解和生成
5. **类型灵活**：字段可以是任何 NAS 类型，自然支持嵌套结构

### 14.2 关键约束

- **禁止多行**：所有指令必须单行，Newline 作为指令边界
- **LLM 优先**：设计为 LLM 而非人类，单行对 LLM 无额外成本
- **不定长**：不声明 Table 长度，LLM 负责管理
- **只写不读**：NAS 不提供 SELECT 语句，专注于状态更新

### 14.3 设计权衡

**选择单行的原因**：
- 指令原子化隔离（Newline Token）
- 解析器简单性（无需处理跨行状态）
- 执行器原子性（一条指令要么全部成功，要么全部失败）
- LLM 友好性（单行和多行处理成本相同）

**不支持复杂 SQL 的原因**：
- NAS 是状态管理语言，不是查询语言
- 保持语法简洁，避免复杂性
- 条件路径已足够表达常见操作

**不定长的原因**：
- 类似 C 语言，信任 LLM 管理长度
- 避免长度声明和验证的开销
- 更灵活，适应动态场景

### 14.4 与其他技术的对比

**vs 传统 SQL**：
- SQL：复杂语法，支持 JOIN/子查询/聚合
- NAS Table：简洁语法，专注于 CRUD 操作
- NAS Table：单行约束，SQL 可以多行

**vs NoSQL（MongoDB）**：
- MongoDB：`db.collection.update({query}, {$set: {...}})`
- NAS Table：`table[query].field = value`
- NAS Table：更简洁，更接近自然语法

**vs TOON 格式**：
- TOON：多行表格化数据表示（数据格式）
- NAS Table：单行表格化数据 + 操作语法（状态管理语言）
- NAS Table：借鉴 TOON 的紧凑性，但适配 NAS 的单行约束

### 14.5 未来扩展可能性

**Phase 5+（可选）**：
- **排序**：`SORT(table, field, ASC/DESC)`
- **投影**：选择特定字段（如果支持读取）
- **聚合函数**：`COUNT(table[condition])`（如果支持读取）
- **批量导入**：从外部数据源导入 Table
- **Table 合并**：合并两个 Table

**但需要谨慎**：
- 避免功能膨胀
- 保持 NAS 的简洁性
- 优先考虑常见用例

---

## 15. 示例：完整游戏场景

```nas
// 定义 Schema
__nas__.schema.game:
  __attr.type = "object"

  npcs:
    __attr:
      type = "table"
      fields_order = ["id","name","hp","level","faction"]

    id.__attr.type = "number"
    name.__attr.type = "string"
    hp.__attr.type = "number"
    level.__attr.type = "number"
    faction.__attr.type = "string"

  items:
    __attr:
      type = "table"
      fields_order = ["id","name","quantity","price"]

    id.__attr.type = "number"
    name.__attr.type = "string"
    quantity.__attr.type = "number"
    price.__attr.type = "number"

// 初始化游戏状态
game.npcs = @TABLE{id,name,hp,level,faction}: [1,Guard,100,5,friendly; 2,Bandit,80,3,hostile; 3,Merchant,50,1,neutral;]
game.items = @TABLE{id,name,quantity,price}: [1,Sword,5,99.99; 2,Shield,3,49.99; 3,Potion,20,5.00;]
game.turn = 1

// 战斗回合
game.npcs[faction="hostile"].hp -= 20
game.npcs[name="Guard"].hp -= 15
game.npcs[hp<=0] = null
game.turn += 1

// 物品交易
game.items[name="Potion"].quantity -= 1
game.items[quantity<=0] = null
game.items += [4,Helmet,2,79.99]

// 升级系统
game.npcs[faction="friendly"].level += 1
game.npcs[level>5].rank = "elite"

// 批量状态更新
game.npcs[faction="friendly"].status = "active"
game.items[price>50].premium = true
```

---

## 16. 参考文献

- NAS v1.3 规范
- TOON 数据格式 RFC
- MongoDB 查询语法
- SQL 标准

---

## 附录 A：语法速查表

**Table 定义**：
```nas
path = @TABLE{f1,f2,...}: [v1,v2,...; v1,v2,...;]
```

**条件操作**：
```nas
path[field=value].field2 = newvalue
path[field>value].field2 += increment
path[field<value] = null
path += [v1,v2,...]
```

**比较操作符**：`=`, `!=`, `>`, `<`, `>=`, `<=`

**逻辑操作符**：`AND`, `OR`, `&&`, `||`

**Schema 定义**：
```nas
__nas__.schema.path:
  __attr:
    type = "table"
    fields_order = ["field1"]

  field1.__attr:
    type = "number"
    constraint = "required"
```

---

## 附录 B：常见错误和解决方案

**错误1：行长度不匹配**
```nas
// 错误
table = @TABLE{id,name,age}: [1,Alice; 2,Bob,25;]

// 正确
table = @TABLE{id,name,age}: [1,Alice,30; 2,Bob,25;]
```

**错误2：字段名重复**
```nas
// 错误
table = @TABLE{id,name,id}: [1,Alice,2;]

// 正确
table = @TABLE{id,name,alt_id}: [1,Alice,2;]
```

**错误3：条件字段不存在**
```nas
// 不报错，但条件永远为 false
table[nonexistent="value"].field = 1
```

**错误4：类型不匹配**
```nas
// 如果 hp 是 number 类型
table[name="Alice"].hp = "high"  // 错误：类型不匹配
```
