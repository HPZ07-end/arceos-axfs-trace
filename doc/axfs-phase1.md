# 第一阶段实验记录 · ArceOS axfs 基线复现

**已通过。** 宿主 FAT16、RAMFS 测试和 QEMU FAT32 两次启动验证均已完成。下文按时间保留失败经过，完整实验见[阶段 1–7 记录](axfs-trace.md)。

## 环境与版本

记录依据为[终端节选](../results/phase1-terminal.txt)和本地仓库。节选保留原始行号，省略网络地址、下载进度，将主机名替换为 wsl。登录信息显示 2026-12-26 19:48:52 JST，未记录实验耗时。

| 项目 | 本次环境 |
|---|---|
| 宿主环境 | Windows PowerShell → WSL2，Ubuntu 20.04.6 LTS，x86_64，内核 6.18.58.1-microsoft-standard-WSL2 |
| 工作目录 | `E:\OS\arceos-axfs-trace` 对应 `/mnt/e/OS/arceos-axfs-trace` |
| Git 基线 | `codex/axfs-trace`，`8d2e6f97efc4a67359b99db5e519a55b7067b524`，首次检查工作区干净 |
| 项目工具链 | [rust-toolchain.toml](../rust-toolchain.toml) 指定 nightly-2025-05-20，rustc 1.89.0-nightly (60dabef95)，Cargo 1.89.0-nightly (47c911e9e) |
| 目标平台 | 已安装 riscv64gc-unknown-none-elf，计划使用 axplat-riscv64-qemu-virt、examples/shell 和 VirtIO 块设备 |
| 构建与模拟器 | GNU Make 4.2.1，实际调用的 qemu-system-riscv64 报告 7.0.0 |
| 辅助工具 | cargo-binutils 0.4.0 已存在，axconfig-gen 0.2.1 安装成功，mkfs.fat 4.1，已安装 mtools |

终端第 40 行的 `git log -1 --online` 参数拼写有误。上表提交号由本地 `git rev-parse HEAD` 补查，查看摘要可用 `git log -1 --oneline`。

## 首次执行与证据

| 终端行号 | 操作 | 结果 |
|---|---|---|
| 42–87、135–143 | 检查环境并安装指定 nightly | Rust 工具链恢复成功，RISC-V 目标可用 |
| 148–310 | `cargo install cargo-binutils axconfig-gen cargo-axplat --locked` | cargo-axplat 0.4.10 安装失败，其锁定依赖 cargo-platform 0.3.3 要求 rustc ≥ 1.91 |
| 311–316 | `make disk_img` | 生成 67,108,864 字节（64 MiB）的 FAT32 镜像。只读核验引导扇区含 FAT32 标记，根目录起始扇区 2050 的首项以 0x00 开头，根目录为空 |
| 318–336 | `make ARCH=riscv64 A=examples/shell BLK=y run` | 自动安装 cargo-axplat 再次失败，构建停止。首次执行时缺少 results 目录，tee 未生成 qemu-baseline.log |
| 337–355 | `pwd`、`echo hello-arceos > test.txt`、`cat test.txt`、`exit` | 工作目录仍为 WSL 项目根目录。本地出现 13 字节的未跟踪文件 test.txt，退出后回到 PowerShell。该结果仅证明宿主目录可读写 |

[平台解析脚本](../scripts/make/platform.mk) 需要运行 `cargo axplat info` 获取平台配置。插件缺失导致 `PLAT_CONFIG` 为空，随后第 41 行校验失败。日志目录缺失只影响日志保存。没有证据表明 QEMU 或 FAT 驱动运行失败。

[宿主 FAT 测试](../modules/axfs/tests/test_fatfs.rs) 使用仓库自带的 `modules/axfs/resources/fat16.img`（2,560,000 字节）加载内存盘。QEMU 使用项目根目录的 `disk.img`。两套验证分别记录，本次终端没有 cargo test 输出。

## 第二次运行与启动诊断

[第二次终端节选](../results/phase1-retry.txt)沿用原附件行号。[本次构建和启动日志](../results/qemu-baseline.log)已成功保存。

- 已创建 results 目录，将 stable 从 1.99.0 更新至 1.101.0。用 stable 安装 cargo-axplat 0.4.10 成功，版本检查通过。项目仍沿用原 nightly。
- release 编译耗时 49.45 秒，生成 270,400 字节的 Shell 镜像。make 提示 ELF 文件时间超前 135 秒，后续仍执行了 objcopy 和 QEMU。该警告可能影响增量构建。
- QEMU 7.0.0 使用 virt、128 MiB、单核、VirtIO PCI 块设备和默认固件。OpenSBI v1.0 报告 SBI 0.3，下一跳为 0x80200000，与配置的内核物理基址一致。最后一行 Boot HART MEDELEG 是固件信息。采样时 QEMU 已运行 3 分 41 秒，CPU 占用 99.9%，未出现 Shell 提示符。
- 原会话持有磁盘写锁，独立诊断实例使用同一内核和 QEMU，省略磁盘。寄存器采样显示 mepc=0xffffffc080221b84、mcause=9、a7=0x4442434e、a6=0，对应 S 模式发起的 SBI 调试控制台写调用（DBCN）。该采样来自复现进程。
- 本地 axplat-riscv64-qemu-virt 0.4.1 的 src/console.rs 只用 console_write 返回的 value 推进写入进度，当返回零时会反复重试。[OpenSBI 1.3 发布说明](https://github.com/riscv-software-src/opensbi/releases/tag/v1.3)列出实验性调试控制台扩展。结合寄存器和旧固件版本，最可能是 OpenSBI 1.0 不支持该调用，导致早期输出循环。后续更换固件后已成功启动。

## 第三次运行和最终验收

1. 参考仓库 CI 的 QEMU 9.2.4 版本，单独取用其 RISC-V OpenSBI 1.5.1 固件。保留本机 QEMU 7.0.0，显式指定 `-bios`。首次重试即出现 Shell。根目录的 disk.img 由旧会话占用，实验使用独立 FAT32 镜像。
2. 固定延时批量输入导致丢字。改用 [Python 驱动](../scripts/axfs-shell.py)等待每次提示符，逐字节发送指令，核对回显、内容和退出码。
3. 通过 `git archive 8d2e6f9` 在 target/axfs-run/original 重建原始源码，仅另附测试脚本与固件。[构建记录](../results/shell-original-build.log)末尾两项 PASS。首次在客体内创建 /axfs.txt，目录列出 13 字节，读取 hello-arceos。完全退出 QEMU 后重新启动同一镜像，只读该文件，内容保持一致。详见[写入日志](../results/qemu-fat-write.log)和[重启日志](../results/qemu-fat-reboot.log)。
4. 宿主 [FAT16](../results/baseline-fatfs.log) 和 [RAMFS](../results/baseline-ramfs.log) 各执行一项集成测试并通过。两种功能组合会互斥地禁用另一项测试，日志中的部分 0 tests 属于预期行为。

当前工作树复测命令为 `bash scripts/axfs-qemu.sh shell`。脚本显式传递兼容固件，未替换系统默认固件。直接使用旧 QEMU 的默认 -bios 仍可能停在 OpenSBI。
