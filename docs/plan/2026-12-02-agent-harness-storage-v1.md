---
status: proposed
scope_type: standalone
created: 2026-12-02
version: 1
decision: "RocksDB 仅作元数据/索引引擎；文件字节放独立 CAS 对象层；事件日志为唯一真相，fact / BM25 文档 / 快照树 / session_state 均为可重建投影。"
---

# Agent Harness 存储底座改造方案 v1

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

- **单一真相**：事件日志是 system of record；其它一切都是投影，可 drop 后从日志重建。
- **原子提交点**：对象先写（内容寻址、幂等），元数据在一个 RocksDB `WriteBatch` 里原子写；崩溃只留孤儿对象，由 GC 处理，不需要两阶段提交。
- **不在日志写路径上做重活**：禁止在 `append_events` 中调用 `catch_up_indexes()`。
- **不可变事件**：`event_*` 谓词 reserved 且禁止 retract；矛盾用失效事件表达，不删旧事件。

## 2. 现状盘点

### 2.1 已具备

| 能力 | 位置 | 状态 |
|---|---|---|
| 单调 sequence + 有序 outbox | `zlf-storage/src/outbox.rs`、`mutation.rs` | 已实现，但 outbox 是**可删除的索引追赶队列**（`compact_outbox_through` 物理删除），不是审计日志 |
| 原子 WriteBatch 写 | `mutation.rs::commit_*` | 已实现 |
| watermark / durable job / 重试 / stale 检测 | `zlf-query/src/coordinator.rs` | 已实现 |
| 内容寻址、幂等 fact | `zlf-prolog/src/wam/storage/fact_store.rs` | 已实现；但 `put_fact` 走 `put_raw`，**不进 outbox** |
| 双时态时序索引（event time + valid time） | `zlf-index/src/temporal_*` | 已交付并通过 23 个聚焦测试；**缺 transaction time**，且是「当前属性投影」，更新删旧记录 |
| BM25 / 向量 / 混合检索 | `zlf-index/src/bm25*.rs`、`vector_*.rs`、`retrieval.rs` | 已实现；默认不活跃，需 profile + `embedding.enabled` |
| 图查询 / 规则 / tabling / proof | `zlf-prolog/src/wam/*` | 已实现 |
| 编译规则持久化 | `StorageRuleStore` | 已实现 |

### 2.2 关键缺口（驱动本方案）

1. `MutationEvent` 只有 `changed_fields` 字段名，无 payload / actor / causation，无法重建历史。
2. 事件读取 API 未暴露（29 个 CLI command / 3 个 HTTP 路由都没有）。
3. temporal 索引从当前 properties 投影，更新时 `remove_records(previous)`，删除实体时全删——非 append-only。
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
   │
   ├── 投影   FactStore          event/5 等谓词            结构化查询 + 规则 + join
   ├── 投影   session_state/6    区间版本状态              工作记忆 + as-of
   ├── 投影   BM25 / Vector      event_document/3 交叉引用  全文 / 语义检索
   └── 投影   快照树              tree:{hash}               文件版本 + fork

字节层   CAS                    <db>/objects/{hash}       不可变、内容寻址、永不覆盖

物化层   Workspace              checkout(snapshot)        真实工作目录（可选 FUSE 捕获写入）
```

**写入顺序**：先把字节写入 CAS（write-if-absent）→ 再一个 RocksDB `WriteBatch` 写日志 + fact + 时间/scope/因果索引 + 快照元数据 + outbox + 水位。

## 4. 第一部分：Session 日志与事件存储

### 4.1 规范事件记录

新增到 `crates/zlf-index/src/temporal_contract.rs`，与旧 `EventRecord` / `ValidityRecord` 共存（旧 v1 键族和 4 个谓词不动）：

```rust
pub const EVENT_SCHEMA_VERSION: u32 = 2;

pub struct TemporalEvent {
    pub sequence: u64,              // 全局单调，日志游标
    pub scope: String,              // session id；"" 表示全局事件
    pub kind: String,               // "tool.call" / "fs.write" / "message" / "snapshot.commit"
    pub at_micros: i64,             // 事件发生时间（event time）
    pub recorded_micros: i64,       // 系统记录时间（transaction time）
    pub entity: Option<EntityRef>,  // 主体：节点 / 边 / 文件
    pub payload: Value,             // zlf_core::Value，任意结构化内容
    pub causation: Option<u64>,     // 父事件 seq（因果链）
    pub content_ref: Option<String>,// blob_hash / tree_hash（文件相关事件）
}
```

**通用性**：不含 `session_id` / `blob_hash` 等专用字段。`scope` 只是任意事件的归属键；业务语义全在 `kind` + `payload`。例如：

| 场景 | kind | scope | entity | payload |
|---|---|---|---|---|
| 工具调用 | `tool.call` | session id | 无 | `{name, args, result_ref}` |
| 文件写入 | `fs.write` | session id | `node:src/main.rs` | `{old_hash, new_hash, diff_ref}` |
| 快照提交 | `snapshot.commit` | session id | 无 | `{message, parent}` |
| 业务事件 | `order.created` | `""` | 无 | `{order_id, amount}` |

### 4.2 RocksDB 键族（主 `<db>/storage`）

```text
event:v2:log:{be_u64(seq)}                   -> bincode(TemporalEvent)   规范记录（唯一副本）
event:v2:time:{gen}:{ordered_micros}:{seq}   -> be_u64(seq)              时间二级索引
event:v2:scope:{hex(scope)}:{be_u64(seq)}    -> be_u64(seq)              session 索引
event:v2:cause:{be_u64(parent)}:{be_u64(child)} -> []                   因果边索引
event:v2:meta:next                           -> be_u64(next_seq)        水位
```

- 二级索引只存 8 字节 seq，点查日志键取完整记录，避免 payload 重复。
- `ordered_micros` 复用现有 `encode_ordered_micros()`（符号位翻转保序）。
- `hex()` 复用 `temporal_manifest_store.rs` 的写法。
- 大端 u64 保证字典序 = 数字序。
- `event:` 前缀加入 `raw.rs::GRAPH_PREFIXES` 保护名单，禁止 `put_raw` 绕过。

### 4.3 写入路径

```rust
ZlfDatabase::append_events(&[TemporalEvent]) -> Result<Vec<u64>>
  let _guard = storage.write_guard()?           // 复用现有全局单写锁
  let next = storage.event_next_sequence()?     // 不存在则从 1
  let mut batch = WriteBatch::default()
  for mut ev in events {
      ev.sequence = next; next += 1
      batch.put(log_key(ev.sequence), bincode(ev))
      batch.put(time_key(...),       seq_bytes)
      batch.put(scope_key(...),      seq_bytes)
      if let Some(p) = ev.causation { batch.put(cause_key(p, ev.sequence), []) }
      for term in event_facts(&ev)? {            // 见 4.4
          batch.put(fact_storage_key(&term)?, bincode(term))
      }
      if let Some(cr) = &ev.content_ref {
          batch.put(snapshot_ref_key(ev.sequence, cr), [])
      }
  }
  batch.put(EVENT_META_NEXT, &next.to_be_bytes())
  batch.put(outbox_key(n), MutationEvent::EventAppended)  // 供文档投影消费
  storage.db.write(batch)                          // 一次原子提交
  // 不调用 catch_up_indexes()
```

需要的小重构：把 `fact_store.rs` 中「Term → `fact:v1:` 键」的 FNV-1a + bincode 逻辑抽成纯函数 `fact_storage_key(&Term)`，才能塞进同一个 `WriteBatch`（现在是 `put_fact` 内部内联的 `get_raw` + `put_raw`）。

### 4.4 投影成 fact（全部 arity ≥ 3，ground）

| 谓词 | 含义 | 备注 |
|---|---|---|
| `event(Seq, Scope, Kind, At, Recorded)` | 事件主记录 | 5 元；双时间轴 |
| `event_next(Prev, Seq, Scope)` | 相邻事件 | **有序回放靠它**，弥补 FactStore 无 clause-order semantics |
| `event_entity(Seq, Entity, Role)` | 主体 | `Role = subject / object` |
| `event_payload(Seq, Key, Value)` | 结构化属性 | 精确查询 |
| `event_causation(Parent, Child, Kind)` | 因果边 | 可 tabling 递归闭包 |
| `event_document(Seq, DocId, Field)` | BM25 交叉引用 | 从检索结果跳回事件 |
| `event_invalidated(OldSeq, At, Reason)` | 失效（不删除） | as-of 审计，对齐 Graphiti「失效而非删除」 |
| `session_state(Scope, Key, Value, Seq, From, To)` | 区间版本状态 | 投影，可 retract；`To = null` 表示仍有效 |

**保护规则**：

- `event_*` 注册为 reserved（`predicate_catalog.rs` + `fact_store.rs::is_reserved`），用户 `assert(event(...))` 被拒；内部写入通过纯函数直接生成键。
- `storage_retract.rs` 禁止 retract `event_*`，但允许 retract `session_state/*`（可重建投影）。
- `Value → Term` 规范化可复用/反向参考 `profile_store.rs::term_json()`（Term → Value）。

### 4.5 查询示例

```prolog
% 按 session 有序回放（event_next 链）
?- event(1, S, _, _, _), event_next(1, N, S), event(N, S, K, _, _).

% 精确属性 + 普通图事实 join
?- event_entity(Q, E, subject), node(E), label(E, person),
   event_payload(Q, "new_hash", H).

% 因果闭包
:- table caused_by/2.
caused_by(A, B) :- event_causation(A, B, _).
caused_by(A, B) :- event_causation(A, C, _), caused_by(C, B).

% as-of 状态（事件时间轴）
state_at(S, K, V, T) :-
    session_state(S, K, V, _, F, To), F =< T, (To == null ; T < To).

% 全文检索跳回事件
?- bm25("connection timeout", D, Score),
   event_document(Q, D, _), event(Q, S, _, _, _).
```

`session_state` 更新语义：新事件设置某 Key 时，retract 旧的 open 记录、写入 `To = 当前时间` 的闭合版本、再插入新的 open 记录。需要「系统当时知道什么」时，另加 `session_state_known/6` 走 `recorded_micros` 轴。

### 4.6 payload → BM25 文档（异步投影）

```text
文档 ID:   IndexDocumentId::new(EntityRef::Node("event:{seq}"), field, ordinal)
文本来源:  payload 文本字段 → HashMap<String, Value> → 按字段分块
写入:      EventDocumentTarget (impl IndexTarget)
           消费 MutationKind::EventAppended
           复用 reconcile_manifest / Bm25Index::apply
交叉引用:  event_document(Seq, DocId, Field)
```

`zlf-storage/src/lifecycle.rs` 的 `MutationKind` 增加 `EventAppended { sequence }`。向量检索放 v2：它把 append 变成异步重活，zlf 已有独立 embedding worker，接进去可行但不宜在第一版。

## 5. 第二部分：带快照的对象存储

### 5.1 RocksDB 元数据键族

```text
snapshot:{id}              -> { parent, seq, root_tree, created_at, actor, message }
tree:{tree_hash}           -> bincode(Vec<TreeEntry>)  // path, blob_hash, mode, size
blob:{blob_hash}           -> { size, chunk_ids }      // v2 才有 chunk_ids
snapshot:head:{branch}     -> snapshot_id
snapshot:meta:next         -> u64
```

### 5.2 CAS 字节层

```text
<db>/objects/{hash[0..2]}/{hash[2..4]}/{hash}    // v1：整文件 blob
<db>/chunks/{hash[0..2]}/{hash[2..4]}/{hash}     // v2：CDC 分块
```

- 写入：write-if-absent（已存在则跳过，幂等）。
- 读取：按 hash 读回，可选校验哈希（成本很低）。
- v1 整文件 blob：快照可用、完全相同文件自动去重、实现简单。
- v2 CDC 分块：大文件小改只存新块（LayerFS 的 CAS+CDC+COW 在 157 快照上比 Btrfs+zstd 小 19.9×）。

### 5.3 四个核心操作

| 操作 | 步骤 |
|---|---|
| `commit_snapshot(workspace, msg)` | diff 当前 tree 与工作目录 → 变化文件算 hash 写 CAS → 构造新 tree → 一个 WriteBatch 写 tree / snapshot / head / 事件（`kind=snapshot.commit`, `content_ref=tree_hash`） |
| `fork(source_id, name)` | 新 snapshot 记录 `parent=source`、`root_tree` 相同、head→新 id；**零字节拷贝** |
| `checkout(id, dir)` | 读 tree → 按 hash 从 CAS 取字节写文件 → 删除 tree 中不存在的路径 → 恢复 mode |
| `diff(a, b)` | 两个 tree 按 path→hash 比较，输出增/删/改 |

辅助操作：`list_snapshots(scope)`、`snapshot_at(seq)`（取 seq ≤ T 的最新快照）、`gc()`。每次 commit 也是一条事件，因此事件日志天然就是快照的 reflog / operation log（jj 的 operation log 是很好的参考实现）。

### 5.4 原子性与崩溃安全

1. 先把变更字节写入 CAS（按 hash 幂等，不覆盖写）；
2. 再在一个 RocksDB `WriteBatch` 原子写：tree、snapshot、head、事件日志、fact、outbox、水位。

崩溃在 1 和 2 之间 → 孤儿对象，GC 清理；崩溃在 2 之后 → 快照已完整发布。**不需要两阶段提交**。GC 从活跃快照根集合标记可达 blob/chunk，周期性 sweep；v1 可先不 GC（对象只增不删，与 LayerFS 一致），但接口要预留。

### 5.5 单存储备选方案

若只想保留一个 RocksDB：开启 BlobDB（`Options::set_enable_blob_files(true)` + 大小阈值），大 value 自动落到 blob 文件、key 留在 LSM。仍是单库单 WriteBatch、原子性照旧，避免裸 LSM 因大 value 反复 compaction 的写放大。代价：没有独立对象层，跨机共享 / 内容寻址 / fork 元数据都要自己写。适合单机 harness。

## 6. 第三部分：作为 Agent 记忆 / 知识库

### 6.1 四层存储 → 四类记忆

| 记忆类型 | zlf 承载 | 现成接口 |
|---|---|---|
| 情景记忆（发生过什么） | event log + 时序索引 | `event/5`、`event_payload/3`、`temporal_on/between`、`state_at/4` |
| 语义记忆（实体/关系） | 属性图 + FactStore + 编译规则 | `node/label/property/edge`、P/3+ 逻辑事实、`StorageRuleStore` |
| 检索记忆（文档/语义相似） | Tantivy BM25 + exact/HNSW 向量 | `bm25/3`、`vector_similar/3`、`retrieve/4`、`code_search` |
| 程序性记忆（怎么做） | 持久化编译规则 | `store_rule` / `StorageRuleStore` / tabling |
| 工作记忆（当前状态） | `session_state/6` 投影 | `state_at/4` |

### 6.2 现有检索能力

- BM25：Tantivy，固定契约 `k1=1.2` / `b=0.75` / `unicode_jieba_v1`（中文可用），按 profile 字段选择。
- 向量：exact RocksDB 为准，HNSW 可选且自动降级；generation 校验防混用；chunking 四种形式。
- 混合检索：`retrieve/4` RRF（k=60，rank-only），candidate/page/answer 全套有限预算，temporal filter、graph filter、watermark 屏障、explain。
- 图推理：`reachable/shortest_path`、tabling 递归闭包、分层否定、proof/provenance。

### 6.3 缺的记忆策略（不是存储能力）

1. **摄取管道**：Graphiti / Mem0 用 LLM 从对话抽取实体、事实、时间、矛盾；zlf 不做抽取，需显式写 fact / 事件。补一个 worker：消费 event log → 产出实体/事实 → 写回 zlf。
2. **记忆类型与生命周期**：无 episodic/semantic/procedural/preference 原生区分，无晋升/衰减/遗忘。用谓词约定 + 规则解决（`memory_kind/3`、`memory_importance/3`）。
3. **重要度 / 新近度打分**：只有 rank-only RRF，无 recency decay / importance / access frequency；需检索后重排或改 scorer。
4. **矛盾检测与巩固**：`event_invalidated/3` 已预留，但检测在外部 worker。
5. **作用域 / 租户**：现无隔离；事件有 `Scope`，但 BM25 / 向量索引无 scope 维度，需在 profile / 检索里加 scope filter。
6. **记忆压缩 / 摘要**：无 summarization / compaction，episodic 层会无限增长。
7. **运维前提**：BM25 需声明激活 IndexProfile；向量需 `embedding.enabled=true` + Ollama `bge-m3:latest` 1024 维。
8. **无高层 Memory API**：需封装 `remember / forget / search_memory`。

### 6.4 定位结论

zlf 可当记忆系统的**存储与查询内核**，不能当开箱即用的记忆服务。四类记忆都是同一事件流的投影，天然可重建、可审计、有 provenance——这是优于 Mem0 的地方；距 Zep/Graphiti 还差抽取、打分、巩固三块。

## 7. 第四部分：Harness 运行时剩余存储需求

### 7.1 已被覆盖

会话历史、消息/工具调用、有序回放、当前状态、as-of 审计、因果 blame、全文检索、文件版本/分支/回滚。另加 `ZlfDatabase::checkpoint(path)`（RocksDB 原生，约 20 行）即有整库备份。

### 7.2 还需在 zlf 里补的小件

| 优先级 | 需求 | 做什么 |
|---|---|---|
| P0 | Workspace 写捕获 | `checkout` 已能还原目录；要自动捕获 agent 每次写，需 FUSE 挂载或 harness 显式调 file-write API |
| P0 | 会话注册表 | `session(Scope, CreatedAt, Status)`、`session_head(Scope, SnapshotId, Seq)` |
| P0 | 断点续跑 | `run_state(RunId, Scope, Step, Status)`、`pending_tool(CallId, Scope, Args, Seq)` |
| P0 | 事件 tail / 订阅 | HTTP 加长轮询或真正订阅日志水位的 SSE |
| P1 | GC / 保留策略 | 快照 GC、事件分段归档、配额 |
| P1 | 权限策略版本化 | allow/deny 写成 fact + rule，随事件版本化 |
| P1 | 冲突合并 | 三方 merge + Conflict + `.lww`；v1 可先只支持单写者并拒绝冲突 |
| P1 | 完整性校验 | CAS 读回校验 hash，snapshot 带 checksum |
| P1 | 类型化组合查询 + 分页 | 现有时序谓词只有「时间 + 实体」，无类型维度；分页只在 Rust 库层 |

### 7.3 不由 zlf 承担

进程/内存/网络快照、安全隔离边界、多机并发写、专用观测分析（Langfuse / OTel 可作投影消费者）、外部副作用撤销（需幂等键 + 补偿）。

## 8. 实施计划

| 阶段 | 内容 | 规模 | 估计 |
|---|---|---|---|
| P0-1 | 通用事件 + 日志键族 + `append_events` / `read_after` + fact 投影 | ~250 行 | 3–4 天 |
| P0-2 | `session_state/6` + `state_at/4` + `event_next/3` + reserved/retract 保护 | ~120 行 | 1 天 |
| P0-3 | 快照元数据 + 整文件 CAS + `fork/checkout/commit/diff` | ~350 行 | 3–4 天 |
| P1-1 | `EventDocumentTarget`（BM25 文档投影） | ~200 行 | 2 天 |
| P1-2 | `checkpoint` API + GC + tail 订阅 + 会话注册表 + 断点续跑 fact | ~250 行 | 2–3 天 |
| P2 | CDC 分块 / S3 后端 / FUSE 挂载 / 合并冲突 / LLM 抽取 worker | 按需 | — |

### 8.1 关键改动文件

```text
crates/zlf-index/src/temporal_contract.rs        TemporalEvent / EVENT_SCHEMA_VERSION
crates/zlf-index/src/temporal_event_support.rs   log_key / time_key / scope_key / cause_key / meta
crates/zlf-index/src/temporal_event.rs           append_events / read_after / event_next_sequence
crates/zlf-index/src/lib.rs                      导出
crates/zlf-storage/src/{lib,raw,lifecycle}.rs    event: 保护前缀 / EventAppended / checkpoint / CAS
crates/zlf-prolog/src/wam/storage/fact_store.rs  fact_storage_key 纯函数
crates/zlf-prolog/src/wam/storage/fact_routing.rs EventFactWriter（新）
crates/zlf-prolog/src/wam/metadata/predicate_catalog.rs  reserved 谓词
crates/zlf-prolog/src/wam/storage/storage_retract.rs      禁止 retract event_*
crates/zlf-query/src/lib.rs                      ZlfDatabase::append_events / read_events_after
crates/zlf-query/src/event_document_target.rs    BM25 投影（新）
crates/zlf-cli/src/{protocol,handler}.rs         log_append / log_read / log_tail
```

### 8.2 验收要点

1. seq 连续且 reopen 后从下一个续写；并发写序号唯一（复用 `tests/lifecycle.rs` 模式）。
2. 事件 fact 可被 Prolog 查询并与 `node/edge` join；`event_next/3` 按序回放。
3. `retract(event(...))` 被拒；`event_invalidated` 后 as-of 查询返回历史值。
4. `fork` 后两分支互不干扰；`checkout` 还原字节与 mode；`diff` 输出正确。
5. 崩溃注入后孤儿对象被 GC；CAS 读回校验失败可检测。
6. BM25 文档可经 `event_document/3` 跳回事件。
7. 写路径不触发 `catch_up_indexes()`；单事件 append 实测低于 1 ms（按 fact 基准推算，需确认）。
8. `cargo fmt --all` / `scripts/check-rust-size.py` / `cargo clippy --workspace --all-targets -- -D warnings -W clippy::too_many_lines` / `cargo test --workspace` 全绿。

## 9. 风险与待决策

1. **是否引入 FUSE**：不引入则写入必须靠 harness 显式上报，快照只能主动 commit；引入则能捕获 shell / 依赖安装等旁路写入，但工作量显著增加。**建议 P0 不引入，先显式 API。**
2. **RocksDB 主库 vs 独立日志 DB**：本方案把日志键放主库以复用单 WriteBatch 原子性；若要求日志独立物理隔离，则需接受两库最终一致 + 幂等重放。
3. **快照 commit 频率**：每次 tool call 一个 commit（LayerFS 风格）会产生大量小 snapshot；建议 v1 按 tool call 提交（元数据小、零拷贝 fork 成本可接受），再根据实测调整。
4. **GC 时机**：v1 可只增不删；但必须在接口层预留，否则后续加 GC 会破坏快照引用语义。
5. **记忆抽取是否上 LLM**：第一版建议规则版（显式字段 → 记忆），避免把 LLM 调用放进写路径（Mem0 / Zep 都把抽取做成异步独立 pass）。
6. **Scope 隔离进入 BM25 / 向量索引**：当前 profile 没有 scope 维度，需在 P1 前解决，否则跨 session 搜索会泄漏。

## 10. 参考

- 本仓库：`crates/zlf-index/src/temporal_*`、`crates/zlf-storage/src/{outbox,mutation,lifecycle,fact_store 相关}`、`crates/zlf-prolog/src/wam/storage/*`、`docs/track/2026-10-23-01-bulk-graph-import/delivery-record-v1.md`、`docs/track/2026-10-20-01-single-machine-graph-perf/research/benchmark-summary-2026-10-30.md`、`AGENTS.md`。
- 外部对照：LayerFS（CAS + CDC + COW、每 tool call 一 commit、`Conflict`/`.lww`）、jj operation log（append-only 操作 DAG + view 快照）、Datomic（`as-of`/`since`/`history`/Log API）、XTDB v2（双时态 + temporal index）、Zep/Graphiti（arXiv:2501.13956，episode 为 non-lossy ground truth、四时间戳、失效而非删除）。
