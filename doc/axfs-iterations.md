# axfs 迭代记录

按发生顺序整理。每项给出观察、定位依据、修改与验证。早期失败日志保留用于解释迭代过程，最终复现命令见[实验记录](axfs-trace.md)。

## 01 · 宿主工具安装和实验边界

- [首次终端](../results/phase1-terminal.txt)显示 cargo-platform 0.3.3 要求 rustc 1.91，项目固定 1.89 nightly。scripts/make/platform.mk 依赖 cargo axplat info，因而连带出现空 PLAT_CONFIG。mkdir 缺失还使 tee 无法保存输出。
- 用户改用 stable 安装 cargo-axplat 0.4.10 并创建 results。见[重试节选](../results/phase1-retry.txt)。保留项目 nightly。首次 echo 发生在 WSL，pwd 和空 FAT32 根目录可以交叉验证。未将仓库根目录 test.txt 计入客体实验。

## 02 · 启动停在 OpenSBI

- [QEMU 7.0.0 默认固件](../results/qemu-baseline.log)最后输出 MEDELEG。CPU 持续满载，独立复现中 a7=0x4442434e。对照依赖 sbi-spec 的 DBCN 常量和 axplat-riscv64-qemu-virt 0.4.1 的 console.rs，控制台写入返回零可能让循环无法前进。详见[原始诊断](axfs-phase1.md)。
- 从[仓库 CI](../.github/workflows/test.yml)找到 9.2.4 版本线索，在 QEMU 7.0.0 中只更换 [QEMU v9.2.4 附带的 RV64 固件](https://github.com/qemu/qemu/blob/v9.2.4/pc-bios/opensbi-riscv64-generic-fw_dynamic.bin)，由 -bios 指定，脚本固定 SHA-256。新横幅为 OpenSBI 1.5.1，[出现 Shell](../results/qemu-retry.log)。未改系统 QEMU 或项目默认 -bios。旧进程持有 disk.img 锁，全部后续验证使用独立镜像。
- WSL 非交互路径还存在 /usr/bin 下的 QEMU 4.2.1，缺少默认固件。复现优先使用 $HOME/os-env/qemu-7.0.0/build。自动化命令采用 wsl --exec 和明确的 Linux PATH，避免外层展开变量及 Windows 带空格目录干扰。

## 03 · 串口丢字与原始基线隔离

- 固定延时批量发送时，[写入指令被截断](../results/qemu-retry.log)，[重启只收到部分命令](../results/qemu-reboot.log)。等待提示符后仍出现 [at /axfs.txt](../results/reboot-lost-byte.log)。查看 examples/shell/src/cmd.rs，split_whitespace 会 trim 前导空格。
- [驱动](../scripts/axfs-shell.py)逐次等提示符，发送可丢弃的前导空格，每字节间隔 25 ms，同时检查完整命令回显、内容、退出状态和超时。仅看进程退出可能误判成功。
- 首次并行编译期间新增 Cargo 功能，早期进程读到旧清单，产生 unexpected cfg 警告，见[初次构建](../results/shell-initial.log)。用 git archive 导出 8d2e6f9 的独立副本重新编译。原始版本[两次启动均通过](../results/shell-original-build.log)，开发版本[再次通过](../results/post-shell.log)。时钟偏差告警仍存在，通过独立构建及核对客体新输出确认运行了预期代码。

## 04 · 记录位置与数据结构

- 原 fops 的 read 和 read_at 分别访问节点，直接在 read 尾部添加日志会漏掉定位读和提前返回的权限错误。改为同一入口，保存 Result 后记录，顺序游标只在成功时推进。打开目录时保留规范路径以支持相对目录句柄。
- 初始设计考虑 snapshot 复制和额外集合去重。根据 no_std 和有限内存约束，改用 start 预留、stop 直接移交 Vec，原子开关关闭时不进采集锁。分析阶段复用直方图的首次计数建立模板，排名只对前 K 项排序。[测试](../modules/axfs/tests/test_trace.rs)逐一比较 K=0…35 与全排序参考结果，并在 FAT16 上验证短读、错误、溢出和游标。

## 05 · 示例复制失败

- [Rust 编译完成后 cp 失败](../results/demo-copy-failure.log)。检查 scripts/make/build.mk 的 sed，发现会同时取出 package 与 bin 的 name，造成 cp 多个输入。临时改变二进制名称字段的引号后成功启动，确认问题来自文本解析。
- 最终将 [Make 脚本](../scripts/make/build.mk) 的提取范围限定在 package 段，恢复标准 TOML 双引号，保留 required-features。重新验证 Shell 和 [axfs-trace](../results/final-build.log) 两种清单。

## 06 · 短读改变实验口径

- [原始 64 MiB FAT32](../results/benchmark.csv) 每组 128 次读取，512 和 4096 两种请求均只有 65536 实际字节。检查 Cargo.lock 中 rust-fatfs 4eccb50 的 src/file.rs 第 281–284 行，单次长度取缓冲区、当前簇剩余、文件剩余三者最小值。axfs 的 FAT read_at 只调用一次底层 read。
- 保留该组数据作为真实短读样本。正式测量用 mkfs.fat -F32 -S512 -s8 和 300 MiB 稀疏文件，满足 FAT32 簇数要求。复测 4096 请求每组实际为 524288 字节。镜像位置也从 /mnt/e 变为 Linux 临时目录，两轮耗时不可直接归因于簇大小。

## 07 · 独立复算与重复实验

- [首次解析失败](../results/4k-run.log)显示 MODEL 字段缺失。读取原始字节发现行首有 ANSI 颜色复位序列。Parser 仅在内存中剥离颜色码，保留原始日志。重新核对每轮的 768 条事件、3 个模板和排名、12 组筛选、15 组覆盖率、12 对计时。
- 首轮 QEMU 两组开启采集的中位数均更低。为判断波动，保持相同内核，在新镜像上重复启动共五轮，每轮预热，交替测量顺序。再以宿主 FAT16 内存盘固定偏移对照，[12 对](../results/ram-control.log)均显示正开销。两种环境分别报告，未删除负差值。
- 严格 Clippy 首轮命中 7 条已有日志格式警告，见[诊断](../results/clippy.log)。对照原始提交，保留原日志写法，复查时仅放行 uninlined_format_args，其他警告仍按错误处理。针对仅统计场景，K=0 时跳过构建排名向量。优化后单独运行回归，未把追加轮次混入原五轮计时。

## 08 · 最终复查

- [优化后 Shell](../results/post-shell.log)两次启动通过，[演示输出](../results/post/experiment.log)由脚本重新复算。filter.csv 和 coverage.csv 与第一轮 4 KiB 簇结果逐字节一致。追加轮次两种长度的耗时差为 +2.83% 和 −1.61%，进一步说明波动方向不固定。
- [功能回归](../results/post-test.log)包含原 FAT 测试及新增 8 项，全部通过。默认跳过的宿主机计时测试已在 release 单独执行并通过。最终 [Clippy](../results/post-clippy.log) 检查 axfs 库与两项新增测试，沿用上文的一项例外。Rustfmt、Shell 语法、文档本地链接与 Git 空白检查也已复核。
- 复算命令为 `python3 scripts/axfs-check.py results/post`。扩展复测可先运行 `RESULT_DIR=results/new bash scripts/axfs-qemu.sh`，同一二进制后续仅改变 RESULT_DIR 并加 SKIP_BUILD=1。
