#!/usr/bin/env bash
# Build paintcannon first. Requires tmux, foot terminfo and Python 3.
set -euo pipefail
cd "$(dirname "$0")/.."
command -v tmux >/dev/null
exec python3 - <<'PY'
import os
import pathlib
import pty
import select
import signal
import subprocess
import time
import uuid

socket = 'paintcannon-font-' + uuid.uuid4().hex
assert pathlib.Path('paintcannon/dist/main.js').is_file(), 'Build paintcannon first'
for key in ('TMUX', 'TMUX_PANE', 'NERD_FONT'):
    os.environ.pop(key, None)
os.environ.update(TERM='foot', TERM_PROGRAM='foot')
tmux = ['tmux', '-L', socket, '-f', '/dev/null']
def interrupted(signum, frame):
    raise KeyboardInterrupt
signal.signal(signal.SIGTERM, interrupted)
child = '''
import { PaintCannon } from "./paintcannon/dist/main.js";
const pc = new PaintCannon({ alternateScreen: true });
const nerd = await pc.font.hasNerdFontSet("powerline");
const legacy = await pc.font.hasSymbolsForLegacyComputing();
const root = pc.createElement("div");
root.appendChild(pc.createTextNode(`fonts:${nerd}:${legacy}`));
pc.setRoot(root);
'''
master, slave = pty.openpty()
process = None
try:
    subprocess.run(tmux + ['new-session', '-d', '-s', 'probe',
                          'echo PROBE-READY; exec cat'], check=True)
    subprocess.run(tmux + ['set-option', '-g', 'allow-passthrough', 'on'], check=True)
    process = subprocess.Popen(tmux + ['attach-session', '-t', 'probe'],
                               stdin=slave, stdout=slave, stderr=slave)
    os.close(slave)
    slave = None
    output = b''
    deadline = time.monotonic() + 5
    while b'PROBE-READY' not in output and time.monotonic() < deadline:
        if select.select([master], [], [], .05)[0]:
            output += os.read(master, 65536)
    assert b'PROBE-READY' in output, 'probe did not start: ' + repr(output)
    # Leave the first pane active: any terminal reply would go to it, not the app.
    subprocess.run(tmux + ['split-window', '-d', '-t', 'probe', 'node',
                           '--input-type=module', '-e', child], check=True)
    output = b''
    deadline = time.monotonic() + 5
    while time.monotonic() < deadline:
        if select.select([master], [], [], .05)[0]:
            output += os.read(master, 65536)
            assert b'\x1b[5n' not in output, 'DSR heartbeat escaped to the outer terminal'
            assert b'\x1b_25a1;q;' not in output, 'Rio query escaped to the outer terminal'
    assert b'fonts:false:true' in output, 'expected foot capabilities: ' + repr(output[-500:])
    print('PASS: foot detected without sending Rio probes or DSRs across tmux panes.')
finally:
    subprocess.run(tmux + ['kill-server'], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    if process is not None:
        try:
            process.wait(timeout=3)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()
    os.close(master)
    if slave is not None:
        os.close(slave)
PY
