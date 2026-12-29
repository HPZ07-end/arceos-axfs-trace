# ArceOS 项目操作历史补录

整理时间 2026-12-29T11:56:32+09:00。本清单从本地已有证据整理，独立于课程实时日志。未归属具体操作人，未使用 AI 对话。

Git 时间取自本地 HEAD 引用日志。命令保留原始拼写和重复项，续行已合并，L 表示原终端行号或历史文件行号。缺少时间的记录在 JSONL 中标为 null。命令记录无法证明执行成功。实验日志条目按文件列出，可能对应相同操作，不计作额外执行次数。

配套 [结构化记录](operations.jsonl) 包含提交哈希及各次提交的文件变动。现有资料无法还原逐次编辑、保存和未留痕的终端操作。

## Git 操作（10）

| 时间或来源 | 记录 |
|---|---|
| 2026-12-14T00:07:26+08:00 | `8d2e6f97 clone` |
| 2026-12-14T00:08:14+08:00 | `8d2e6f97 checkout: moving from main to codex/axfs-trace` |
| 2026-12-26T20:36:04+09:00 | `ce433151 commit: docs(axfs): record the original FAT and RAMFS baselines and OpenSBI recovery` |
| 2026-12-26T20:36:21+09:00 | `67a62bb2 commit: feat(axfs): capture bounded reads and derive filtered hot regions and ordered templates` |
| 2026-12-26T20:36:32+09:00 | `25c4e3d0 commit: test(axfs): cover FAT cursor semantics, overflow, filtering and top-k ordering` |
| 2026-12-26T20:36:45+09:00 | `ec325cac commit: feat(examples): exercise axfs tracing with model loading workloads on RISC-V` |
| 2026-12-26T20:36:57+09:00 | `e83bbb79 commit: test(axfs): automate QEMU persistence checks and verify policies from raw reads` |
| 2026-12-26T20:37:08+09:00 | `f1a70bfb commit: bench(axfs): compare full-cluster QEMU runs with a FAT16 RAM disk control` |
| 2026-12-26T20:37:20+09:00 | `4eb70daf commit: docs(axfs): explain design iterations, validation evidence and performance limits` |
| 2026-12-26T20:40:44+09:00 | `181c07a2 commit: docs(axfs): add experiment report on read tracing and model loading locality` |

## 项目终端记录（23）

| 时间或来源 | 记录 |
|---|---|
| results/phase1-terminal.txt L001 | `wsl -d Ubuntu-20.04` |
| results/phase1-terminal.txt L034 | `git status` |
| results/phase1-terminal.txt L040 | `git log -1 --online` |
| results/phase1-terminal.txt L042 | `rustup show` |
| results/phase1-terminal.txt L078 | `cargo --version` |
| results/phase1-terminal.txt L080 | `qemu-system-riscv64 --version` |
| results/phase1-terminal.txt L086 | `make --version` |
| results/phase1-terminal.txt L135 | `rustup toolchain install nightly-2025-05-20 --component rust-src,llvm-tools,rustfmt,clippy --target riscv64gc-unknown-none-elf` |
| results/phase1-terminal.txt L148 | `cargo install cargo-binutils axconfig-gen cargo-axplat --locked` |
| results/phase1-terminal.txt L311 | `make disk_img` |
| results/phase1-terminal.txt L318 | `make ARCH=riscv64 A=examples/shell BLK=y run 2>&1 \| tee results/qemu-baseline.log` |
| results/phase1-terminal.txt L337 | `pwd` |
| results/phase1-terminal.txt L339 | `ls` |
| results/phase1-terminal.txt L345 | `echo hello-arceos > test.txt` |
| results/phase1-terminal.txt L346 | `cat test.txt` |
| results/phase1-terminal.txt L348 | `ls` |
| results/phase1-terminal.txt L354 | `exit` |
| results/phase1-retry.txt L001 | `wsl -d Ubuntu-20.04` |
| results/phase1-retry.txt L002 | `mkdir -p results` |
| results/phase1-retry.txt L004 | `rustup update stable` |
| results/phase1-retry.txt L019 | `cargo +stable install cargo-axplat --version 0.4.10 --locked` |
| results/phase1-retry.txt L111 | `cargo axplat --version` |
| results/phase1-retry.txt L113 | `make ARCH=riscv64 A=examples/shell BLK=y run 2>&1 \| tee results/qemu-baseline.log` |

## WSL 命令历史（3）

| 时间或来源 | 记录 |
|---|---|
| Ubuntu-20.04 .bash_history L401 | `RESULT_DIR=result/live bash scripts/axfs-qemu.sh` |
| Ubuntu-20.04 .bash_history L403 | `RESULT_DIR=result/live bash scripts/axfs-qemu.sh` |
| Ubuntu-20.04 .bash_history L407 | `SKIP_BUILD=1 RESULT_DIR=results/live bash scripts/axfs-qemu.sh` |

## 测试结果证据（9）

| 时间或来源 | 记录 |
|---|---|
| results/baseline-fatfs.log | `测试汇总 · 通过 1，失败 0，忽略 0` |
| results/baseline-ramfs.log | `测试汇总 · 通过 1，失败 0，忽略 0` |
| results/post-test.log | `测试汇总 · 通过 9，失败 0，忽略 1` |
| results/ram-control.log | `测试汇总 · 通过 1，失败 0，忽略 0` |
| results/regression-fat.log | `测试汇总 · 通过 1，失败 0，忽略 0` |
| results/regression-ram.log | `测试汇总 · 通过 1，失败 0，忽略 0` |
| results/trace-final.log | `测试汇总 · 通过 9，失败 0，忽略 0` |
| results/trace-initial.log | `测试汇总 · 通过 1，失败 0，忽略 0` |
| results/trace-test.log | `测试汇总 · 通过 9，失败 0，忽略 0` |

## QEMU 实验结果证据（8）

| 时间或来源 | 记录 |
|---|---|
| results/4k/experiment.log | `AXFS_DONE · 768 条读取事件` |
| results/4k-2/experiment.log | `AXFS_DONE · 768 条读取事件` |
| results/4k-3/experiment.log | `AXFS_DONE · 768 条读取事件` |
| results/4k-4/experiment.log | `AXFS_DONE · 768 条读取事件` |
| results/4k-5/experiment.log | `AXFS_DONE · 768 条读取事件` |
| results/experiment.log | `AXFS_DONE · 768 条读取事件` |
| results/live/experiment.log | `AXFS_DONE · 768 条读取事件` |
| results/post/experiment.log | `AXFS_DONE · 768 条读取事件` |
