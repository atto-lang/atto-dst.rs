"""Run python3 tools/vm_branch.py. Same dependencies as vm_cut.py.
Restore a single stopped guest (including RAM and disk) into isolated copies.
a keeps the old owner, b publishes the new one, c corrupts the cursor.
"""
import shutil
import tempfile
from pathlib import Path

from vm_cut import VM, build, check


def explore(root):
    base = build(root)
    with VM(base) as vm:
        vm.expect(b'S')
        vm.command('stop')
        vm.monitor('savevm staged')
        # Deliberately poison the current disk after the snapshot. Restoring
        # only CPU and RAM would now fail the old-owner branch.
        vm.command('cont')
        vm.monitor('sendkey c')
        vm.expect(b'SD')
    check(base, 'c')
    for key in 'bacb':
        image = root/f'{key}.qcow2'
        shutil.copyfile(base, image)
        with VM(image, paused=True) as vm:
            vm.monitor('loadvm staged')
            vm.command('cont')
            vm.monitor('sendkey '+key)
            vm.expect(b'D')
            vm.command('quit')
            vm.proc.wait(timeout=5)
        check(image, key)


if __name__ == '__main__':
    with tempfile.TemporaryDirectory() as tmp:
        explore(Path(tmp))
