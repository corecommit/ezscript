# Phase 8 Report — 工具链、借用检查、Phase 7 债务清偿

## 交付内容

### 1. MIR/原生层模块导出槽位 bug 修复（Phase 7 已知限制 #2）
- 根因：MIR lowering 的 `place_for` 将 `Res::Global(idx)` 一律映射为
  `Place::Local(idx)`。该映射只在 main chunk 成立（main 的槽 0..N
  **就是**全局表）；在函数体内，槽 idx 是该函数自己的局部（例如
  `greet` 的参数 `name`），导致导出变量读到相邻槽（`version` 显示为
  参数值）。这是**普遍 bug**——任何函数体内读写的 chunk 全局都错，
  模块只是让它显形的最短路径。
- 修复（三层一致）：
  - `ir-mir`：新增 `Place::Global(idx)`（函数体内的全局引用）、
    `Const::Func(fid)`（函数值物化）、`Stmt::BindGlobal`（main 块
    序言将各全局槽发布进运行时全局存储）。main 块保持直连槽
    （零开销路径）。
  - MIR 解释器：`globals: RefCell<Vec<Value>>` 存储 + main 写入
    镜像同步 + `Value::Func`。
  - 原生后端（Cranelift）：`irrt_galloc/gget/gset` 运行时全局表、
    `TAG_FUNC=8`、`irrt_val_from_func`、`irr_dispatch(fid,…)` 间接
    调用跳板；main 序言 `galloc` + 每全局 `BindGlobal` 发布；main
    内对全局槽的 `Assign` 双写（槽 + 存储各持引用）。
  - 退出泄漏对齐：`irr_boot` 在 `report_leaks()` 前释放全局存储
    （`globals_release_all`）——解释器的 globals 表随 Vm 一起
    drop，原生层必须同样不把“仅由全局持有的值”计为 IR0620。
- 回归网：`diff_ui_modules`（tree↔mir）与
  `native_matches_interpreter_modules`（interp↔native）两个差分
  套件新增 `tests/ui/modules/` 目录——正是 Phase 7 缺的这张网。

### 2. table.map / table.filter 全三层执行（Phase 7 已知限制 #1）
- 类型检查已有、执行缺失的高阶调用，现在三层全部执行：
  - tree/MIR 解释器：`call_hof`——逐元素回调，map 回传结果、
    filter 保留真值元素；回调按普通调用语义收参。
  - 原生层：`rt_hof` 经 `irr_dispatch` 跳板回调编译后的用户函数
    （代码生成 if 链分发 fid）。
- 顺带修复：arity 3→2（`stdfn`）；MIR lowering 对“函数作为值”
  的三形态（顶层 `function` 名、函数型 local/global 绑定）物化为
  `Const::Func`；原生 `rt_hof` 读数组长度的字段错误（`body.len`
  → `array_len`，读的是 cap 侧字段导致恒为 0）。
- `print(f)`（f 为函数）三层统一输出 `function`。
- UI 快照：`run-pass/stdlib-mapfilter.ir`。

### 3. NLL 式借用检查（IR0503，MEMORY_MODEL 的 Phase 8 目标）
- 形态：`for … in ipairs(xs)` 创建 **loan**（快照借入 `xs`），
  loan 的**区域**非词法——从创建点到快照最后一次使用之间的所有
  CFG 可达点（含循环回边使能的循环体全程）。
- 实现（`ir-mir::analysis::check_borrow_conflicts`）：
  1. 收集 loan：`DeepCopy(用户局部) → 快照` 且快照随后被读；
  2. 区域 = fwd(创建块) ∩ bwd(使用块)，逐语句精确（创建点之前
     剔除）；
  3. 区域内对源根的 **Move**（赋值 RHS / consume 实参 / 返回值）
     即冲突；Copy 读不冲突（共享借用）；Drop 留给 IR0502（避免
     双报）。
- 诊断 IR0503：双标签（借入点 + 移动点）+ help（先结束循环，或
  迭代副本 `ipairs(copy(xs))`）。
- 测试：`ir-mir` 单元 2 个（正例触发、循环后移动不误报）+
  `memory/borrow-conflict-move.ir` UI 快照。全部 115 测试绿。

### 4. 工具链：`ir fmt` + `ir repl`
- `ir fmt FILE`：AST 级美化（4 空格缩进、规范间距、幂等——
  `fmt(fmt(x)) == fmt(x)`）；`IRR_FMT_CHECK=1` 为只检查模式
  （rustfmt 风格，退出码区分）。**保留 `local function f()` 声明
  形态**（不重写为 `local f = function`——那会破坏名称提前与递归）。
  已知限制：注释与空行不保留（AST 无注释节点，如实声明）。
- `ir repl`：行式 REPL，逐行累积 prelude 整体重检重跑（与多趟
  分析天然契合，状态跨行保持）；裸表达式自动回显（`x * 2` →
  打印值）；`exit`/`quit`/Ctrl-D 退出；错误行不杀死会话。
- `tools.rs` 集成测试 4 个：幂等+语义保持、check 模式、状态保持、
  错误存活。

### 5. 基准测试（benchmarks/ + scripts/bench.sh）
- 4 个基准：`loops-fib`（整型+调用）、`sieve`（数组）、`strings`
  （字符串+stdlib）、`mapfilter`（Phase 8 高阶调用）。
- `scripts/bench.sh`：三层计时（中位）+ **输出三层一致性校验**
  （不一致即失败）。尺寸受 5M 步预算约束（debug 档解释器预算，
  USAGE 已述）。
- 本沙箱实测（release 构建，中位）：

| benchmark | tree | mir | native | 输出 |
| --- | --- | --- | --- | --- |
| loops-fib | 65ms | 54ms | 18ms | 920 ✓ |
| mapfilter | 3ms | 3ms | 2ms | 1000 ✓ |
| sieve | 5ms | 5ms | 3ms | 1500 ✓ |
| strings | 3ms | 4ms | 3ms | true ✓ |

  native 对 tree 约 3.6×（调用密集型），MIR 对 tree 约 1.2×。

### 6. CI / 发布
- `.github/workflows/build.yml` 不变（ubuntu+windows 矩阵测试；
  `v*` tag 触发 release 双平台 zip）。本沙箱已完整走等价流程：
  clean 构建 → 全部测试（115 绿）→ release 构建 → 打包 → 从
  zip 解压运行 examples 验证。

## 已知限制（如实）
1. `require` 无跨点 memoization（与 Lua 逐 chunk 行为一致，
   USAGE 已写明）——维持 Phase 7 决策。
2. `ir fmt` 不保留注释与空行（AST 级打印的固有限制）。
3. IR0503 的 loan 模型覆盖 `ipairs`/`pairs` 快照借入；`copy()`
   显式副本不创建 loan（它是所有权的转移点，非借用）。
4. REPL 每行重跑整个 prelude——O(行数²) 累计步数，长会话会触
   步数预算；诊断正确性优先于性能（工具阶段合理）。

## 验证
- `cargo test`：**115/115 全绿**（新增：NLL 单元 2、tools 4、
  modules 差分 2、mapfilter UI 1、IR0503 UI 1）。
- 三套差分（tree↔mir、tree↔native、UI 快照）全绿，模块用例
  现已纳入差分网。
- 基准输出三层逐字节一致。
