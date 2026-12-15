// Exercise the same installer on both hosts without touching the user's profile.
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { randomBytes } from 'node:crypto';
import { join } from 'node:path';
import { tmpdir } from 'node:os';
import assert from 'node:assert/strict';

const tmp = mkdtempSync(join(tmpdir(), 'relay-install-'));
try {
  const input = join(tmp,'fixture.toml');
  const example = readFileSync(new URL('../crates/relay-agent/config.example.toml',import.meta.url),'utf8');
  const config = example.replace(/agent_token = ".*"/,`agent_token = "${randomBytes(32).toString('hex')}"`);
  writeFileSync(input,config,{mode:0o600});
  const env = {...process.env, HOME:tmp, USERPROFILE:tmp, LOCALAPPDATA:tmp};
  const dir = join(tmp,process.platform === 'win32' ? 'DSHRelay' : '.dsh-relay');
  const run = () => execFileSync(process.execPath,['scripts/relay.mjs','install',input,'--web','--no-startup','--bin',process.argv[2]],{env,stdio:'inherit'});
  run();
  run();
  assert(readFileSync(join(dir,'agent.toml'),'utf8') === config);
} finally {
  rmSync(tmp,{recursive:true,force:true});
}
