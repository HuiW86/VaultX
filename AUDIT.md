# AUDIT.md · VaultX 健康审计

- 审计日期：2026-12-08
- 范围：`src-tauri/src`（commands、db、vault、crypto、state）、`src/`（stores、components）
- 方法：风险模式扫描（吞错、`unwrap`、线程/定时器、事务边界）+ 对照 `CLAUDE.md` Security Rules 与 `docs/contracts/vault-key-lifecycle.md` 逐条核对 + 基线 `vitest`、`cargo test`、`cargo clippy`、`eslint`
- 基线：vitest 49/49、cargo test 全绿；`eslint` 36 个问题（29 error）为既有问题

## 高危

| ID | 位置 | 问题 | 触发条件 | 状态 |
| --- | --- | --- | --- | --- |
| H1 | `src-tauri/src/db/queries.rs:271` `update_entry` | 字段更新采用"先 `DELETE` 全部字段再逐条 `INSERT`"，没有事务。任一 `INSERT` 失败（磁盘满、约束、I/O 错误）后函数提前返回，条目只剩部分或零个字段——**密码被永久删除**；标题等前面的 `UPDATE` 也已落盘，状态不一致 | 编辑条目保存时数据库写入失败 | ✅ 已修复：整个更新包在 `unchecked_transaction()` 中（`:284`），失败自动回滚。测试 `failed_field_update_keeps_original_fields`（用触发器让第二条插入失败；改前断言"标题应回滚"失败，改后通过） |
| H2 | `src-tauri/src/commands/auth.rs:109` `lock` + `src-tauri/src/lib.rs` 自动锁定线程 | `CLAUDE.md` 与 README 都声明"Lock clears … clipboard"，但锁定只清 Rust 状态，从不清剪贴板。复制密码后立即锁定，密码仍留在系统剪贴板直到计时器到期 | 复制密码后手动锁定或自动锁定 | ✅ 已修复：新增 `src-tauri/src/clipboard.rs`，`clear_on_lock()` 在手动锁定（`auth.rs:112`）与自动锁定（`lib.rs:73`）时清除 VaultX 复制的内容 |

## 中危

| ID | 位置 | 问题 | 触发条件 | 状态 |
| --- | --- | --- | --- | --- |
| M1 | `src-tauri/src/commands/entries.rs:354`（原 `copy_to_clipboard`） | 清除计时器无条件 `set_text("")`：① 先复制用户名、25 秒后复制密码，用户名的计时器会在 5 秒后把密码清掉；② 用户在其他应用复制的内容也会被清掉；③ 每次复制都起一个睡眠线程且都会触发 `clipboard:cleared` 提示 | 连续复制 / 复制后在别处复制 | ✅ 已修复：代际计数（新复制或锁定使旧计时器失效）+ 仅当剪贴板仍是 VaultX 写入的值时才清除；复制值用 `Zeroizing<String>` 持有。测试 `clipboard::tests::*` |
| M2 | 前端所有 `copyToClipboard` 调用（`CopyButton.tsx:18`、`PasswordField.tsx:40`、`QuickAccess.tsx:88/100`、`PasswordGenerator.tsx:54`） | 均不传 `clearAfterMs`，后端固定 30 秒，**设置页的"剪贴板清除时间"（`clipboard_clear_seconds`，含"永不"）从未生效** | 用户修改该设置 | ✅ 已修复：后端在调用方未指定时读取设置（`clipboard::resolve_timeout`）；"永不"时不再起计时器，Toast 显示"已复制"而非"0 秒后清除"。测试 `setting_is_used_when_caller_gives_none` |
| M3 | `src-tauri/src/commands/entries.rs:181` `update_entry` | 只要提交了字段，就把**每个**旧密码写入 `password_history`，即使密码未变；改一次标题就多一条重复历史 | 编辑非密码字段后保存 | ⏳ 未改：需解密旧值与新明文比较后再写；涉及历史记录产品语义，建议单独处理 |
| M4 | `src/components/search/QuickAccess.tsx:90,102` | 复制失败被 `catch {}` 吞掉后照常隐藏窗口，用户以为已复制 | `get_entry` 失败（如刚好被自动锁定） | ⏳ 未改：需要产品决定失败时的提示方式 |

## 低危

| ID | 位置 | 问题 | 状态 |
| --- | --- | --- | --- |
| L1 | `src/components/search/QuickAccess.tsx:56-73` | 搜索防抖定时器卸载时未清除；旧请求晚到会覆盖新结果（无请求序号） | 记录 |
| L2 | `src-tauri/src/commands/entries.rs` 多处 `app.db.as_ref().unwrap()` | 均在 `require_unlocked()` 之后，不会 panic；但持锁期间 panic 会毒化 Mutex | 记录（建议改为 `ok_or` 返回错误） |
| L3 | 前端 `eslint` | 29 error / 7 warning（18 处 `no-explicit-any`、4 处 `react-refresh/only-export-components`、3 处 `no-empty`、3 处 effect 内同步 `setState`），均为既有问题 | ⏳ 待清理，本次未扩大 |
| L4 | `cargo clippy` | 9 处多余解引用、1 处 `Default` 后字段赋值、`tests/auth_flow.rs:131` 未使用变量 `key_ptr` | 记录 |

## 阶段 3：代码减负

- 删除 `src-tauri/tests/entry_flow.rs` 中从未调用的 `setup_db_with_vault()` 与仅为它存在的 `PathJoin` trait（clippy `dead_code`）。
- 删除 `src-tauri/src/commands/entries.rs` 未使用的导入 `EntryWithFields`。
- 未发现未使用的 npm / cargo 依赖。

### 待人工确认

- 无。

## 阶段 4：文档对齐

- `README.md` Architecture：`state.rs` 字段从 `master_key` 更正为实际的 `dek, legacy`；补 `vault/` 与新 `clipboard.rs`。
- `README.md` Security Model：密钥派生从"密码 → Argon2id → 256 位密钥"更正为当前 DEK/KEK 包裹模型（指向契约文档）；补剪贴板行为说明。第 5 条"锁定清剪贴板"此前与代码不符，现已由 H2 修复兑现。
- `CLAUDE.md` 文件组织补 `clipboard.rs`。

## 验证

```bash
npx vitest run && npx tsc -b
cd src-tauri && cargo test && cargo clippy --all-targets
```

Linux 上编译 Tauri 需要 `libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev libsoup-3.0-dev`。
