# NAS Runner Dev Notes (JS-Slash-Runner / SillyTavern)

这份备忘录聚焦 **nas-runner** 的行为约定与踩坑点（尤其是 swipe / regenerate 的“未来信息”问题）。

## Runner 的职责
- 读取每条消息里的 NAS 指令（```nas fenced code```），调用 WASM `execute_nas(script, state_json)`。
- 把执行结果写回：
  - **消息变量**（按 swipe 分槽）：`__nas_state__` / `nas_error` / `nas_delta_output` / `nas_engine`
  - **聊天变量**（prompt 常用）：`nas_output` / `nas_meta_info` / `nas_error` / `nas_delta_output` / `nas_report` / `nas_engine`

> 说明：`nas_output` 是“用户视图”的格式化状态（刻意隐藏 `__nas__`）；`nas_meta_info` 单独暴露 `__nas__`（schema/settings），方便 prompt 选择性注入。

## NAS 指令抽取规则（防 “thinking 草稿”）
- 若消息中存在 `<UpdateVariable>...</UpdateVariable>`：只执行其中的所有 ```nas```（按出现顺序）。
- 否则：只执行 **最后一个** ```nas```（避免前面的草稿/分析被误执行）。

实现见：`nas-runner/nas_runner.js` 的 `extractNasScripts(...)`。

## Swipe / Regenerate 的“未来信息”回滚
目标：同一楼层 swipe/regenerate 时，LLM 的 prompt 必须基于 **上一楼（或更早）** 的状态，而不是本楼旧 swipe 的状态/错误。

Runner 在生成开始阶段做两件事：
1) **回滚** prompt-time 变量到“将被覆盖的 assistant 消息”之前的 **最后一次 NAS 执行快照**（`__nas_state__` + `nas_report` + `nas_error` + `nas_delta_output`）。
2) 通过“回滚到旧快照”而不是简单清空，避免 LLM 看到当前楼层旧 swipe 的“未来信息”，同时也能保留上一条有效执行的 `nas_report` 供模型参考。

事件挂载（越早越好）：
- 首选：`tavern_events.GENERATE_BEFORE_COMBINE_PROMPTS`
- 兜底：`tavern_events.GENERATION_STARTED`

## Swipe / Edit 的“历史重写”一致性（重放到末尾）
`MESSAGE_SWIPED` / `MESSAGE_EDITED` 改变的是 **历史消息内容**。为了避免后续楼层仍然基于旧链条（stale `__nas_state__`）继续执行，runner 会：
- 从被修改的 `message_id` 开始，**按顺序重放** 到最后一条消息（逐楼调用处理逻辑）。
- 对于“当前楼层没有 NAS 指令”的消息，也会覆盖写入 `__nas_state__`，并清理任何遗留的 `nas_*` 元数据，避免被误判为“执行快照”。

## 本地测试与调试
- 构建 bundle：`cd nas-runner && node build.js`
- Node 快测（mock JS-Slash-Runner API）：`cd nas-runner && npm run test:node`
- Headless Chromium（真实 iframe bootstrap + predefine）：`cd nas-runner && npm run test:browser`
- 真机 SillyTavern（CDP attach）：`cd nas-runner && NAS_EMIT_RELOAD=1 NAS_LIVE_ROLE=assistant npm run test:live`

## CDP 远程调试端口（给 test:live 用）
- Chromium（Linux）：`chromium --remote-debugging-port=9222 --user-data-dir=/tmp/nas-cdp --no-first-run --no-default-browser-check`
