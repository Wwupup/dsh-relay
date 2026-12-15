# Both shells consume the same local assets. No credentials in the build.
from pathlib import Path
from ipaddress import IPv4Address
import argparse, json, shutil
root = Path(__file__).resolve().parent
web = root / 'web'
parser = argparse.ArgumentParser(description='Configure the mobile build for a single relay IPv4 address.')
parser.add_argument('--gateway', type=IPv4Address, help='save this gateway locally for subsequent builds')
parser.add_argument('--harmony', action='store_true')
args = parser.parse_args()
local = root / 'gateway.txt'
if not args.gateway and not local.exists():
    parser.error('Configure once with: python mobile/prepare.py --gateway YOUR_SERVER_IPV4')
ip = str(args.gateway or IPv4Address(local.read_text().strip()))
# The shared Rust URL policy embeds these exact bytes with include_str!.
if not local.exists() or local.read_bytes() != ip.encode():
    local.write_bytes(ip.encode())
(web / 'gateway.js').write_bytes(f"const gateway = 'https://{ip}';\n".encode())
config = root / 'src-tauri/tauri.conf.json'
app = json.loads((config.parent / 'tauri.conf.template.json').read_bytes())
app['app']['security']['csp'] = ("default-src 'none'; style-src 'self'; script-src 'self'; "
    f"connect-src https://{ip}; img-src 'self'; media-src blob:; base-uri 'none'; "
    f"frame-src 'none'; form-action https://{ip}:*")
config.write_bytes((json.dumps(app, indent=2)+'\n').encode())
if args.harmony:
    shutil.copytree(web,root/'harmony/entry/src/main/resources/rawfile/dashboard',dirs_exist_ok=True)
