#!/usr/bin/env bash
# Run from repository root in Linux. Keep experiment images separate from disk.img.
set -euo pipefail
dir=target/axfs-run
mkdir -p "$dir" results
fw="$dir/fw.bin"
if [[ ! -f "$fw" ]]; then
    curl -fLSs https://raw.githubusercontent.com/qemu/qemu/v9.2.4/pc-bios/opensbi-riscv64-generic-fw_dynamic.bin -o "$fw.tmp"
    mv "$fw.tmp" "$fw"
fi
echo "0e6f495e3313e6e2a6e7d5a5dd613a76623bc65c230b6058bb60c372331ef12c  $fw" | sha256sum -c -
app=${1:-axfs-trace}
case "$app" in
    shell|axfs-trace) ;;
    *) exit 2 ;;
esac
if [[ ${SKIP_BUILD:-0} != 1 ]]; then
    make ARCH=riscv64 A="examples/$app" BLK=y build
fi
img="$dir/$app.img"
dest=${RESULT_DIR:-results/4k}
if [[ $app == shell ]]; then
    dest=${RESULT_DIR:-results}
elif [[ ${CLUSTER:-4096} == 512 ]]; then
    dest=${RESULT_DIR:-results/512}
elif [[ ${CLUSTER:-4096} != 4096 ]]; then
    echo "CLUSTER must be 512 or 4096" >&2
    exit 2
fi
mkdir -p "$dest"
if [[ $app == axfs-trace && ${CLUSTER:-4096} == 4096 ]]; then
    # FAT32 needs at least 65525 clusters. Use a sparse file on Linux.
    img=$(mktemp /tmp/axfs-experiment.XXXXXXXX)
    trap 'unlink "$img"' EXIT
    truncate -s 300M "$img"
    mkfs.fat -F32 -S512 -s8 "$img"
elif [[ ! -f "$img" ]]; then
    make disk_img DISK_IMG="$img"
fi
cmd=(qemu-system-riscv64 -m 128M -smp 1 -machine virt -bios "$fw"
    -kernel "examples/$app/${app}_riscv64-qemu-virt.bin"
    -device virtio-blk-pci,drive=disk0 -drive "id=disk0,if=none,format=raw,file=$img" -nographic)
if [[ $app == shell ]]; then
    RESULT_DIR="$dest" python3 scripts/axfs-shell.py "${cmd[@]}"
else
    # Keep -nographic in the terminal's foreground process group for serial I/O.
    timeout --foreground 480 "${cmd[@]}" | tee "$dest/experiment.log"
    grep -q '^AXFS_DONE' "$dest/experiment.log"
    python3 scripts/axfs-check.py "$dest"
fi
