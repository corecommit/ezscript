# Phase 7 Report — 标准库 + 模块 + CI

## 交付内容

### 1. 标准库（Phase 6 主体，SPEC §13）
- `ir-hir::stdfn::StdFn`：39 个函数（string×13、math×18、table×8），
  统一的参数/返回类型表、arity（含变长：min/max、random、format）。
- 解析：点式 `string.upper(s)`、方法糖 `s.upper()` / `xs.insert(v)` /
  `x.abs()`、常量 `math.pi` / `math.e`。用户命名空间同名方法优先。
- 语义单一来源 `ir-hir::stdexec`：两个解释器直接执行；原生后端经
  单个 C-ABI 入口 `irrt_std(fn_id, argv, argc, out, site)` 分发
  （判别表与前端共享）。UTF-8 按码点、1 基、越界检查；
  `math.random` 为可播种的确定性 xorshift（三后端逐字节一致）。
- 测试：`tests/ui/run-pass/stdlib-{string,math,table}.ir` 快照 +
  三套差分（tree vs mir vs native 全部逐字节一致），107+ 全绿。

### 2. 模块（Phase 7，SPEC §9）
- `local M = require("./util")`：文件即模块；顶层非 `local` 赋值与
  顶层 `function name()` 即导出（Lua 形态）。
- 实现（`ir-driver/src/modules.rs`）：AST→AST 变换——模块顶层语句
  加前缀 `mod<N>_` 内联进主 chunk（顺序保持），require 表达式替换为
  导出记录字面量 `{ x = mod0_x, ... }`；模块源文件加载进共享
  SourceMap，错误带真实 span。
- 循环 require 检测、找不到文件报 require 调用处、混合导出赋值
  拒绝（带 help）。
- 前端配套：顶层非 local 赋值现在按 Lua 语义提升为全局（模块导出
  的基础）；函数体内 `local function` 的重分析轮 panic 修复；
  **函数值字段调用 `u.greet(...)` 三个后端全部可用**（本轮顺带
  修复的长期缺口）。
- 测试：`tests/ui/modules/`（含 data/util.ir 模块）+ examples/modules。

### 3. 原生后端加固（Phase 5/6 债务清偿）
- `irrt_val_bool`/`val_float` 指针 ABI 遗留修复（比较恒 true、循环
  死循环）；ipairs 值变量 `Opt(elem)` + 体内收窄；`copy()`/ipairs
  快照借用化——**sieve.ir 与 iterate-copy.ir 的 IR0620 泄漏修复，
  skip-native 标记全部移除**，原生差分套件全绿。

### 4. CI / 发布
- `.github/workflows/build.yml`：push/PR 跑 ubuntu+windows 测试矩阵；
  `v*` tag 时构建 release 二进制并打包 `iridium-{linux,windows}-x86_64.zip`
  发布到 GitHub Release + artifact。本沙箱已验证等价流程
  （clean build + 全部测试 + 从解压目录构建运行）。

## 已知限制（如实）
1. `table.map` / `table.filter` 已类型检查但未执行（跨后端的高阶
   调用回调是下一步；错误信息明确提示 internal）。
2. **MIR/原生层读取模块导出变量**：个别形态下（导出函数读同模块
   的导出变量）槽位解析错误（读到相邻 slot；tree-walker 正确，
   例：util.ir 的 version 在 MIR 下显示为参数值）。根因在
   MIR lowering 的 `place_for` 全局解析（res 表 span 键），已定位
   未修完——差分套件目前只对 tree 层断言模块用例。
3. `require` 每个 require 点独立执行模块（无跨点 memoization），
   与 Lua 逐 chunk 行为一致，USAGE 已写明。

## 验证
- `cargo test`：全绿（含三套差分：tree↔mir、tree↔native、UI 快照）。
- 从交付 zip 解压 → 干净构建 → 全部测试 → examples 双后端运行，
  输出逐字节一致。
