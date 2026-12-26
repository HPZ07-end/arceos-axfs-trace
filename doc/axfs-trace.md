# ArceOS axfs 读取轨迹与热点模板实验 · 阶段 1–7

基线为 `codex/axfs-trace` 分支的 `8d2e6f9`。[迭代记录](axfs-iterations.md)保留每次判断依据、修正和验证过程。[环境与基线](axfs-phase1.md)保留最初两次终端输出及启动诊断。

## 1. 运行环境与复现

WSL2 Ubuntu 20.04，nightly-2025-05-20，QEMU 7.0.0，显式加载 OpenSBI 1.5.1。RISC-V virt 单核，内存 128 MiB，VirtIO PCI，release。已有 FAT16 和 RAMFS 测试通过，原始 Shell 在独立的 64 MiB FAT32 镜像内[写入并回读](../results/qemu-fat-write.log)，重新启动后[再次读回](../results/qemu-fat-reboot.log)。

在 WSL 仓库根目录运行。下面的复现使用新目录，保留已记录的实验。首次运行需要 curl 访问 QEMU 官方仓库，脚本校验固件摘要。使用机器原先安装的 QEMU 路径，其他机器按实际位置调整 PATH。

```bash
set -eo pipefail
export PATH="$HOME/os-env/qemu-7.0.0/build:$HOME/.cargo/bin:$PATH"
cargo test --locked -p axfs
cargo test --locked -p axfs --features myfs
cargo test --locked -p axfs --features trace
RESULT_DIR=results/replay-shell bash scripts/axfs-qemu.sh shell
RESULT_DIR=results/replay bash scripts/axfs-qemu.sh
cargo test --locked --release -p axfs --features trace --test trace_bench -- --ignored --nocapture
```

[运行脚本](../scripts/axfs-qemu.sh)默认使用 4 KiB 簇。另用 `CLUSTER=512 RESULT_DIR=results/replay-small bash scripts/axfs-qemu.sh` 重现首轮短读。保留的首轮[原始日志](../results/experiment.log)位于 results 根目录。首次实验使用 240 秒超时，后续改为 480 秒。切换工具链或修改源码后需要重新构建。

## 2. 打开与读取路径

- 打开时，[api/file.rs](../modules/axfs/src/api/file.rs) 将 File 和 OpenOptions 操作转给 [fops.rs](../modules/axfs/src/fops.rs) 中的 File::_open_at。[root.rs](../modules/axfs/src/root.rs) 按绝对路径、目录句柄或当前目录选择起点，执行 VFS 查找。文件层在需要时创建节点，检查类型和权限，调用 open、可选 truncate，并初始化游标。启用 trace 时一并生成路径标识。
- 顺序读取由 File::read 调用 File::read_at。后者检查 READ 权限并调用 VFS 节点。成功时只有顺序接口按实际字节数推进游标。[FAT 节点](../modules/axfs/src/fs/fatfs.rs)加锁、定位并调用 rust-fatfs 的 read，底层由 [Disk](../modules/axfs/src/dev.rs) 访问块设备。采集器在 read_at 得到结果后记录一次，包含权限失败。
- [FAST 2026 论文 Figure 5 与 I/O Template Generation](https://www.usenix.org/system/files/fast26-liu-yubo.pdf#page=9) 用历史 I/O 序列描述加载行为。这里记录 axfs 逻辑读完成顺序，按文件和 4 KiB 区域形成模板。一个逻辑读可能对应多次物理 I/O。实验未实现 PPC、XPU 分组或实际预取，覆盖率也不代表缓存命中率或推理加速比。

## 3–4. 采集与策略接口

[trace.rs](../modules/axfs/src/trace.rs) 仅在启用 Cargo 功能 `axfs/trace` 时编译。应用在一次工作负载前后调用以下接口。示例中的 reads 由调用方执行，完整代码见[演示程序](../examples/axfs-trace/src/main.rs)。

```rust
use axfs::trace::{self, Filter};
trace::start(512).unwrap();
// 在这里执行读取。
let capture = trace::stop();
assert_eq!(capture.dropped, 0);
let filter = Filter {
    file_id: Some(trace::file_id("/model.bin")),
    offsets: Some(4096..135168),
    lengths: Some(4096..=65536),
    data_only: true,
};
let policy = trace::analyze(&capture.events, &filter, 4);
let candidates = policy.candidates;
let template = policy.template;
```

- start 预留有限容量，重复开启返回 AlreadyExists。每条记录包含序号、文件 ID、起始字节偏移、请求长度及原始结果。满后保留最早的记录，丢弃数单列。运行时关闭后读取仅检查原子开关。文件打开仍会计算路径标识。stop 转交原缓冲区，下一轮从序号 1 开始。
- 会话全局共享，多个读取按完成后获得锁的顺序排列。调用方应在读工作负载之间切换会话。路径采用打开时规范化绝对路径的 FNV-1a 64 位值，保留大小写。文件重命名、别名、同路径重建、哈希碰撞及并发切换工作目录可能影响归组。程序固定使用绝对路径。
- 条件取交集，筛选请求的起始偏移和请求长度。统计使用实际传输范围，逐区间累加次数和相交字节数。失败及零字节不产生热点。非零请求返回零计入 EOF，空缓冲单独排除。统计仅覆盖已保留事件。
- raw 和 selected 给出筛选前后统计。heat 保存完整直方图。template 仅在首次触及某区域时追加，Region 包含文件 ID 和对齐偏移，长度约定为 4096 字节。按访问次数、实际字节数降序，再按文件 ID 和偏移升序得到 candidates。K 大于区域数时只返回可用区域。K 为零时仍返回统计和模板。
- 采集空间随容量线性增长。设触及区域总次数为 T，唯一区域数为 U。BTreeMap 聚合约为 O(T log(U+1))，排名使用部分选择与前 K 项排序，额外工作约为 O(U + K log K)。分析在停止采集后进行。

## 5. 模拟模型加载与筛选

在 FAT32 写入 132 KiB 的 /model.bin、4 KiB 的 /config.txt 和 64 KiB 的 /log.txt。模型第 0 页代表头部，其余 32 页代表权重。每个阶段发出 96 个权重请求。scan 循环扫描 1–32 页。hot 每五次保留一次扫描，其余访问 19、7、23、11 页。mixed 每四次额外插入配置、日志、头部和 128 B 模型小读各一次。后续序列把扫描起点平移 7 页，并以 30 替换 11。历史 Top-K 在后续读取前固定。

| mixed 历史筛选条件（逐行叠加） | 记录数 | 实际字节 | 记录减少率 |
|---|---:|---:|---:|
| 原始 | 192 | 594432 | 0% |
| 仅模型 | 144 | 494592 | 25% |
| 起始位置位于权重区 | 120 | 396288 | 37.5% |
| 请求 4–64 KiB 且返回正字节 | 96 | 393216 | 50% |

[筛选表](../results/4k/filter.csv)显示实际分析字节减少约 33.85%。筛选发生在采集之后，原始缓冲区占用没有相应减少。热点前四页依次为 7、11、19、23，次数为 20、20、20、19。模板以 1、7、23、11、19 开始，完整序列见[原始输出](../results/4k/experiment.log)的 TEMPLATE 行。

## 6. 测试与独立复算

[新增测试](../modules/axfs/tests/test_trace.rs)包括真实 FAT16 读取和纯算法边界。真实文件验证短读、EOF、只写权限错误、游标、关闭与重复开启、容量 0 和 4、10 次读取丢弃 6 条、分配失败及相对路径。人工事件覆盖跨页 6+14 字节、三页分割、整数边界、不同文件、筛选边界、去重、平局和 K=0…35。另有独立运行的[内存盘计时测试](../modules/axfs/tests/trace_bench.rs)。

[默认功能](../results/regression-fat.log)、[myfs](../results/regression-ram.log)、[trace](../results/trace-final.log) 均通过。运行 `python3 scripts/axfs-summary.py` 可从已保留的 5 次 QEMU 日志和宿主对照日志重建汇总。[复算脚本](../scripts/axfs-check.py)使用 Python 从每次 768 条原始事件重做筛选、分区、排序、模板、覆盖率，并与客体输出逐项比较。

## 7. 开销与后续覆盖率

4 KiB 簇实验使用 Linux 临时目录的 300 MiB 稀疏 FAT32 镜像。每次启动预热后按相反顺序交替测量 6 对开关，每组 128 次读取，循环访问第 0–3 页。5 次启动各自产生独立日志，目录为 results/4k、4k-2 至 4k-5。每种请求合并 30 对，按两组耗时中位数之比减一计算变化。计时排除文件创建、打开、缓冲区分配、停止、分析和打印。对照使用 WSL release、FAT16 内存盘、固定偏移 0，每组 32768 次，12 对。

| 环境与请求 | 关闭中位数（ms/组） | 开启中位数（ms/组） | 相对变化 |
|---|---:|---:|---:|
| QEMU 512 B | 28.464 | 27.570 | −3.14% |
| QEMU 4096 B | 170.227 | 157.002 | −7.77% |
| 宿主 FAT16 内存盘 512 B | 1.503 | 2.187 | +45.50% |

[计时明细](../results/timing.csv)中 QEMU 单对变化约在 −52% 到 +40% 之间，旧 QEMU 会话还在消耗 CPU。负值不足以证明采集加速。内存盘每次约增加 20.87 ns，所有配对均有正开销。该结果包含向预留空间首次写入的成本，不能直接推算 QEMU 开销。

后续覆盖率按命中候选的区域访问次数除以后续总区域访问次数计算，重复访问重复计数。下表分母均为 96，前缀策略从权重区第一页开始取与实际返回候选相同的数量。

| K | scan | hot 和筛选后的 mixed | mixed 前缀对照 |
|---:|---:|---:|---:|
| 1 | 3.13% | 20.83% | 1.04% |
| 4 | 12.50% | 63.54% | 3.13% |
| 8 | 25.00% | 67.71% | 26.04% |
| 16 | 50.00% | 72.92% | 31.25% |
| 32 | 100% | 76.04% | 54.17% |

[覆盖率明细](../results/4k/coverage.csv)中 hot 和 mixed 历史仅出现 21 个权重区域，K=32 实际返回 21 个。新热点 30 从未在历史权重序列中出现，扩大 K 仍无法完全覆盖。顺序场景中各区域频率相同，排序退化为前缀策略。混合场景筛选后与 hot 相同是负载设计使然。结果限于该合成负载。
