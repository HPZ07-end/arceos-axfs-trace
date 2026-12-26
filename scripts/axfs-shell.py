"""Check FAT persistence over two launches. Wait for the guest before sending input."""
import os
import select
import subprocess
import sys
import time

def run(name, commands):
    with open(os.path.join(os.environ.get('RESULT_DIR', 'results'), name + '.log'), 'wb') as log, subprocess.Popen(
            sys.argv[1:], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT, bufsize=0) as vm:
        try:
            def receive(marker):
                deadline = time.monotonic() + 45
                data = b''
                while marker not in data:
                    if not select.select([vm.stdout], [], [], max(0, deadline-time.monotonic()))[0]:
                        raise TimeoutError(marker)
                    block = os.read(vm.stdout.fileno(), 4096)
                    if not block:
                        raise EOFError(marker)
                    log.write(block)
                    data += block
                return data.replace(b'\r', b'')
            prompt = b'arceos:/$ '
            receive(prompt)
            for cmd in commands + ['cat /axfs.txt', 'exit']:
                # The polling UART can lose the first byte after a prompt.
                # Leading whitespace is ignored by the guest command parser.
                time.sleep(0.15)
                for byte in ('   ' + cmd + '\r').encode():
                    vm.stdin.write(bytes([byte]))
                    time.sleep(0.025)
                reply = receive(b'Bye~' if cmd == 'exit' else prompt)
                if cmd.encode() not in reply or b'command not found' in reply:
                    raise ValueError(reply)
                if cmd.startswith('cat') and b'\nhello-arceos\n' not in reply:
                    raise ValueError(reply)
            if vm.wait(timeout=10):
                raise RuntimeError(vm.returncode)
        finally:
            if vm.poll() is None:
                vm.kill()
    print(name, 'PASS')

run('qemu-fat-write', ['echo hello-arceos > /axfs.txt', 'ls /'])
run('qemu-fat-reboot', [])
