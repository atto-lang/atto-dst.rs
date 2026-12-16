"""Run python3 tools/vm_cut.py with QEMU x86, qemu-img and LLVM on PATH.
Disposable BIOS guest. Sector 2 holds the active actor, sector 3 the staged
copy, sector 4 the immutable inbox. Writethrough tests completed sector writes
across VM death. This does not model torn sectors or physical power loss.
"""
import json
import shutil
import subprocess as sp
import tempfile
import time
from pathlib import Path

# Bytes: actor ID, owner epoch, inbox cursor, sum, payload offset, payload.
BOOT = """
.code16
xorw %ax,%ax
movw %ax,%ds
movw %ax,%es
movw %ax,%ss
movw $0x7c00,%sp
movw $0x8000,%bx
movw $0x0203,%ax
movw $2,%cx
movw $0x80,%dx
int $0x13
jc error
cmpb $42,0x8200
je recover
movw $0x8000,%si
movw $0x8200,%di
movw $256,%cx
cld
rep movsw
incb 0x8201
incb 0x8202
movb 0x8400,%al
addb %al,0x8203
movb $3,%cl
call write
movb $83,%al
outb %al,$0xe9
xorw %ax,%ax
int $0x16
cmpb $97,%al
je done
cmpb $98,%al
je publish
cmpb $99,%al
jne error
decb 0x8202
publish:
movb $2,%cl
call write
done:
movb $68,%al
jmp emit
write:
movw $0x8200,%bx
movw $0x0301,%ax
movb $0,%ch
movw $0x80,%dx
int $0x13
jc error
ret
recover:
cmpb $42,0x8000
jne error
movzbw 0x8004,%bx
cmpb $99,0x8000(%bx)
jne error
movb 0x8001,%al
outb %al,$0xe9
movzbw 0x8002,%si
movb 0x8003,%al
again:
cmpw $2,%si
ja error
je emit
addb 0x8400(%si),%al
incw %si
jmp again
error:
movb $69,%al
emit:
outb %al,$0xe9
cli
halt:
hlt
jmp halt
.org 510
.word 0xaa55
"""


def build(root):
    obj, raw = root/'boot.o', root/'disk.raw'
    sp.run(['llvm-mc', '-triple=i386', '-filetype=obj', '-o', obj],
           input=BOOT.encode(), check=True)
    sp.run(['llvm-objcopy', '-O', 'binary', obj, raw], check=True)
    if raw.stat().st_size != 512:
        raise ValueError("unexpected boot sector")
    with raw.open('ab') as f:
        f.write(bytes([42, 1, 0, 0, 5, 99]).ljust(1024, b'\0') + bytes([7, 11]))
        f.truncate(2**20)
    disk = root/'base.qcow2'
    sp.run(['qemu-img', 'convert', '-f', 'raw', '-O', 'qcow2', raw, disk], check=True)
    return disk


class VM:
    def __init__(self, disk, paused=False):
        self.log = disk.with_suffix('.log')
        self.log.write_bytes(b'')
        self.proc = sp.Popen([
            'qemu-system-x86_64', *(['-S'] if paused else []), '-machine', 'pc,accel=tcg', '-smp', '1',
            '-display', 'none', '-nic', 'none', '-serial', 'none',
            '-qmp', 'stdio', '-debugcon', 'file:' + str(self.log),
            '-drive', f'file={disk},format=qcow2,if=ide,cache=writethrough'
        ], stdin=sp.PIPE, stdout=sp.PIPE, bufsize=0)

    def __enter__(self):
        try:
            self.read()
            self.command('qmp_capabilities')
            return self
        except BaseException:
            self.__exit__()
            raise

    def read(self):
        import select
        if not select.select([self.proc.stdout], [], [], 10)[0]:
            raise TimeoutError('QMP')
        return json.loads(self.proc.stdout.readline())

    def command(self, name, **args):
        self.proc.stdin.write(json.dumps(dict(execute=name, arguments=args)).encode()+b'\n')
        while True:
            event = self.read()
            if 'error' in event:
                raise RuntimeError(event)
            if 'return' in event:
                return event['return']

    def monitor(self, line):
        result = self.command('human-monitor-command', **{'command-line': line})
        if result.strip():
            raise RuntimeError(result)

    def expect(self, data):
        end = time.monotonic()+10
        while time.monotonic()<end:
            seen = self.log.read_bytes()
            if seen == data:
                return
            if not data.startswith(seen) or self.proc.poll() is not None:
                break
            time.sleep(.01)
        raise RuntimeError((data, seen))

    def __exit__(self, *args):
        self.proc.kill()
        self.proc.wait(timeout=5)
        self.proc.stdin.close()
        self.proc.stdout.close()


def check(disk, key):
    expected = {'a': (1, 18), 'b': (2, 18), 'c': (2, 25)}[key]
    with VM(disk) as vm:
        vm.expect(bytes(expected))
    print(key, 'epoch, recovered sum', expected)


if __name__ == '__main__':
    with tempfile.TemporaryDirectory() as tmp:
        base = build(Path(tmp))
        for key in 'abc':
            image = Path(tmp)/'trial.qcow2'
            shutil.copyfile(base, image)
            with VM(image) as vm:
                vm.expect(b'S')
                if key != 'a':
                    vm.monitor('sendkey '+key)
                    vm.expect(b'SD')
            check(image, key)
