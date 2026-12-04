---
status: proposed
scope_type: standalone
created: 2026-12-02
version: 3
reviewed: 2026-12-04
review_sources: ["CodeRabbit PR#1", "Gemini PR#1"]
decision: "RocksDB 仅作元数据/索引引擎；文件字节放独立 CAS 对象层；事件日志为唯一真相，fact / BM25 文档 / 快照树 / session_state 均为可重建投影。"
---

# Agent Harness 存储底座改造方案 v1（v2→v3：已吸收两轮 Review）

> v2 修订说明：本版在 v1 基础上吸收 PR#1 的 CodeRabbit 7 条 + Gemini 4 条 blocking + 4 条改进 + 2 条 nit 建议，
> 并对照当前源码逐条核实（见 **附录 A Review 处置** 与 **附录 B 代码准确性修正**）。
> 核心修正：(1) 事件投影与「用户可写」分离，`is_reserved` 与 `is_projected_fact` 拆开，避免 `event/5` 不可查询；
> (2) crate 依赖方向与 `zlf-storage` 可见性、`PredicateRegistry`/`TableManager` 缓存失效；
> (3) `session_state` 乱序 event-time 插入 + O(1) 反查键；(4) `event_next` Prev 来源；
> (5) CAS 原子落盘 + GC in-flight 保护 + checkout 路径安全；(6) 快照/fork 可重放 + CAS 备份；
> (7) 「单一真相」重建边界 + fact 迁移；(8) 订正 `MutationEvent` 结构、fact key 布局、crate 依赖、
> `temporal:v1` 独立库 `{gen}`、`hex()` 位置、无现成 `checkpoint` 等与代码不符处。

## 1. 目标与范围

把 zlf 改造成能承载 Agent Harness 的 **session history + 文件系统事件流 + 可 fork 快照** 的存储底座，并盘点剩余需求。

### 1.1 本次要交付

1. **Session 日志与事件存储**：append-only 全序事件、按 cursor 读取、fact 投影、Prolog 查询、as-of 状态。
2. **带快照的对象存储**：RocksDB 元数据 + CAS 不可变字节，`commit/fork/checkout/diff`。
3. **记忆/知识库用法**：把现有 BM25 / 向量 / 图 / 规则层作为 agent 记忆的查询内核。
4. **剩余需求盘点**：做完以上两项后，Harness 运行时还缺什么。

### 1.2 非目标（明确不做）

- 进程 / 内存 / 网络连接快照（E2B / Daytona full snapshot 的领域）。
- 安全隔离边界（交给 sandbox，如 bubblewrap / Seatbelt / Firecracker）。
- 多机并发写与多租户 ACL（当前 `Storage.write_lock: Mutex<()>` 单写者）。
- LLM 驱动的记忆抽取 / 巩固 / 摘要（本次只定义接口与谓词约定，worker 后续）。
- 替换 LayerFS / AgentFS；本方案是在 zlf 内补上同类能力。

### 1.3 设计原则

- **单一真相**：`event:v2:log` 事件日志是 system of record；其它一切都是投影，可 drop 后从日志 + CAS 重建。**重建边界见 §3.1**。
- **原子提交点**：对象先写（内容寻址、幂等、临时文件 + `fsync` + 原子 `rename`），元数据在一个 RocksDB `WriteBatch` 里原子写；崩溃只留孤儿对象，由 GC 处理，不需要两阶段提交。
- **不在日志写路径上做重活**：禁止在 `append_events` 中调用 `catch_up_indexes()`。
- **不可变事件**：`event/5` 与全部 `event_*` 谓词 **reserved + 禁止 assert + 禁止 retract**；矛盾用失效事件（`event_invalidated/3`）表达，不删旧事件；`event:v2:*` 键禁止 `put_raw` 绕过。
- **系统投影只读（用户态）**：`session_state/*` / `session_state_known/*` 等系统投影对用户**禁止 assert + 禁止 retract**；读放行；**重建仅走显式 `ZlfDatabase::rebuild_session_state(scope, key)`（原子重放，不写 `fact.retract`，§4.4/§4.6）**，不暴露用户态 `retract(session_state(...))`。
- **谓词分类拆分**：`is_reserved`（非 FactStore 承载、读时跳过）与 `is_projected_fact`（系统投影、读放行、用户不可写）是两回事，**不可混用**（见 §4.4 / 附录 B）。

## 2. 现状盘点

### 2.1 已具备

| 能力 | 位置 | 状态 |
|---|---|---|
| 单调 sequence + 有序 outbox | `zlf-storage/src/outbox.rs`、`mutation.rs` | 已实现，但 outbox 是**可删除的索引追赶队列**（`compact_outbox_through` 物理删除），不是审计日志；与 `event:v2:log` 分离 |
| 原子 WriteBatch 写 | `mutation.rs::commit_*` | 已实现 |
| watermark / durable job / 重试 / stale 检测 | `zlf-query/src/coordinator.rs` | 已实现 |
| 内容寻址、幂等 fact | `zlf-prolog/src/wam/storage/fact_store.rs` | 已实现；但 `put_fact` 走 `put_raw`，**不进 outbox / 不进 event log**；`fact:v1:` 键当前 `put_raw` 未禁 |
| 双时态时序索引（event time + valid time） | `zlf-index/src/temporal_*` | 已交付并通过 23 个聚焦测试；**缺 transaction time**，且是「当前属性投影」，更新删旧记录；**`zlf-index` 用独立 RocksDB**（`EventTimeStore::open` / `ValidityStore::open`），key 含 `{gen}`，**不在主 `<db>/storage`**；`zlf-index` **不依赖 `zlf-storage`** |
| BM25 / 向量 / 混合检索 | `zlf-index/src/bm25*.rs`、`vector_*.rs`、`retrieval.rs` | 已实现；默认不活跃，需 profile + `embedding.enabled`；BM25/向量无 scope 维度 |
| 图查询 / 规则 / tabling / proof | `zlf-prolog/src/wam/*` | 已实现；`PredicateRegistry` + `RocksTableBackend` tabling 需在写后 `refresh_registry()` + `invalidate_predicates()` |
| 编译规则持久化 | `StorageRuleStore` | 已实现 |
| 整库备份 | `ZlfDatabase::checkpoint` / `Storage::create_checkpoint` | **当前不存在**；需用 `rocksdb::checkpoint::Checkpoint` 新增，并纳入 CAS（§7.1） |

### 2.2 关键缺口（驱动本方案）

1. `MutationEvent` 只有 `changed_fields` 字段名，无 payload / actor / causation，无法重建历史；**fact 写不进 log**；`put_raw` 可绕过。
2. 事件读取 API 未暴露（29 个 CLI command / 3 个 HTTP 路由都没有）。
3. temporal 索引从当前 properties 投影，更新时 `remove_records(previous)`，删除实体时全删——非 append-only；另用独立 DB + `{gen}`。
4. 没有 transaction time 轴，答不出「当时系统知道什么」。
5. 没有 DB 级 fork / snapshot；`Generation` 是 per-index 蓝绿发布。
6. 没有文件字节、CAS/CDC、COW、mount。
7. 单写者、无 TTL / 归档 / 保留策略、无 ACL / TLS。

### 2.3 性能基线（用于验收对比）

- 单条 `add_node`（含同步 `catch_up_indexes()`）：3,000 节点 / 11.7 s ≈ **3.9 ms/条**。
- `apply_graph_batch`：3,000 节点 **67.6 ms**（但 outbox 只产生 1 条 `RebuildRequired`）。
- FactStore：20,000 fact ingest **331 ms**，re-apply **282 ms / 0 重复**。
- 传递闭包（5k 节点 / 10k 边）：**488 ms**（同测 SQLite 5.75 ms）。
- 本机 SQLite 单事件提交：0.037 ms（对照用，非 apples-to-apples）。
- 时序索引 100K 基准：200K 记录构建 378–434 ms，查询最差 p99 61.93 ms。

## 3. 总体架构

```text
真相层   Event Log              event:v2:log:{seq}       不可变、全序、唯一真相
   │                                                     （含 fact.assert/fact.retract、graph.mutate、
   │                                                      snapshot.commit/snapshot.fork/branch.update、
   │                                                      migration.* …；从不 compact）
   ├── 投影   FactStore          event/5 等谓词            结构化查询 + 规则 + join
   ├── 投影   session_state/6    区间版本状态              工作记忆 + as-of（事件时间轴）
   ├── 投影   session_state_known/8 双时态区间版本状态      as-of（event-time × recorded_micros）
   ├── 投影   BM25 / Vector      event_document/3 交叉引用  全文 / 语义检索（可 scope 过滤）
   └── 投影   快照树              tree:{hash}（派生缓存）   文件版本 + fork；权威副本是 CAS tree 对象

字节层   CAS                    <db>/objects/{hash}       不可变、内容寻址、永不覆盖；blob + tree 统一对象

物化层   Workspace              checkout(snapshot)        真实工作目录（可选 FUSE 捕获写入；P0 不引入）
```

**写入顺序**：先把字节写入 CAS（write-if-absent，临时文件 + `fsync` + 原子 `rename`）→ 再一个 RocksDB `WriteBatch` 写日志 + fact + 时间/scope/因果索引 + 快照元数据 + outbox + 水位。`event:v2:log` **从不删除**；现有 `outbox`（索引追赶队列，可 `compact_outbox_through`）是**独立派生**，不是真相。

### 3.1 重建边界（CodeRabbit #1 / Gemini [1.4]）

「可 drop 后重建」必须有明确边界，不能笼统宣称「一切可从日志重建」：

1. **重建对象**：`fact:v1:event*`、`fact:v1:session_state*`、`fact:v1:event`、事件派生 outbox `EventAppended`、`snapshot:*`、`tree:*`（派生缓存）、`event_document/*` 对应的 BM25/向量文档、`session_state`/`session_state_known`。**快照树权威副本在 CAS**，不依赖 RocksDB。
2. **真相 = `event:v2:log` + CAS**。树结构存为 CAS 对象（`bincode(Vec<TreeEntry>)`，与 blob 同一对象模型）；`tree:{hash}` 仅加速查询。
3. **单一真相闭环**：fork / branch move 也产生事件（`snapshot.fork` / `branch.update`），重建后分支与谱系不丢失。
4. **避免第二真相源**：不允许「日志写成功但 projection 已写」被当成两个独立真相；projection 始终可丢。

### 3.2 Fact 迁移（CodeRabbit #1）

当前 `StorageFactStore::put_fact` 走 `put_raw`、`delete_fact` 走 `delete_raw`，**不进 outbox**；图写 `put_node`/`put_edge` 进 `MutationEvent` outbox 但 outbox 会 compact。在 `event:v2:log` **成为权威之前**，必须：

1. **一次性迁移（migration）**：
   - 快照当前 `fact:v1:*`（`StorageFactStore::predicate_keys()` + `facts_for`），为每条产出 `kind="migration.fact.assert"` 事件（携带完整 `Term` bincode）；
   - 快照当前图（`node`/`edge`），产出 `kind="migration.graph.mutate"` 事件（携带实体完整快照 + op）；
   - 迁移事件 `causation=None`，`recorded_micros`=迁移时间，`scope="migration"`；已 compact 丢失的旧 `MutationEvent` 不要求恢复；迁移基于**当前存储快照**重新生成可重放事件；
   - **切换原子性 + 并发写窗口（round-2 CR#2 + G[1.4]#1）**：整个迁移必须在**持有 `Storage` 单写锁 `write_guard` 的同一临界区**内完成：**先 quiesce/阻塞一切常规 fact 写（`put_fact`/`delete_fact`）+ graph 写（`put_node`/`put_edge`/delete…）** → **再**拍 `fact:v1:*` + graph 快照（`StorageFactStore::predicate_keys()`+`facts_for` + graph snapshot）→ 写 `migration.*` 事件 → **写 `meta` 迁移完成水位** → **开启 event routing（append-only 事件化）**。**恢复常规写仅在「迁移水位已写 **且** event routing 已激活」两个条件都满足后**。否则快照开始后、append-only 生效前并发到达的写既不在迁移快照内、也不产出增量事件，重放会丢失。
2. **此后每个 supported fact mutation 都产出可重放事件**（同 `WriteBatch` 原子写）：
   - FactStore：`kind="fact.assert"` / `kind="fact.retract"`，携带完整 `Term`（bincode）；
   - 图：`kind="graph.mutate"`，携带 entity + op + 变更后完整快照；
   - 系统投影（`event_*`/`session_state*`/`snapshot*`/`tree`）由 append 逻辑内部生成，不走用户态。
3. **`put_raw` 收紧 + 调用链衔接（round-2 G[2.1]）**：`validate_raw_key`（`zlf-storage/src/raw.rs`）在 `GRAPH_PREFIXES` 增加 `event:v2:`、`event:`、`fact:v1:`（`event:v2:*` 只能走 `append_events`）。非 fact 的原始键不属于可重放真相，明确排除在 fact 重建边界外。
   - **关键**：当前 `StorageFactStore::put_fact` 用 `storage.put_raw(...)`、`delete_fact` 用 `storage.delete_raw(...)`。一旦 `validate_raw_key` 拦 `fact:v1:`，**`StorageFactStore::put_fact`/`delete_fact` 也会被一并拒绝**。改造后 **`StorageFactStore::put_fact`/`delete_fact` 不再调 `put_raw`/`delete_raw`**，改调 `zlf-storage` **新增受控写接口** `Storage::apply_fact_mutation_with_event(...)`（或复用 `append_raw_events_with_facts`），在 **`zlf-storage` 内部组装 `WriteBatch`，同时写 `fact:v1:*` + `event:v2:log` 的 `fact.assert`/`fact.retract` 事件**，对外彻底封死 `put_raw("fact:v1:...")` 旁路。`delete_raw(fact:v1:...)` 同样拦截，fact 删除走 `StorageFactStore::delete_fact`→受控接口。
4. **fact-level invalidation**：fact.assert/fact.retract 与 graph 写一样，在写后 `refresh_registry()` + `table_manager.invalidate_facts(...)` / `invalidate_predicates(...)`（§4.3）。

## 4. 第一部分：Session 日志与事件存储

### 4.1 规范事件记录

**`TemporalEvent` 放 `zlf-core`（不放 `zlf-index`）。** `zlf-index` 不依赖 `zlf-storage`，而 `event:v2:*` 写在主 `<db>/storage`；`TemporalEvent` 只用 `zlf_core::{Value, EntityRef}`，无依赖问题。与旧 `EventRecord` / `ValidityRecord` 共存（旧 `temporal:v1` 键族和 4 个谓词 `temporal_on/2`、`temporal_between/3`、`valid_at/2`、`valid_overlaps/3` 不动）：

```rust
pub const EVENT_SCHEMA_VERSION: u32 = 2;

pub struct TemporalEvent {
    pub sequence: u64,              // 全局单调，日志游标；由 append_events 在单写锁下分配
    pub scope: String,              // session id；"" 表示全局事件
    pub kind: String,               // "tool.call" / "fs.write" / "message" /
                                    // "snapshot.commit" / "snapshot.fork" / "branch.update" /
                                    // "fact.assert" / "fact.retract" / "graph.mutate" / "migration.*"
    pub at_micros: i64,             // 事件发生时间（event time / valid time）；可乱序补录
    pub recorded_micros: i64,       // 系统记录时间（transaction time）；单调，按 append 顺序
    pub entity: Option<EntityRef>,  // 主体：节点 / 边 / 文件
    pub payload: Value,             // zlf_core::Value，任意结构化内容
    pub causation: Option<u64>,     // 父事件 seq（因果链）
    pub content_ref: Option<String>,// blob_hash / tree_hash（文件相关事件）；tree 同时是 CAS 对象
}
```

**通用性**：不含 `session_id` / `blob_hash` 等专用字段。`scope` 只是任意事件的归属键；业务语义全在 `kind` + `payload`。例如：

| 场景 | kind | scope | entity | payload |
|---|---|---|---|---|
| 工具调用 | `tool.call` | session id | 无 | `{name, args, result_ref}` |
| 文件写入 | `fs.write` | session id | `node:src/main.rs` | `{old_hash, new_hash, diff_ref}` |
| 快照提交 | `snapshot.commit` | session id | 无 | `{message, parent, root_tree, tree_cas_ref, snapshot_id}` |
| 分支/fork | `snapshot.fork` / `branch.update` | session id | 无 | `{name, source_snapshot, new_snapshot, branch, head}` |
| fact 写入 | `fact.assert` / `fact.retract` | session id 或 `""` | 可选 | `{term_bincode}` |
| 图变更 | `graph.mutate` | session id 或 `""` | entity | `{op, snapshot}` |
| 业务事件 | `order.created` | `""` | 无 | `{order_id, amount}` |

### 4.2 RocksDB 键族（主 `<db>/storage`）

```text
event:v2:log:{be_u64(seq)}                       -> bincode(TemporalEvent)   规范记录（唯一副本；从不删除）
event:v2:time:{ordered_micros}:{be_u64(seq)}     -> []                       时间二级索引（单次连续 range scan；见 nit 修正）
event:v2:scope:{hex(scope)}:{be_u64(seq)}        -> []                       session 索引
event:v2:scope_tail:{hex(scope)}                 -> be_u64(last_seq)         O(1) 取上一条同 scope seq（event_next 的 Prev）
event:v2:cause:{be_u64(parent)}:{be_u64(child)}  -> []                       因果边索引
event:v2:state_open:{hex(scope)}:{hex(key)}      -> bincode(StateOpen)       O(1) 反查当前开区间（见 §4.4/§4.6）
event:v2:meta:next                               -> be_u64(next_seq)         独立水位（不复用 outbox 的 NEXT_SEQUENCE_KEY）
```

- 二级索引不存 payload，点查日志键取完整记录。
- `ordered_micros` 复用现有 `encode_ordered_micros()`（符号位翻转保序，8 字节）。
- **drop `{gen}`**（Gemini nit）：新 `event:v2:time` 不放 `{gen}`，跨 generation 的 `[From,To)` 一次连续 range scan；`tx_gen` 存在主记录或 key 尾部。（现有 `temporal:v1` key 含 `{gen}` 且按 gen 扫描，但那是另一个独立 DB；新键不沿用。）
- `hex()`：当前在 `zlf-storage::bulk::hex`（`pub(crate)`）；**不是** `temporal_manifest_store.rs`（该文件不存在）。事件层在 zlf-storage 内复用，或下沉 zlf-core。
- 大端 u64 保证字典序 = 数字序。
- `event:v2:` / `event:` 前缀加入 `raw.rs::GRAPH_PREFIXES`（`validate_raw_key`）禁止 `put_raw` 绕过；`fact:v1:` 同样禁直接 raw 写（§3.2）。
- `StateOpen { old_key: Vec<u8>, old_term: Term-bytes, old_seq: u64, old_from: i64 }` 精确保存当前开区间，用于闭合删除（无需全表扫描；见 Gemini [1.3]）。
- `event:v2:*` **不进** `is_reserved`（否则读不到），用 `is_projected_fact`（§4.4）。

### 4.3 写入路径（crate 分层 + 原子 + 缓存失效）

**crate 依赖方向（Gemini [1.2]）**：实际为 `zlf-core → zlf-storage → zlf-prolog → zlf-query`；`zlf-prolog` 依赖 `zlf-index`；**`zlf-index` 不依赖 `zlf-storage`**；`zlf-storage` 仅依赖 `zlf-core`。因此：

- **不可**把 `append_events` + `event_facts` + `fact_storage_key` 放 `zlf-index`（`Term`、`fact_storage_key`、`bincode(Term)` 在 `zlf-prolog`；`zlf-index` 调不到；且 `zlf-storage` 写 `event:v2:*` 不能反向依赖 `zlf-prolog`）。**原设计中 `zlf-index` 作为 append 落点不成立。**
- **分层职责**：
  - `zlf-storage`：公开原子批次原语 `Storage::append_raw_events_with_facts(...)`（或 `append_events_atomic`），内部 `pub(crate) write_guard` + 分配 `event:v2:meta:next` + `outbox` + `WriteBatch`；不引用 `Term`，接收已投影的原始 `(key, value)` 字节对。
  - `zlf-prolog`：`event_facts(&TemporalEvent) -> Vec<Term>` + `pub fn fact_storage_key(&Term) -> WamResult<Vec<u8>>`（抽出 `storage_key`+`canonical_identity`）+ `fact_storage_value`；把 fact 记录传入 storage 同一 `WriteBatch`。
  - `zlf-query`：`ZlfDatabase::append_events(&[TemporalEvent]) -> Result<AppendOutcome, AppendError>`（在单写锁下分配 seq、组装 facts、调 storage、提交后失效缓存；**committed vs cache 分开**，见下）+ `ZlfDatabase::rebuild_session_state(scope, key)` + `read_events_after(cursor, scope?, kind?, limit)`。
- **`zlf-storage` 可见性**（Gemini [1.2]）：当前 `write_guard`、`db`、`NEXT_SEQUENCE_KEY`、`outbox_key` 全 `pub(crate)`，`allocate_sequence` **不存在**（sequence 用 `latest_mutation_sequence()+1` + `next_mutation_sequence()` private）。**收敛为公开 API**，调用方不直接碰 `db`/`WriteBatch`/`outbox_key`。下文不再出现 `storage.write_guard()` / `storage.db` / `storage.allocate_sequence`。

```rust
// ZlfDatabase::append_events（草图；真实层级见上）
// round-2 CR#5 + G[1.3]：WriteBatch 已提交 vs 缓存失效失败 必须区分！
pub fn append_events(&self, events: &[TemporalEvent]) -> Result<AppendOutcome, AppendError> {
    // storage 内部持 write_guard，单写者；不调 catch_up_indexes()
    let assigned = self.storage.append_raw_events_with_facts(   // ---- 一次原子 WriteBatch 提交 ----
        events,
        |ev| event_facts(ev).into_iter()                        // zlf-prolog
            .map(|t| Ok((fact_storage_key(&t)?, fact_storage_value(&t)?)))
            .collect::<Result<Vec<_>>>(),
        |batch_ctx| { /* scope_tail / event_next / session_state / state_open / snapshot... */ },
    ).map_err(AppendError::NotCommitted)?;                       // 仅此类错误=未提交、可安全重试
    let sequences: Vec<u64> = assigned.iter().map(|e| e.sequence).collect();
    // ---- 提交后缓存失效（Gemini [1.2]）；失败不能让已提交 batch 看起来未提交 ----
    let affected = event_predicates(&assigned);                 // event/5, event_*, session_state/*, session_state_known/*, snapshot/*…
    let mut cache_refreshed = true;
    if let Err(e) = self.refresh_registry() { cache_refreshed=false; mark_needs_refresh(); /* 下次查询入口重试 */ }
    if let Err(e) = self.table_manager.invalidate_predicates(&affected) { cache_refreshed=false; mark_needs_refresh(); }
    // 两选一返回：
    //   Ok(AppendOutcome { sequences, cache_refreshed })                         // 已提交；cache_refreshed=false 表示需 recover_invalidation
    //   或 Err(AppendError::CacheInvalidationFailed { committed_sequences: sequences, source })  // 已提交！不是 NotCommitted
    Ok(AppendOutcome { sequences, cache_refreshed })
}
```

**append_events 结果/错误（round-2 CR#5 + G[1.3] blocking）**：
- `WriteBatch`（含 `event:v2:log:{seq}` + `event:v2:meta:next` + fact + outbox）**提交成功后**，再做 `refresh_registry()` / `table_manager.invalidate_predicates(&affected)`；后两者用 `?` 直接抛会让调用方**误判未提交**、重试产生**重复事件**（新 seq）。**禁止**把「已提交 + 缓存失败」折叠成普通 `Err`。
- 采纳两者之一：① **committed vs cache 分离**：`AppendOutcome{sequences, cache_refreshed}` 或 `AppendError::CacheInvalidationFailed { committed_sequences, source }`（**带回已分配 `sequences`**），`NotCommitted` 与 `CacheInvalidationFailed` 区分；② **dirty 自愈**：失败时置 `registry`/`table_manager` `needs_refresh=true`，**下次查询入口强制重试刷新**；`RocksTableBackend` 持久化表清理尽量**并入同一事务**或用 **dirty generation / stale flag** 延迟自愈。
- **幂等/恢复**：重试 invalidation **不重新 append**；`append_events` 的 append 部分幂等（已提交不重复追加）；提供 `recover_invalidation()` / `rebuild_registry()`；调用方只对 `NotCommitted` 重试 append。
- `append_events` 返回 `sequences`（即使 cache 失败也返回）。

**`MutationEvent` / `MutationKind` 真实结构（Gemini nit；订正原 §4.3/§4.6/§6.1）**：

```rust
// zlf-storage::lifecycle（MUTATION_EVENT_SCHEMA_VERSION=1）
pub struct MutationEvent {
    pub schema_version: u32,
    pub sequence: MutationSequence,     // outbox seq（与 event:v2 seq 分离）
    pub entity: Option<EntityRef>,
    pub source_version: MutationSequence,
    pub kind: MutationKind,
    pub occurred_at: DateTime<Utc>,
}
pub enum MutationKind {                 // 在 lifecycle.rs，不是 mutation.rs
    Upsert { changed_fields: BTreeSet<String> },
    Delete,
    RebuildRequired { bulk_id: String },
    ConfigurationChanged { namespace: String, artifact_ref: String },
    EventAppended { event_sequence: u64 },   // 新增；**kind 变体**，不是 MutationEvent::EventAppended
}
// append_events 写： MutationEvent { sequence: <outbox seq>, kind: MutationKind::EventAppended { event_sequence: seq }, .. }
```

- `MutationKind::EventAppended { event_sequence: u64 }`（统一字段名 `event_sequence`；原 v1 文档 `sequence`/`event_sequence` 混用已订正）。
- 现有 `append_event_at(...)` 写 `MutationEvent { kind, .. }` + `NEXT_SEQUENCE_KEY` + `entity_state_key` + `outbox_key`；复用其形状，不另造 `MutationEvent::EventAppended`。
- 现有 `MutationKind` 在 `zlf-storage::lifecycle.rs`（`mutation.rs` 引用 `crate::MutationKind`）。原 §4.6 写 `lifecycle.rs`、§8.1 写 `mutation.rs`、伪代码写 `MutationEvent::EventAppended`，均已订正。

**关键已存在改动**：把 `fact_store.rs` 中「Term → `fact:v1:` 键」逻辑抽成纯函数 `fact_storage_key(&Term)`（当前 `storage_key(PredicateKey, identity)` private + `canonical_identity`；`fact:v1:{name_len}:{name}/{arity}:{identity}`，见 §4.4/附录 B），才能塞进同一个 `WriteBatch`。

### 4.4 投影成 fact（全部 arity ≥ 3，ground）

| 谓词 | 含义 | 备注 |
|---|---|---|
| `event(Seq, Scope, Kind, At, Recorded)` | 事件主记录 | 5 元；双时间轴；**reserved + readonly-user + 禁 retract** |
| `event_next(Prev, Seq, Scope)` | 相邻事件（同 scope，按 **seq** 顺序） | **有序回放靠它**；`Prev` 来源 `event:v2:scope_tail`（O(1)，§4.2）；不受 event-time 乱序影响 |
| `event_entity(Seq, Entity, Role)` | 主体 | `Role = subject / object` |
| `event_payload(Seq, Key, Value)` | 结构化属性 | 精确查询；`Value→Term` 规范化（`term_json` 是反向 Term→JSON，见下） |
| `event_causation(Parent, Child, Kind)` | 因果边 | **统一名 `event_causation/3`**（原 v1 §4.3 写 `event_caused_by`、§4.4 写 `event_causation`，混用；订正）；可 tabling 递归闭包；键 `event:v2:cause` |
| `event_document(Seq, DocId, Field)` | BM25 交叉引用 | 从检索结果跳回事件 |
| `event_invalidated(OldSeq, At, Reason)` | 失效（不删除） | as-of 审计，对齐 Graphiti「失效而非删除」 |
| `session_state(Scope, Key, Value, Seq, From, To)` | 区间版本状态（事件时间轴） | §4.6；`To = null` 仍有效；**禁用户 assert**；retract 按下述处置 |
| `session_state_known(Scope, Key, Value, Seq, ValidFrom, ValidTo, RecordedFrom, RecordedTo)` | **双时态（bitemporal）区间版本状态**（event-time `ValidFrom/ValidTo` × transaction-time `RecordedFrom/RecordedTo`） | 答「在事务时间 KnownAt，系统所知该 `(Scope,Key)` 在 event-time `ValidT` 的状态」；**8 元**（Gemini round-2 [1.1] scheme A）；**禁用户 assert + 禁 retract**；不与 `session_state/6` 混用；保留 `recorded_micros` 轴 |
| `snapshot/*`, `tree`, `blob`, `event_document/*`… | 其它系统投影 | reserved + readonly-user |

**保护规则（CodeRabbit #2 + Gemini [1.1] blocking —— 关键修正）**：

当前 `is_reserved` 语义是「**该谓词不属于 FactStore / 非本 Provider**，读时跳过」，**不是**「用户不可写」！`FactStoreProvider::facts_for`（`fact_store_provider.rs`）`if key.arity < 3 || is_reserved(key) { return Ok(vec![]) }`；`fact_key.rs::term_to_fact_key` 同样 `is_reserved → None`；`fact_store.rs::validate_fact` `is_reserved → ReservedPredicate`；`fact_routing.rs::route_retract` `is_reserved → unsupported`；`zlf-query::registry::is_logical_fact_head` `!is_reserved`。`is_reserved` 名单 = canonical graph `{node,label,property,edge,mode}` + builtin + index + graph-algorithm + graph-view。

**把 `event/5` + `event_*` + `session_state/*` 直接塞进 `is_reserved` 会让 `FactStoreProvider::facts_for` 返回空集，§4.5 全部查询失效！** 必须**拆成两个函数**：

```rust
// fact_store.rs
pub fn is_reserved(key: &PredicateKey) -> bool { /* 原样不动：非 FactStore 承载 */ }

pub fn is_projected_fact(key: &PredicateKey) -> bool {   // 新增
    (key.name == "event" && key.arity == 5)              // event/5 显式（"event_" 前缀不匹配 "event"！）
        || key.name.starts_with("event_")                // event_next/event_entity/event_payload/
                                                         // event_causation/event_document/event_invalidated/…
        || key.name == "session_state" || key.name == "session_state_known"  // 系统投影名（session_state/6、session_state_known/8）
}
```

- **读入口只拦 `is_reserved`**，放行 `is_projected_fact`：`FactStoreProvider::facts_for`、`term_to_fact_key`。
- **写/删入口拦 `is_reserved || is_projected_fact`**：`fact_routing::route_fact_write`、`fact_routing::route_retract`、`StorageFactStore::put_fact`/`delete_fact`、**`zlf-query` 面向用户 assert/retract + 裸 put/delete fact 入口**、`zlf-query::is_logical_fact_head`。
- `predicate_catalog.rs` + `PredicateRegistry`：注册 event/session 谓词为**新 `PredicateKind::ProjectedFact`**（只读系统投影）；**不要**加进 `is_reserved`。
- **`event/5` 显式保护**（CodeRabbit #2）：`(name=="event" && arity==5)`；**`event_*` 前缀**匹配 `event_next`…；禁 `assertz(event(...))`、`assertz(event_*(...))`、`retract(event(...))`、`retract(event_*(...))`、裸 raw 写。
- **内部写用纯函数生成键直接 `batch.put/delete`，不走用户态 `StorageRetract`**；区间闭合删除旧 open `session_state/6` 用 `batch.delete(old_key)`，`old_key` 由 `event:v2:state_open` 精确取出（§4.6）。
- `event_*` 名义冲突：当前 `event_*` 非保留，新设计**保留整个 `event_*` 前缀**给系统；现有用户 `event_*` fact 需迁移改名（见迁移）。

**Reviewer 冲突处置（`session_state` retract；round-2 CR + G[1.2] + 自洽修正）**：v1 用户态 retract、CR round-1「保留 session_state retract」、原设计 vs G[1.1]/G[1.2]「系统投影禁 assert+retract」以及 v2 内部「拦 `is_reserved||is_projected_fact` 禁 retract」**前后矛盾**。**统一拍板**：
- **`session_state/6` 与 `session_state_known/8` 禁用户 assert + 禁用户 retract + 读放行**；`route_fact_write`/`route_retract` 统一拦 `is_reserved || is_projected_fact`；内部区间闭合用 `batch.delete`，**不走用户态 `StorageRetract`，不产生 `fact.retract(session_state(...))` 日志**（不污染唯一真相，§3.2）。
- **重建 = 显式 `ZlfDatabase::rebuild_session_state(scope: Option<&str>, key: Option<&str>)`**（Rust API/CLI，非 Prolog `retract`）：在 `write_guard` 下从 `event:v2:log` 原子重算并**覆写 `fact:v1:session_state/6:*` + `event:v2:state_open:*`（+ session_state_known）**，重建完成前阻塞读取/不暴露悬空投影，再恢复读取；不与普通 retract 混淆。
- event 家族（`event/5`+`event_*`）+ `session_state_known/8` 一律禁 assert+禁 retract。
- round-2 **CR#1 + G[1.2]** 已采纳；原「session_state 允许 retract 重建 hook」**放弃**。

**fact key 真实布局（订正 Gemini [1.3] 的描述）**：`fact:v1:{name_len}:{name}/{arity}:{identity}`，`identity` = **FNV-1a( canonical bincode(完整 Term) )**（`canonical_identity`/`logical_identity`，`fact_store.rs`），**没有 `arg1_hash`，不是 `fact:v1:session_state:6:{arg1_hash}:{term_hash}`**。`fact_storage_key` 必须与 `put_fact` 共用 `canonical_identity`，invalidation 才对齐。`fact_key::term_to_fact_key` 是另一回事（`FactKey::Logical{identity}` 用于 tabling invalidation）。

**`Value → Term` 规范化**：`event_payload(Seq,Key,Value)`；`zlf_core::Value`（`Null`/`Bool`/`Number(f64)`/`String`/`Array`/`Object`）→ `Term`。`Term` 变体 = `Variable`/`Atom`/`Integer(i64)`/`Float(f64)`/`String`/`Compound{name,args}`/`List`/`Object`（**`Integer`，非 `Number`**）。映射参考 `zlf-query::profile_store::term_json`（注意它是 **Term→JSON**，本处需**反向** Value→Term；原 v1「反向参考」表述保留）。`Null→Atom("null")`/专用、`Bool→Atom(true/false)`、`Number` 整数→`Integer` 否则 `Float`（finite 校验）、`Object→Term::Object`；fact 必须 **ground + finite + 非保留名**（`validate_fact`）。

### 4.5 查询示例

```prolog
% 按 session 有序回放（event_next 链；seq 顺序）
?- event(1, S, _, _, _), event_next(1, N, S), event(N, S, K, _, _).

% 精确属性 + 普通图事实 join
?- event_entity(Q, E, subject), node(E), label(E, person),
   event_payload(Q, "new_hash", H).

% 因果闭包（unified event_causation/3）
:- table caused_by/2.
caused_by(A, B) :- event_causation(A, B, _).
caused_by(A, B) :- event_causation(A, C, _), caused_by(C, B).

% as-of 状态（事件时间轴）
state_at(S, K, V, T) :-
    session_state(S, K, V, _, F, To), F =< T, (To == null ; T < To).

% 事务时间轴：「当时系统知道什么」
% round-2 [1.1] bitemporal：event-time ValidT × known-at recorded KnownAt
state_known_at(S, K, V, ValidT, KnownAt) :-
    session_state_known(S, K, V, _, VF, VT, RF, RT),
    VF =< ValidT, (VT == null ; ValidT < VT),     % event-time validity
    RF =< KnownAt, (RT == null ; KnownAt < RT).   % known at recorded time

% 全文检索跳回事件
?- bm25("connection timeout", D, Score),
   event_document(Q, D, _), event(Q, S, _, _, _).
```

### 4.6 `session_state` 更新语义（CodeRabbit #3 + Gemini [1.3] + [1.4]）

`session_state(Scope, Key, Value, Seq, From, To)`，`(Scope,Key)` 上**半开区间 `[From, To)` 按 event-time `at_micros` 排序，不重叠**，`To=null` 为当前开区间。原 v1「新事件 retract 旧 open、`To=当前时间`、插入新 open」**只在 event-time 单调时正确**；CR#3 指出乱序会产生 `From > To` 与错误 as-of。修正：

**(a) 乱序 event-time 插入（CR#3）**
- 事件按 **seq（recorded/append 顺序）** 追加，但 `at_micros`（event time）可乱序补录。
- 新 state 事件 `e`（`t=e.at_micros`, `s=e.sequence`, `v`, 同 `(scope,key)`）**按 `(t, s)` 插入 event-time 排序位置**，**不盲目把现有 open `To` 改成 `t`**。
- 「已有值在 `t` 之后仍有效」的记录**不被关闭**；只关闭被新事件覆盖的那一段。示例：已有 `A[20, null)`，补录 `B` 于 `t=10` → 结果 `B[10,20)`, `A[20,null)`（**不是** `A[10,null)` + `B[10,null)`，也不是 `A` 关到 10）。
- **永不产生 `From > To`**：`To` 只能 `null` 或 `> From`；若 `t <= From` 处理插入/切分/替换而非生成负区间；同 `(t)` 用 `s` 断 tie。

**(b) 两种实现路线（择一）**
1. **增量 + O(1) 反查（Gemini [1.3] 推荐）**：
   - `event:v2:scope_tail:{hex(scope)}` → `last_seq`，O(1) 生成 `event_next(Prev,Seq,Scope)`（§4.2）；
   - `event:v2:state_open:{hex(scope)}:{hex(key)}` → `StateOpen{old_key, old_term, old_seq, old_from}`，O(1) 定位当前开区间的精确 `fact:v1:...` key → 同 `WriteBatch` `batch.delete(old_key)` + 插入闭合 `To` 版本 + 插入新开区间；
   - **同 batch 内维护内存 HashMap**（key `(scope,key)` / `(scope,)`），处理**同 batch 多条同 `(scope,key)` / 同 scope 事件**；
   - 对「乱序插入到历史区间」的 `state_open` 维护，增量变复杂；此时退化到 (c)。
2. **(c) order-insensitive 重建（最简正确）**：对受影响 `(scope,key)`，从 `event:v2:log` 重放该 key 的全部 state 事件，重新计算半开区间，**原子 replace 该 key 的所有 `session_state` 行**；对 event-time 乱序**天然正确**；event_next/scope_tail 仍 O(1)。代价是该 key 重扫。**默认推荐 (c) 作为正确性兜底**，(1) 作为性能优化。

**(d) `session_state_known/8`（双时态 bitemporal；round-2 CR#3 + G[1.1]）**：当补录/修正事件到达时，`session_state`（事件时间轴）的旧区间被改写；原 v1 的 `session_state_known/6`（仅事务时间区间）**会在乱序补录历史事件时丢失「系统当时所知的 event-time 状态」**（例：`recorded=100` `A@20`→`A[20,∞)`；`recorded=200` 乱序 `B@10` 切分为 `B[10,20),A[20,∞)`，但 `at>=20` 当前值仍 `A`；6 元无法表达）。修正采 **scheme A（标准双时态 8 元）**：`session_state_known(Scope, Key, Value, Seq, ValidFrom, ValidTo, RecordedFrom, RecordedTo)`。
- 每次 event-time 区间被**插入/切分/闭合**时，将受影响的旧双时态行标记 `RecordedTo=recorded_micros`，插入切分后的新行（`RecordedFrom=recorded_micros`,`RecordedTo=null`）；event-time 半开 `[ValidFrom,ValidTo)` + transaction-time 半开 `[RecordedFrom,RecordedTo)` 均不重叠、不产生 `From>To`。
- **查询 `state_known_at(Scope, Key, Value, ValidT, KnownAtRecordedT)`**（round-2 G[1.1]；5 参数 `state_known_at/5`，非原 `state_known_at/4`）；保留 `recorded_micros` 轴回答「在事务时间 KnownAt，系统所知 event-time ValidT 的状态」；**仅切分历史区间、未改变当前开区间胜出值时，不关闭当前 known 区间**。
- **若坚持 6 元**（scheme B），须收敛语义为「事务时间 T 当下、系统所知 `(Scope,Key)` 最新 event-time 末端 current tip 胜出值」，并在 `at_micros < old_from`（不改 current tip）时不关闭当前 known 区间；但**推荐 scheme A**。

**(e) 单调性**：不要求 `at_micros` 全局单调（CR#3 要求支持乱序）；`recorded_micros`/`sequence` 单调。若产品选择禁止乱序，则须 `at_micros` 单调不减 + 否则 `InvalidValidTimeOrder`（Gemini [1.3] 提供的两条路线之一）——**本设计选「乱序插入/切分」，不拒绝**。

### 4.7 payload → BM25 文档（异步投影）

```text
文档 ID:   IndexDocumentId::new(EntityRef::Node("event:{seq}"), field, ordinal)
文本来源:  payload 文本字段 → HashMap<String, Value> → 按字段分块
写入:      EventDocumentTarget (impl IndexTarget)
           消费 MutationKind::EventAppended { event_sequence }   // 见 §4.3 真实结构
           复用 reconcile_manifest / Bm25Index::apply
交叉引用:  event_document(Seq, DocId, Field)
scope:     每个文档/向量记录写入 scope 字段（§6.3/§9.6）；检索先 scope 过滤再 Top-K，
           避免跨 session 高分挤出当前 scope 召回（Gemini #6）
```

`MutationKind::EventAppended { event_sequence }` 加在 `zlf-storage::lifecycle.rs`；**向量**检索放 v2（已有独立 embedding worker，但不宜进第一版同步写路径）。**不在写路径 `catch_up_indexes()`**。

### 4.8 受影响谓词与缓存失效（tabling / registry）

append 写入的谓词集合 `affected`（至少 `event/5`、`event_next/3`、`event_entity/3`、`event_payload/3`、`event_causation/3`、`event_document/3`、`event_invalidated/3`、`session_state/6`、`session_state_known/8`、`snapshot/*`…）。提交后 `refresh_registry()` + `table_manager.invalidate_predicates(&affected)`（+ fact-level `invalidate_facts`）。否则 `:- table caused_by/2.` 的 `RocksTableBackend` 持久化闭包**永不失效**（Gemini [1.2]）。对照现有 `zlf-query::mutation`/`table`：`refresh_after_mutation` / `finish_property_mutation` / `invalidate_fact` / `invalidate_predicates`。（Gemini 引用 `execute_mutations` @ `zlf-query/lib.rs`，实际拆在 `mutation.rs`/`table.rs`。）

## 5. 第二部分：带快照的对象存储

### 5.1 RocksDB 元数据键族

```text
snapshot:{id}              -> { parent, seq, root_tree, created_at, actor, message,
                                event_seq, scope, tree_cas_ref }   // snapshot id 显式；可重放
tree:{tree_hash}           -> bincode(Vec<TreeEntry>)              // **派生缓存**；权威副本是 CAS tree 对象
blob:{blob_hash}           -> { size, chunk_ids }                  // v2 才有 chunk_ids
snapshot:head:{branch}     -> snapshot_id
snapshot:meta:next         -> u64
branch:{name}              -> snapshot_id
```

### 5.2 CAS 字节层（CAS 原子落盘 + 校验 + 路径安全；CodeRabbit #4/#5 + Gemini [2.2]/[2.3]）

```text
<db>/objects/{hash[0..2]}/{hash[2..4]}/{hash}    // v1：整文件 blob；**tree 对象也放这里**
<db>/chunks/{hash[0..2]}/{hash[2..4]}/{hash}     // v2：CDC 分块
```

**(a) 原子发布（CR#4 + Gemini [2.2]，CodeRabbit #4）**：
1. 写**同分区临时文件** `<db>/objects/tmp/{uuid}.tmp`；
2. 写完 `file.sync_all()`（fsync 字节）；
3. `std::fs::rename(tmp, final)` **原子发布**到 `<db>/objects/{hash[0..2]}/{hash[2..4]}/{hash}`；
4. **fsync 目录项（必选，非 best-effort；round-2 CR#4 + G[1.4]#2）**：`file.sync_all()` 只保证文件数据+inode 落盘；`rename(tmp,final)` 改的是**目标目录项**，首次创建的 `{hash[0..2]}/{hash[2..4]}` 分片父目录也是新目录项。必须**成功 `sync_all()`（fsync）目标目录 + 每一个新创建的父目录**后才继续；**任何必选同步失败则不提交 snapshot 元数据**（避免 RocksDB WAL 已提交 `snapshot:{id}` 但 CAS 目录项掉电回滚丢失 → `checkout` 对象缺失）。Linux/macOS（ext4/xfs/APFS）均适用；非 Unix 平台按其目录 flush 语义。
5. **只有完整对象存在才计为「已存在」**：若 `final` 已存在，**校验长度 + hash** 后幂等跳过；**绝不**因文件名存在而跳过不完整对象；临时文件崩溃残留由 GC 清理 `tmp/`。
- **元数据 `WriteBatch` 必须在对象完整发布 + 目录项持久化成功之后提交**；不发布引用未完整对象的 snapshot；**durable directory entries before committing metadata**。

**(b) 读取校验**：按 hash 读回，可选校验哈希；hash 不匹配 → 报错（§7.2「完整性校验」）。`blob:{hash}` 只在对象完整后写。

**(c) v1/v2**：v1 整文件 blob（快照可用、完全相同文件自动去重）；v2 CDC 分块（大文件小改只存新块；LayerFS 157 快照比 Btrfs+zstd 小 19.9×）。

**(d) tree 对象（CR#5 + Gemini [1.4]#1）**：`bincode(Vec<TreeEntry>)` 作为 CAS 对象写入 `<db>/objects/...`（与 blob 同一对象模型，Git 风格 blob/tree）；RocksDB `tree:{hash}` 仅派生缓存；**重建 projection 仅凭 `event:v2:log` + CAS 可恢复 tree 与 head**。

**(e) `TreeEntry` 安全（Gemini [2.3]）**：
- `path` 必须**规范化相对路径**：无 `..`、无前导 `/`、无空段、无 `.`、NUL；拒绝逃逸 `target_dir`；
- `FileMode`：文件/目录/exec；**symlink 显式策略**——不跟随 symlink 写到 `target_dir` 外；要么跳过、要么 `FileMode::Symlink` 存 link target（不复制目标内容）；
- **checkout 清理多余文件**时跳过保留目录：`.zlf/`（DB）、`.git/`、`<db>` 所在目录、忽略白名单；不删除数据库/仓库自身；
- `commit_snapshot` 捕获时同样忽略 `target/`、`node_modules/`、`.zlf/`、`.git/` 等（Gemini #3 的 FUSE 替代建议）。

### 5.3 四个核心操作（+ no-op elision + 事件；CR#5 + Gemini [1.4] + PR review Q3）

| 操作 | 步骤 |
|---|---|
| `commit_snapshot(workspace, msg)` | diff 当前 tree 与工作目录 → 变化文件算 hash 写 CAS → 构造新 tree → **写 CAS tree 对象** → 一个 `WriteBatch` 写 tree(派生) / snapshot / head / 事件（`kind=snapshot.commit`, `content_ref=tree_hash`, payload 含 `root_tree`+`tree_cas_ref`+`snapshot_id`+`parent`） |
| `fork(source_id, name)` | 新 snapshot 记录 `parent=source`、`root_tree` 相同、head→新 id；**零字节拷贝**；**同 WriteBatch 写 `kind=snapshot.fork` + `kind=branch.update` 事件**；snapshot id/head 可重放 |
| `checkout(id, dir)` | 读 tree → 按 hash 从 CAS 取字节写文件 → 精确覆盖（删除 snapshot 外多余文件，但跳过保留目录）→ 恢复 mode → **路径安全 §5.2e** |
| `diff(a, b)` | 两个 tree 按 path→hash 比较，输出增/删/改 |

**No-op Snapshot Elision（Gemini #3 建议采纳）**：若计算出的 `root_tree` 与当前 `head` 相同，**不分配新 `snapshot:{id}`**，仅记录对应 `TemporalEvent.content_ref=tree_hash`；只读 tool call / 纯对话只写 `TemporalEvent`，不扫描目录。

辅助操作：`list_snapshots(scope)`、`snapshot_at(seq)`（取 seq ≤ T 的最新快照）、`gc()`。每次 commit/fork 都是事件，事件日志即快照的 reflog / operation log（jj 风格）。

### 5.4 原子性与崩溃安全（GC in-flight；CR#6 + Gemini [2.2]）

1. 先把变更字节写入 CAS（按 hash 幂等、原子 rename、完整性校验）；
2. 再在一个 RocksDB `WriteBatch` 原子写：tree(派生)、snapshot、head、事件日志、fact、outbox、水位；
3. 崩溃在 1↔2 之间 → 孤儿对象（或 `tmp/` 残留），GC 清理；崩溃在 2 之后 → 快照已完整发布；**不需要两阶段提交**；**不会发布引用已删对象的 snapshot**。

**GC（CR#6 + Gemini [2.2]；PR review Q4）**：
- **GC roots**：活跃 snapshot 集合 + 所有 `snapshot:*` 的 `root_tree` + CAS tree 对象引用的 blob + event `content_ref` + `branch`/`head`…；**从 roots mark 可达 blob/chunk/tree**，sweep 未引用；
- **in-flight 保护**：GC 与 `commit_snapshot` **互斥**——GC 获取**同一 `write_guard`**（或独立 commit-GC 锁），且**仅在不存在 in-flight commit 时运行**；二选一：① 序列化 GC 与 commit（单写者天然），② 维护 **in-flight 集合 / epoch**，commit 期间写入的对象在 WriteBatch 发布/abort 前不可 sweep；
- **安全阈值**：仅清理 `mtime` 早于安全窗口（如 `now-1h`）的未引用对象；清理 `tmp/`；
- **不会删除已发布 snapshot 引用的对象**；snapshot 发布与 GC 不并发；
- **v1 先不 GC**（对象只增不删），但接口预留 + `gc()` dry-run 统计（Gemini #4）；CR#6 要求 GC 时机设计**现在**到位。

### 5.5 单存储备选方案

若只想保留一个 RocksDB：开启 BlobDB（`Options::set_enable_blob_files(true)` + 大小阈值），大 value 自动落到 blob 文件、key 留在 LSM。仍是单库单 WriteBatch、原子性照旧，避免裸 LSM 因大 value 反复 compaction 的写放大。代价：没有独立对象层，跨机共享 / 内容寻址 / fork 元数据都要自己写。适合单机 harness。

## 6. 第三部分：作为 Agent 记忆 / 知识库

### 6.1 四层存储 → 四类记忆

| 记忆类型 | zlf 承载 | 现成接口 |
|---|---|---|
| 情景记忆（发生过什么） | event log + 时序索引 | `event/5`、`event_payload/3`、`event_causation/3`、`temporal_on/between`、`state_at/4`、`state_known_at/5` |
| 语义记忆（实体/关系） | 属性图 + FactStore + 编译规则 | `node/label/property/edge`、P/3+ 逻辑事实、`StorageRuleStore` |
| 检索记忆（文档/语义相似） | Tantivy BM25 + exact/HNSW 向量 | `bm25/3`、`vector_similar/3`、`retrieve/4`、`code_search`；**scope filter** |
| 程序性记忆（怎么做） | 持久化编译规则 | `store_rule` / `StorageRuleStore` / tabling |
| 工作记忆（当前状态） | `session_state/6` 投影 | `state_at/4`、`state_known_at/5` |

### 6.2 现有检索能力

- BM25：Tantivy，固定契约 `k1=1.2` / `b=0.75` / `unicode_jieba_v1`（中文可用），按 profile 字段选择。
- 向量：exact RocksDB 为准，HNSW 可选且自动降级；generation 校验防混用；chunking 四种形式。
- 混合检索：`retrieve/4` RRF（k=60，rank-only），candidate/page/answer 全套有限预算，temporal filter、graph filter、watermark 屏障、explain。
- 图推理：`reachable/shortest_path`、tabling 递归闭包、分层否定、proof/provenance。

### 6.3 缺的记忆策略（不是存储能力）

1. **摄取管道**：Graphiti / Mem0 用 LLM 从对话抽取实体、事实、时间、矛盾；zlf 不做抽取，需显式写 fact / 事件。补一个 worker：消费 event log → 产出实体/事实 → 以 `causation=Some(source_seq)` + `append_events` 写回（Gemini #5）。
2. **记忆类型与生命周期**：无 episodic/semantic/procedural/preference 原生区分，无晋升/衰减/遗忘。用谓词约定 + 规则解决（`memory_kind/3`、`memory_importance/3`）。
3. **重要度 / 新近度打分**：只有 rank-only RRF，无 recency decay / importance / access frequency；需检索后重排或改 scorer。
4. **矛盾检测与巩固**：`event_invalidated/3` 已预留，但检测在外部 worker。
5. **作用域 / 租户**：现无隔离；事件有 `Scope`，但 **BM25 / 向量索引无 scope 维度**；需在 profile / 检索里加 scope filter，**scope 进 Tantivy schema + 向量 metadata**，且**先 scope 过滤再 Top-K**（Gemini #6）。**建议从 P1 提前至 P1-1**（与 `EventDocumentTarget` 同步落地）。
6. **记忆压缩 / 摘要**：无 summarization / compaction，episodic 层会无限增长。
7. **运维前提**：BM25 需声明激活 IndexProfile；向量需 `embedding.enabled=true` + Ollama `bge-m3:latest` 1024 维。
8. **无高层 Memory API**：需封装 `remember / forget / search_memory`。

### 6.4 定位结论

zlf 可当记忆系统的**存储与查询内核**，不能当开箱即用的记忆服务。四类记忆都是同一事件流的投影，天然可重建、可审计、有 provenance——这是优于 Mem0 的地方；距 Zep/Graphiti 还差抽取、打分、巩固三块。

## 7. 第四部分：Harness 运行时剩余存储需求

### 7.1 已被覆盖

会话历史、消息/工具调用、有序回放、当前状态、as-of 审计、因果 blame、全文检索、文件版本/分支/回滚。

**备份（CR#7 + Gemini [2.4] + PR review Q4）**：当前仓库**没有** `ZlfDatabase::checkpoint` / `Storage::create_checkpoint`（§2.1）。需实现：
- `Storage::create_checkpoint(path)` 用 `rocksdb::checkpoint::Checkpoint`（硬链接 SST + 一致快照），`ZlfDatabase::checkpoint(path)` 封装；
- **备份必须同时包含 RocksDB checkpoint + `<db>/objects`（CAS）+ 其它独立 DB（`temporal:v1` event/validity、BM25/vector 索引目录，或声明从日志重建）**；
- **CAS 不可变文件**递归硬链接（失败回退 copy）到目标目录；
- **一致性协议**：checkpoint 期间阻止新 commit（`write_guard`/quiesce）；**先完成 CAS 对象（`rename` 已原子），再 checkpoint RocksDB**；CAS 对象只增不删，不会因 GC 在 checkpoint 后删掉已备份对象（GC 与备份互斥 §5.4）；
- **restore**：恢复 RocksDB checkpoint + `objects/`；校验 snapshot 引用的 blob/tree 均存在 + hash 校验；缺失对象报错；独立索引可从 `event:v2:log` + CAS **重建**（§3.1）。

### 7.2 还需在 zlf 里补的小件

| 优先级 | 需求 | 做什么 |
|---|---|---|
| P0 | Workspace 写捕获 | `checkout` 已能还原目录；要自动捕获 agent 每次写，需 FUSE 挂载或 harness 显式调 file-write API |
| P0 | 会话注册表 | `session(Scope, CreatedAt, Status)`、`session_head(Scope, SnapshotId, Seq)` |
| P0 | 断点续跑 | `run_state(RunId, Scope, Step, Status)`、`pending_tool(CallId, Scope, Args, Seq)` |
| P0 | 事件 tail / 订阅 | HTTP 加长轮询或真正订阅日志水位的 SSE；`read_after(cursor)` |
| P1 | GC / 保留策略 | 快照 GC + in-flight 保护（§5.4）、事件分段归档、配额；event log 本身不 compact |
| P1 | 权限策略版本化 | allow/deny 写成 fact + rule，随事件版本化 |
| P1 | 冲突合并 | 三方 merge + Conflict + `.lww`；v1 可先只支持单写者并拒绝冲突 |
| P1 | 完整性校验 | CAS 读回校验 hash，snapshot 带 checksum，tree/blob hash 校验 |
| P1 | 类型化组合查询 + 分页 | 现有时序谓词只有「时间 + 实体」，无类型维度；分页只在 Rust 库层 |
| P1-1 | Scope 隔离进 BM25/向量 | scope 进索引 + 先 scope 过滤再 Top-K（§6.3 #5；Gemini #6） |

### 7.3 不由 zlf 承担

进程/内存/网络快照、安全隔离边界、多机并发写、专用观测分析（Langfuse / OTel 可作投影消费者）、外部副作用撤销（需幂等键 + 补偿）。

## 8. 实施计划

| 阶段 | 内容 | 规模 | 估计 |
|---|---|---|---|
| P0-1 | 通用事件 + 日志键族 + `append_events` / `read_after` + fact 投影 + **fact.assert/fact.retract/graph.mutate + 迁移** + 缓存失效 | ~300 行 | 4–5 天 |
| P0-2 | `session_state/6` + `session_state_known/8` + `state_at/4` + `state_known_at/5` + `event_next/3` + `scope_tail` + `state_open` + `event_causation/3` + reserved/`is_projected_fact`/retract 保护 | ~180 行 | 1–2 天 |
| P0-3 | 快照元数据 + 整文件 CAS + **CAS tree 对象** + `fork/checkout/commit/diff` + **CAS 原子落盘 + 路径安全** + `snapshot.fork`/`branch.update` 事件 | ~420 行 | 3–4 天 |
| P1-1 | `EventDocumentTarget`（BM25 文档投影）+ **scope 过滤** | ~250 行 | 2 天 |
| P1-2 | `checkpoint`（RocksDB + CAS + 独立库 + restore）+ **GC in-flight** + tail 订阅 + 会话注册表 + 断点续跑 fact | ~300 行 | 2–3 天 |
| P2 | CDC 分块 / S3 后端 / FUSE 挂载 / 合并冲突 / LLM 抽取 worker | 按需 | — |

### 8.1 关键改动文件（已对照当前代码；订正原 v1）

```text
zlf-core
  TemporalEvent / EVENT_SCHEMA_VERSION                        （新增；zlf-core 无依赖，zlf-storage 可用）

zlf-storage
  src/lifecycle.rs        MutationKind::EventAppended { event_sequence }   （MutationKind/MutationEvent 在 lifecycle.rs，非 mutation.rs）
                          （create_checkpoint / checkpoint + CAS；当前不存在）
  src/raw.rs              GRAPH_PREFIXES += event:v2: / event: / fact:v1:   （禁 put_raw/delete_raw 绕过；fact 走受控接口；§3.2 G2-2.1）
  src/outbox.rs           复用 outbox；event seq 用 event:v2:meta:next（独立；不复用 NEXT_SEQUENCE_KEY）
  src/event_log.rs        append_raw_events_with_facts / append_events_atomic（新；pub write_guard 内部；不暴露 db/WriteBatch/outbox_key；
                          不引用 zlf_prolog::Term；接收投影字节对）
  src/fact.rs             apply_fact_mutation_with_event（新受控 fact 写；同 WriteBatch 写 fact:v1:* + fact.assert/fact.retract；round-2 G2-2.1）
  src/bulk.rs             hex（pub(crate)；或下沉 zlf-core）
  src/lib.rs              公开 write_guard→封装 / 单写 API

zlf-prolog
  src/wam/storage/fact_store.rs         pub fact_storage_key + canonical_identity；
                                        is_reserved（原样）+ is_projected_fact（新）；
                                        （当前事实 key = fact:v1:{name_len}:{name}/{arity}:{identity}）
                                        （round-2 G2-2.1：不再用 put_raw/delete_raw；改调 zlf-storage 受控 apply_fact_mutation_with_event；
                                          同 WriteBatch 写 fact:v1:* + event:v2 fact.assert/fact.retract）
  src/wam/storage/fact_key.rs           term_to_fact_key 仅过滤 is_reserved（放行 is_projected_fact）
  src/wam/storage/fact_routing.rs       route_fact_write/route_retract 拦 is_reserved||is_projected_fact；
                                        禁 assert/retract event/5 + event_* + session_state/* + session_state_known/*
  src/wam/storage/storage_retract.rs    内部区间闭合用 batch.delete（不走用户态）；禁用户 retract session_state/* + session_state_known/*；不产 fact.retract(session_state)
  src/wam/providers/fact_store_provider.rs  facts_for 仅 is_reserved（放行 projected）；
                                        **FactStoreProvider 覆盖 facts_for_goal_bounded**（Gemini [2.1]）
  src/wam/metadata/predicate_catalog.rs / predicate_registry.rs
                                        注册 projected 谓词（PredicateKind::ProjectedFact）；不进 is_reserved
  src/wam/*                             event_facts(&TemporalEvent) -> Vec<Term>（zlf-prolog；不放 zlf-index）

zlf-index
  src/temporal_contract.rs              与旧 EventRecord/ValidityRecord 共存；（TemporalEvent 放 zlf-core，见上）
  src/temporal_event*.rs                旧 temporal:v1 独立 DB + {gen}（不动）；event:v2:* 键在 zlf-storage 主库
  （**不**在 zlf-index 放 append_events；zlf-index 不依赖 zlf-storage）

zlf-query
  src/lib.rs                            ZlfDatabase::append_events（AppendOutcome/AppendError；committed vs cache；§4.3）/
                                        read_events_after；rebuild_session_state（原子重建 session_state+session_state_known+state_open；§4.4）；
                                        refresh_registry；recover_invalidation；is_logical_fact_head 加 is_projected_fact
  src/table.rs / mutation.rs            invalidate_predicates / invalidate_facts / refresh_after_mutation（对齐）
  src/event_document_target.rs          BM25 投影（新）+ scope
  src/registry.rs                       populate_registry 注册 projected 谓词

zlf-cli
  src/{protocol,handler}.rs             log_append / log_read / log_tail
```

**Gemini [2.1] 性能补充**：当前 `FactStoreProvider` **不覆盖** `facts_for_goal_bounded`（默认 `facts_for_goal`→`facts_for` 全表扫 `fact:v1:{name}/{arity}:` 前缀）+ `external_answer_limit` 截断（`WamExecutor`，默认 `DEFAULT_EXTERNAL_ANSWER_LIMIT`/100k）。事件量大时 `event(Seq,...)`/`event_*(Seq,...)` 会全表扫 + 提前截断。方案：为 event/session 谓词做**首参数索引**（`Seq`/`Scope` 前缀，绑定即 O(1)），或专用 `EventFactProvider` 覆盖 `facts_for_goal_bounded` 直接走 `event:v2:log:{seq}` / `event:v2:scope:...`；未绑定时才受 `limit` 约束。**订正**：当前 `first_arg_hash` 实际**不存在**（Gemini 所述 `fact_key.rs::first_arg_hash` 不符；`StorageFactProvider` 对 graph 有 bound-goal 优化，`FactStoreProvider` 无）。

### 8.2 验收要点

1. seq 连续且 reopen 后从下一个续写；并发写序号唯一（复用 `tests/lifecycle.rs` 模式）；`event:v2:meta:next` 原子。
2. 事件 fact 可被 Prolog 查询并与 `node/edge` join；`event_next/3` 按 **seq** 序回放；`event_causation/3` + `:-table caused_by/2.` 正确且**写后 invalidation 不读到陈旧闭包**。
3. `retract(event(...))` 与 `assertz(event(...))` 被拒；`event/5` + `event_*` + `session_state/*` + `session_state_known/*` 不可用户 assert/retract；`event_invalidated` 后 as-of 返回历史值；重建走 `rebuild_session_state`。
4. **乱序 event-time**：`A[20,null)` 补录 `B@10` → `B[10,20),A[20,null)`；不产生 `From>To`；`session_state_known/8` 双时态：event-time 切分 + `recorded_micros` 事务轴；保留历史 event-time 有效性；仅切分历史不关闭 current tip；`state_known_at/5`；同 batch 多条同 `(scope,key)` 正确。
5. `fork` 后两分支互不干扰；`checkout` 还原字节与 mode；`diff` 正确；**fork/branch 事件可重放**；**tree 仅 CAS + log 可重建 projection**；**no-op elision**。
6. **CAS 崩溃注入**：临时文件 + `fsync` + 原子 `rename`；partial final 不被当作完整；**in-flight 对象不被 GC sweep**；孤儿对象被 GC；CAS 读回校验失败可检测；`tmp/` 清理。
7. **checkout 路径安全**：拒 `..`/绝对路径；跳过 `.zlf/`/`.git/`/`<db>`/白名单；symlink 不逃逸。
8. **备份**：RocksDB checkpoint + `<db>/objects` + 独立库 + restore；hash 校验；snapshot 引用完整。
9. **fact 迁移 + routing**：`put_fact`/`put_raw`(fact) 迁移为可重放事件；此后每个 supported fact mutation 产出事件；`put_raw` 禁 `fact:v1:`/`event:v2:`；replay 保留 facts。
10. BM25 文档可经 `event_document/3` 跳回事件；**scope 过滤先于 Top-K**；`EventAppended` 正确结构。
11. 写路径不触发 `catch_up_indexes()`；append-only `event:v2:log` 不 compact；单事件 append 实测低于 1 ms（需确认）。
12. `cargo fmt --all` / `scripts/check-rust-size.py` / `cargo clippy --workspace --all-targets -- -D warnings -W clippy::too_many_lines` / `cargo test --workspace` 全绿（**build 修复见 §10**）。

## 9. 风险与待决策（PR 重点评审 6 项 + Review 处置）

1. **是否引入 FUSE**：不引入则写入必须靠 harness 显式上报，快照只能主动 commit；引入则能捕获 shell / 依赖安装等旁路写入，但工作量显著增加。**采纳 Gemini #1 + PR：P0 不引入 FUSE，先显式 API + `commit_snapshot` + 忽略规则（`target/`/`node_modules/`/`.zlf/`）+ no-op elision。**（macOS macFUSE/容器 `/dev/fuse` 部署门槛、写放大；FUSE 留 P2。）
2. **RocksDB 主库 vs 独立日志 DB**：本方案把 `event:v2:*` 放主库以复用单 `WriteBatch` 原子性。**采纳 Gemini #2 + PR：放主 RocksDB；不拆两库。**若需隔离 compaction/TTL，**同实例拆 Column Family（CF）**，保留跨 CF `WriteBatch` 原子。注意：现有 `temporal:v1` / BM25 / vector 已是**独立 DB/目录**，与 `event:v2:*`（主库）区分；需 backup 覆盖或声明可重建。
3. **快照 commit 频率**：每次 tool call 一个 commit 会产生大量小 snapshot。**采纳 Gemini #3**：**写操作 tool call 结束后自动 commit + 空变更 no-op elision**；只读 tool call/纯对话只写 `TemporalEvent`；v1 单写者，可调。原 v1「每次 tool call 一 commit」细化为此。
4. **GC 时机**：v1 可只增不删；**CR#6 + Gemini #4：P0 必须在接口与写入协议预留 in-flight 保护**（§5.4）；`gc()` 先 dry-run；GC 与 commit/backup 互斥；roots + mtime 安全窗口。
5. **记忆抽取是否上 LLM**：**采纳 Gemini #5 + PR**：第一版**不把 LLM 放进同步写路径**；确定性规则投影 + 异步独立 worker 消费 event log 游标；LLM 抽取/冲突解决作为独立 consumer，用 `causation=Some(source_seq)` + `append_events` 写回 `fact.assert`/`event_invalidated`/`memory_*`，纳入因果链与可重放日志。
6. **Scope 隔离何时进入 BM25 / 向量索引**：**采纳 Gemini #6**：**从 P1 提前至 P1-1**（与 `EventDocumentTarget` 同步）；scope 进 Tantivy schema + 向量 metadata；先 scope 过滤再 Top-K；否则跨 session 召回丢失。

## 10. Build / Clippy 修复

PR#1 CI（`cargo clippy --workspace --all-targets -- -D warnings -W clippy::too_many_lines`，rust 1.100.0）在 `Clippy` 步骤失败：

```text
error: using `chunks_exact` with a constant chunk size
  --> crates/zlf-index/examples/vector_frozen/support.rs:37:17   row.chunks_exact(4)
  --> crates/zlf-index/examples/vector_frozen/support.rs:52:10   .chunks_exact(2)
  --> crates/zlf-index/examples/vector_frozen/support.rs:61:10   .chunks_exact(4)
= note: `-D clippy::chunks-exact-to-as-chunks` implied by `-D warnings`
```

**修复（已落地）**：改用 `slice::as_chunks::<N>().0.iter()`：
- `read_f32_batch`：`row.as_chunks::<4>().0.iter().map(|v| f32::from_le_bytes(*v))`；外层 `.chunks_exact(dimension*4)`（非常量）保留；
- `read_u16`：`.as_chunks::<2>().0.iter().map(|v| u16::from_le_bytes(*v))`；
- `read_u32`：`.as_chunks::<4>().0.iter().map(|v| u32::from_le_bytes(*v))`；
（`as_chunks` 稳定于 Rust 1.88；CI stable 1.100.0；本地 1.91.1 + **1.100.0** 均验证 `cargo +1.100.0 clippy --workspace --all-targets -- -D warnings -W clippy::too_many_lines` 全绿。）
- **进一步简化（round-2 nit）**：`.as_chunks::<N>().0.iter().copied().map(uN::from_le_bytes).collect()`（省闭包解引用；f32/u16/u32 同理）。

**第二处 Clippy（`clippy::filter_next`，rust 1.100.0；commit `e1a7937`；round-2 nit 补记）**：
```text
error: called `filter(..).next_back()` on an `DoubleEndedIterator`
  --> crates/zlf-codeindex/src/graph/occurrence.rs:171:5
= help: use `.rfind(..)` instead
```
**修复（已落地）**：`clean_identifier` `raw.trim().split(['.', ':']).filter(|s| !s.is_empty()).next_back()` → `raw.trim().split(['.', ':']).rfind(|s| !s.is_empty())`（`Split` 为 `DoubleEndedIterator`，行为等价）。**已用 `cargo +1.100.0 clippy --workspace ... -D warnings` 全 workspace 验证全绿。**

**另**：`cargo::unused_dependencies` warn（非 `-D` 失败）：`zlf-core` 未用 `bincode`、`zlf-embed` 未用 `anyhow`；可另行清理，不阻断。

## 附录 A. Review 处置（CodeRabbit PR#1 + Gemini PR#1）

> 结论：v1 的核心架构方向（单一真相 + 可重放 + 单 `WriteBatch` + reserved + 复用 temporal/fact/tabling）成立；
> 但 v1 多处**与当前代码不符**或**单一真相/乱序/CAS/GC/备份闭环不严**。v2 逐条修正（CR#n = CodeRabbit 第 n 条；G = Gemini）。

### CodeRabbit（7 actionable）

| # | 标题 | v1 问题 | v2 处置 | 落点 |
|---|---|---|---|---|
| CR#1 | Route fact mutations through the event log | `put_fact`→`put_raw`、`delete_fact`→`delete_raw` 不进 log；无迁移；普通 fact 不可重建 | 迁移 migration.* 事件 + 每个 supported fact mutation 产出 `fact.assert`/`fact.retract`/`graph.mutate`；`put_raw` 禁 `fact:v1:`/`event:v2:`；`event:v2:log` 不 compact；明确重建边界 | §3.1 §3.2 |
| CR#2 | Protect `event/5` explicitly | `event_*` 前缀不匹配 `event`；event 主记录可被 assert/retract | `(name=="event"&&arity==5)` 显式；拦 assert + retract；`event:v2:` raw 保护；`session_state_known` | §4.4 |
| CR#3 | Handle events that arrive out of event-time order | 盲目 `To=t` → `From>To`、错误 as-of | event-time 插入/切分；不关闭已后有效值；不产生 `From>To`；`state_open` 反查；`session_state_known` 走 `recorded_micros`；order-insensitive 重建兜底 | §4.6 |
| CR#4 | Publish CAS objects only after bytes complete | 直接写 final path，崩溃留半截被幂等跳过 | 同分区 tmp + `fsync` + 原子 `rename`；存在即先 hash 校验；元数据在完整发布后 | §5.2 §5.4 |
| CR#5 | Record enough information to rebuild snapshot trees and heads | tree 只在 RocksDB；fork 不写事件；log 只存 tree_hash | tree 作 CAS 对象；`tree:` 派生；`snapshot.fork`/`branch.update` 事件；snapshot 字段补全；零字节拷贝保留 | §3.1 §5.1 §5.2 §5.3 |
| CR#6 | Protect in-flight CAS objects from GC | 对象已写、WriteBatch 未发布时被 sweep | GC 与 commit 互斥/`write_guard`；in-flight 集合/epoch；mtime 安全窗口；不删已发布引用；v1 预留不做 | §5.4 §9.4 |
| CR#7 | Include CAS objects in the backup procedure | `checkpoint` 只 RocksDB、漏 `<db>/objects`；且 `checkpoint` 实为未实现 | 新增 `Storage::create_checkpoint` + `ZlfDatabase::checkpoint`；RocksDB + `objects/` + 独立库；hardlink/copy；一致性 + restore + 校验 | §7.1 §9.2 |

### Gemini —— blocking / architecture（[1.1]–[1.4]）

| # | 标题 | v1 问题 | v2 处置 |
|---|---|---|---|
| G[1.1] | `is_reserved` → 静默空集 + 模式不全 | 把 event/5/event_* 塞 `is_reserved` 会让 `FactStoreProvider::facts_for` 返回空；`event_` 不匹配 `event`；retract 拦截点不全；session_state 系统投影 | **拆 `is_reserved` + `is_projected_fact`**；读只拦 is_reserved；写/删拦两者；显式 event/5；`session_state/*`+`session_state_known/*`；内部 `batch.delete`；注册 `PredicateKind::ProjectedFact`。**订正**：Gemini 所述现有 `is_reserved` 仅 graph/builtin（正确），但其 `fact:v1:session_state:6:{arg1}:{hash}` 描述**不符**真实 key 布局 |
| G[1.2] | crate 循环依赖 + 可见性 + 缓存失效 | 把 append_events/event_facts/fact_storage_key 放 zlf-index；`zlf-index↔zlf-prolog`；碰 pub(crate)；table 不失效 | **订正 crate 图**（`zlf-core→zlf-storage→zlf-prolog→zlf-query`；`zlf-prolog→zlf-index`；`zlf-index` ↛ `zlf-storage`）；zlf-storage 公开 `append_raw_events_with_facts`；projection 在 zlf-prolog；`TemporalEvent`→zlf-core；`pub(crate)`→封装；`refresh_registry`+`invalidate_predicates`+`invalidate_facts`。**订正**：`execute_mutations`→`mutation.rs`/`table.rs`；`MutationKind`→`lifecycle.rs`；`allocate_sequence`→`latest_mutation_sequence()+1` |
| G[1.3] | `event_next` Prev + `session_state` 闭合反查键 + 乱序 | 无法得 Prev；不知 `(OldVal,OldSeq,OldFrom)` 无法算 old key；`t<OldFrom` → `From>To` | `event:v2:scope_tail` + `event:v2:state_open` O(1)；同 batch HashMap；乱序插入/切分；**订正**真实 key `fact:v1:{name_len}:{name}/{arity}:{identity}`；`canonical_identity`；顺带与 CR#3 一致 |
| G[1.4] | 单一真相重建闭环 3 断层 | tree 不进 CAS；fork 不写事件；put_fact/put_node/put_edge 不进 log | CAS tree；fork/branch 事件；fact/graph routing；明确重建边界；**订正**：`put_raw` 当前不禁 `fact:v1:`；`zlf-index` 独立 DB |

### Gemini —— non-blocking / 改进（[2.1]–[2.4]）

| # | 标题 | v2 处置 |
|---|---|---|
| G[2.1] | `FactStoreProvider` 全表扫 + `external_answer_limit` | 覆盖 `facts_for_goal_bounded` 或专用 `EventFactProvider`；event `Seq`/`Scope` 首参数索引。**订正** `first_arg_hash` 不存在 |
| G[2.2] | CAS 原子 tmp+fsync+rename + GC in-flight | §5.2 + §5.4；与 CR#4/CR#6 合并；序列化 GC 或 in-flight/epoch + mtime |
| G[2.3] | checkout 路径逃逸 + 保留目录 + symlink | `TreeEntry.path` 规范化相对；拒 `..`/绝对；跳过 `.zlf/`.`git/`/`<db>`/白名单；symlink 不跟随/`FileMode::Symlink` |
| G[2.4] | `checkpoint` 纳入 `<db>/objects` | §7.1；hardlink/copy；`rocksdb::Checkpoint`。**订正**：本仓库当前**无** `Storage::create_checkpoint`（Gemini 所述不符） |

### Gemini —— nits

| # | 内容 | v2 处置 |
|---|---|---|
| N1 | `event:v2:time` `{gen}` 阻断单次 range scan | drop `{gen}`：`event:v2:time:{ordered_micros}:{seq}`；`tx_gen` 存主记录/尾部。**订正**现有 `temporal:v1` 确有 `{gen}` 但独立 DB |
| N2 | `MutationEvent::EventAppended` vs `MutationKind::EventAppended` + 结构 | `MutationEvent { schema_version, sequence, entity, source_version, kind, occurred_at }` + `kind: MutationKind::EventAppended { event_sequence }`；`MutationKind`→`lifecycle.rs`。**订正**原 v1 §4.3/§4.6/§6.1 混用 |

### Reviewer 之间的冲突处置

1. **`session_state` 可否 retract**：CR round-1「保留 session_state retract」+ 原设计 vs G[1.1]/G[1.2]「系统投影禁 assert+retract」+ round-2 CR#1「允许 retract 必须原子重建 + 修 `state_open`」+ v2 内部「拦 is_projected_fact 禁 retract」自相矛盾。**统一**：`session_state/6`+`session_state_known/8` 禁用户 assert+禁用户 retract；内部 `batch.delete`；**显式 `ZlfDatabase::rebuild_session_state(scope,key)` 原子重建**（不写 `fact.retract`，修 `state_open`，重建前不暴露）；event 家族全禁；round-1 的「session_state 允许 retract」**放弃**。
2. **`is_reserved` vs `is_projected_fact`**：原 v1 §4.4「event_* reserved + 进 is_reserved」vs G[1.1]「不可塞 is_reserved 否则读空」。**采 G[1.1]**，并在 CR#2 基础上显式 event/5。**订正**原 v1 §4.4/§8.1。
3. **event-time 乱序**：CR#3「插入 event-time 位置不关闭后续」vs G[1.3]「要求 monotonic 或插入/切分」。**采 CR#3 + G 插入/切分**，不拒绝；`session_state_known` 用 `recorded_micros`。
4. **谓词命名**：原 v1 `event_caused_by`(§4.3) vs `event_causation`(§4.4/§4.5/§6.1) vs G `event_caused_by`。**统一 `event_causation/3`**。
5. **snapshot 频率**：原 v1「每 tool call 一 commit」vs G#3 no-op elision。**采 G#3**。
6. **scope 进索引时机**：原 v1 P1 vs G#6 P1-1。**采 P1-1**。
7. **FUSE**：两者均同意 P0 不引入。**采**。
8. **日志 DB**：两者均同意主库 + CF，不拆两库。**采**。

### 附录 A.2 round-2 Review 处置（commit `b782297`→`e1a7937` 后 CodeRabbit + Gemini 再审）

**Gemini round-2 复核**：确认 round-1 的 [1.1]–[1.4]/[2.1]–[2.4]/N1/N2 全部在 v2 闭环；对照源码验证 `is_reserved`、fact key、crate 图、`MutationKind`、`checkpoint` 等订正；**新提**下列项，v2.x 已采纳。

#### round-2 CodeRabbit（5）

| # | 标题 | v2 问题 | 处置 |
|---|---|---|---|
| CR2-1 | Rebuild projection when user retract allowed | session_state retract 与原子重建/`state_open` 不一致 | **统一禁用户 retract + `rebuild_session_state` 原子重建**（§4.4）；保留 session_state_known 禁 retract |
| CR2-2 | Exclude writes throughout migration and cutover | 迁移期间并发写丢失 | `write_guard` 临界区 + quiesce fact/graph 写 + 双条件恢复（§3.2） |
| CR2-3 | Preserve event-time intervals in transaction-time history | session_state_known 缺 event-time 维度 | **bitemporal `session_state_known/8`** + `state_known_at/5`（§4.4/§4.6） |
| CR2-4 | Require durable directory entries before committing metadata | parent-dir fsync best-effort | **必选 fsync 目标目录 + 每个新建父目录，失败不提交元数据**（§5.2a） |
| CR2-5 | Do not report append as uncommitted after cache failure | cache 失败折叠成 Err→重复 append | **committed vs cache 分离 / `AppendError::CacheInvalidationFailed` + `sequences` + `needs_refresh` 自愈 + 幂等 retry**（§4.3） |

#### round-2 Gemini

| # | 标题 | 处置 |
|---|---|---|
| G2-1.1 | session_state_known/6 缺 event-time 维度 | **scheme A `session_state_known/8` bitemporal** + `state_known_at/5`；scheme B 备选（§4.6d） |
| G2-1.2 | user retract(session_state) 悬空 + `state_open` 失步 + `fact.retract` 污染 | **统一禁用户 retract；`rebuild_session_state`；不写 `fact.retract`；修 `state_open`；重建前不暴露**（§4.4）；并解 round-2 CR + v2 自相矛盾 |
| G2-1.3 | append_events 提交后 cache 失败误判未提交→重复 | 同 CR2-5；`needs_refresh` / `AppendError::CacheInvalidationFailed{committed_sequences}` / 并入事务 / dirty generation（§4.3） |
| G2-1.4 | migration 并发窗口 + CAS parent fsync | 同 CR2-2 + CR2-4（§3.2 + §5.2a） |
| G2-2.1 | `fact:v1:` 拦截与 `StorageFactStore::put_fact`/`delete_fact` 用 `put_raw`/`delete_raw` 冲突 | **`StorageFactStore` 改调 `Storage::apply_fact_mutation_with_event`/`append_raw_events_with_facts`；`zlf-storage` 内组 `WriteBatch` 同时写 `fact:v1:*`+event；封死 raw 旁路**（§3.2 + §8.1 + 附录 B） |
| nit | `.copied().map(uN::from_le_bytes)` | §10；代码已简化 |
| nit | §10 补 `filter_next`（`e1a7937`） | §10 |

#### round-2 冲突处置补充

- **`session_state_known` arity**：round-1 的 `session_state_known/6`（仅 recorded 区间）被 round-2 CR#3 + G2-1.1 证明不足 → **升 `session_state_known/8` bitemporal**；保留 `recorded_micros` 轴；`is_projected_fact` 按 name 匹配不受影响；迁移/重建边界 `fact:v1:session_state_known*`。
- **`session_state` retract**：放弃 round-1 的「允许 retract」；**两家 round-2 + 自洽统一禁用户 retract**。

## 附录 B. 与当前代码的准确性修正（已对照源码）

1. **fact key 布局**：`fact:v1:{name_len}:{name}/{arity}:{identity}`；`identity=FNV-1a(bincode(full Term))`；**无 `arg1_hash`**；`storage_key` private；`canonical_identity`；`fact_storage_key` 待抽出。非 `fact:v1:name:arity:{arg1_hash}:{term_hash}`。
2. **`is_reserved` 语义**：`fact_store.rs::is_reserved` = 非 FactStore 承载 + canonical + builtin/index/graph；读时 `FactStoreProvider::facts_for`/`term_to_fact_key` 过滤；写时 `route_fact_write`/`route_retract`/`validate_fact` 过滤。**不是**「用户不可写」→ 新增 `is_projected_fact`。
3. **crate 依赖**：`zlf-core→zlf-storage→zlf-prolog→zlf-query`；`zlf-prolog→zlf-index`；`zlf-index` ↛ `zlf-storage`；`zlf-storage`→`zlf-core`。`Term`=`zlf_prolog::parser::Term`。`zlf-index` 已有 `temporal_event.rs`/`temporal_event_support.rs` + `temporal_contract.rs`，但**旧 `temporal:v1` 用独立 RocksDB**。
4. **`MutationKind`/`MutationEvent`**：`zlf-storage::lifecycle.rs`（非 `mutation.rs`）；`MutationEvent{schema_version,sequence,entity,source_version,kind,occurred_at}`；`MutationKind::{Upsert,Delete,RebuildRequired,ConfigurationChanged}`；`append_event_at`；`MUTATION_EVENT_SCHEMA_VERSION=1`；outbox `NEXT_SEQUENCE_KEY`。
5. **可见性**：`write_guard`/`db`/`NEXT_SEQUENCE_KEY`/`outbox_key` `pub(crate)`；**无 `allocate_sequence`**；`next_mutation_sequence` private。`put_raw`/`delete_raw` 公开 + `validate_raw_key` `GRAPH_PREFIXES`（node/edge/ver/idx/meta:predicate/entity-state/outbox/bulk-session；**当前不含 fact/event**；v2 增 `fact:v1:`/`event:`/`event:v2:`）。**round-2 G2-2.1**：`StorageFactStore::put_fact`/`delete_fact` 当前用 `put_raw`/`delete_raw`；加 `fact:v1:` 拦截后须改走 `zlf-storage` 受控 `apply_fact_mutation_with_event`，不能再 `put_raw("fact:v1:...")`。
6. **`temporal:v1`**：`{gen}` + `encode_ordered_micros`；`time_key`=`prefix+len(gen)+gen+ordered_micros+id`；`EventTimeStore::open` 独立 DB；`EventRecord`/`ValidityRecord`；4 谓词 `temporal_on/2`,`temporal_between/3`,`valid_at/2`,`valid_overlaps/3`。
7. **`hex`**：`zlf-storage::bulk::hex`（`pub(crate)`）；**无 `temporal_manifest_store.rs`**。
8. **`is_logical_fact_head`**（zlf-query D9）：`!is_reserved && is_ground` + arity≥3；需加 `!is_projected_fact`。
9. **tabling**：`PredicateRegistry`（`PredicateKind`…需 `ProjectedFact`）；`RocksTableBackend`；`table_manager.invalidate_predicates`/`invalidate_facts`/`invalidate_facts_inserted`；`refresh_registry`；`populate_registry`（`StorageFactStore::predicate_keys()`）。实际入口 `refresh_after_mutation`/`finish_property_mutation`/`invalidate_fact`，非 `execute_mutations@lib.rs`。
10. **`FactStoreProvider`** vs **`StorageFactProvider`**：fact:v1 走 `FactStoreProvider`（无 `facts_for_goal_bounded` 覆盖）；graph 走 `StorageFactProvider`（`storage_goal.rs::facts_for_bound_goal`）；`external_answer_limit`=`DEFAULT_EXTERNAL_ANSWER_LIMIT`/100k。**`FactStore` arity≥3**。
11. **checkpoint**：无 `ZlfDatabase::checkpoint`/`Storage::create_checkpoint`；`rocksdb` 0.24 自带 `rocksdb::checkpoint::Checkpoint`；另有独立 `temporal` DB + BM25/vector 目录 + `<db>/objects` CAS。
12. **`session_state`**：原 v1 提案，非现有；`session_state/6` 半开 `[From,To)`；`null`；**`session_state_known/8` bitemporal**（event-time `ValidFrom/ValidTo` × recorded `RecordedFrom/RecordedTo`）；与现有 `ValidityRecord`（`valid_from/to` + `source_version`，per-gen，可删）区分；禁用户 assert/retract；`rebuild_session_state`。
13. **`event_causation/3`** vs 原 v1 `event_caused_by`；`event_caused_by` 不存在。
14. **`EventAppended`**：`MutationKind::EventAppended{event_sequence}`（非 `MutationEvent::EventAppended`，非 `sequence` 字段名）。
15. **`event/5` arity=5**；所有 event 谓词 arity≥3 满足 FactStore P/3+；`session_state/6` arity=6、`session_state_known/8` arity=8。

## 11. 参考

- 本仓库：`crates/zlf-index/src/temporal_*`、`crates/zlf-storage/src/{outbox,mutation,lifecycle,raw,bulk}.rs`、`crates/zlf-prolog/src/wam/storage/*`、`crates/zlf-prolog/src/wam/{metadata,providers,tabling}/*`、`crates/zlf-query/src/{lib,mutation,table,registry}.rs`、`docs/track/2026-10-23-01-bulk-graph-import/delivery-record-v1.md`、`docs/track/2026-10-20-01-single-machine-graph-perf/research/benchmark-summary-2026-10-30.md`、`AGENTS.md`。
- 外部对照：LayerFS（CAS + CDC + COW、每 tool call 一 commit、`Conflict`/`.lww`）、jj operation log（append-only 操作 DAG + view 快照）、Datomic（`as-of`/`since`/`history`/Log API）、XTDB v2（双时态 + temporal index）、Zep/Graphiti（arXiv:2501.13956，episode 为 non-lossy ground truth、四时间戳、失效而非删除）。
- Review 来源：PR#1 CodeRabbit review + 7 inline；PR#1 Gemini review（commit `6132444`）+ blocking/改进/nit。
