"""WSL/Linux: run an isolated DSH Web instance, never use a live profile or log its URL."""
import http.client
import os
from pathlib import Path
import shutil
import signal
import socket
import subprocess
import tempfile
import time

root = Path(__file__).resolve().parents[1]
dsh = shutil.which('dsh')
if not dsh:
    raise SystemExit('Install dsh first')
with tempfile.TemporaryDirectory(prefix='relay-web-') as tmp:
    env = {'PATH': os.environ['PATH'], 'HOME': tmp, 'DSH_HOME': tmp + '/.dsh', 'LANG': 'C.UTF-8'}
    subprocess.run([dsh, '--version'], env=env, cwd=tmp, check=True)
    with socket.socket() as sock:
        sock.bind(('127.0.0.1', 0))
        port = sock.getsockname()[1]
    process = subprocess.Popen(
        [dsh, 'web', '--host', '127.0.0.1', '--no-open', '--port', str(port)],
        env=env, cwd=tmp, start_new_session=True, stdin=subprocess.DEVNULL,
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        for _ in range(120):
            if process.poll() is not None:
                raise SystemExit('DSH Web exited during start; verify dsh web --help')
            client = http.client.HTTPConnection('127.0.0.1', port, timeout=2)
            try:
                client.request('GET', '/')
                if client.getresponse().status in (200, 401):
                    break
            except OSError:
                pass
            finally:
                client.close()
            time.sleep(0.25)
        else:
            raise SystemExit('DSH Web start timed out')
        subprocess.run(['cargo', 'test', '--locked', '-p', 'relay-server', 'linux_dsh_web',
                        '--', '--ignored', '--nocapture'], cwd=root, check=True,
                       env={**os.environ, 'DSH_TEST_PORT': str(port)})
    finally:
        if process.poll() is None:
            os.killpg(process.pid, signal.SIGTERM)
            try:
                process.wait(5)
            except subprocess.TimeoutExpired:
                os.killpg(process.pid, signal.SIGKILL)
                process.wait()
