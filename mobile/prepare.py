# Both shells consume the same local assets. No credentials in the build.
from pathlib import Path
from ipaddress import IPv4Address
import argparse, json, shutil
root = Path(__file__).resolve().parent
web = root / 'web'
parser = argparse.ArgumentParser(description='Configure the mobile build for QR pairing or a fixed IPv4 address.')
mode = parser.add_mutually_exclusive_group()
mode.add_argument('--universal', action='store_true', help='reset this checkout to QR-based gateway selection')
mode.add_argument('--gateway', type=IPv4Address, help='save this gateway locally for subsequent builds')
parser.add_argument('--harmony', action='store_true')
args = parser.parse_args()
local = root / 'gateway.txt'
saved = local.read_text().strip() if local.exists() and not args.universal else ''
ip = str(args.gateway or (IPv4Address(saved) if saved else ''))
print('Mobile build: ' + ('fixed gateway (personal use only)' if ip else 'universal'))
# The shared Rust URL policy embeds these exact bytes with include_str!.
if not local.exists() or local.read_bytes() != ip.encode():
    local.write_bytes(ip.encode())
(web / 'gateway.js').write_bytes(f"const fixedIP = '{ip}';\n".encode())
connect = f'https://{ip}' if ip else 'https:'
forms = f'https://{ip}:*' if ip else 'https:'
config = root / 'src-tauri/tauri.conf.json'
app = json.loads((config.parent / 'tauri.conf.template.json').read_bytes())
app['app']['security']['csp'] = ("default-src 'none'; style-src 'self'; script-src 'self'; "
    f"connect-src {connect}; img-src 'self'; media-src blob:; base-uri 'none'; "
    f"frame-src 'none'; form-action {forms}")
config.write_bytes((json.dumps(app, indent=2)+'\n').encode())
if args.harmony:
    shutil.copytree(web,root/'harmony/entry/src/main/resources/rawfile/dashboard',dirs_exist_ok=True)
