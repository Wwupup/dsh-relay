// Run in a disposable home. Never touch a real service, profile, or SSH gateway.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import {pathToFileURL,fileURLToPath} from 'node:url';
import {spawnSync} from 'node:child_process';
import {setTimeout as sleep} from 'node:timers/promises';
import {connect} from 'node:net';
import {once} from 'node:events';
import {randomBytes} from 'node:crypto';

const root = fileURLToPath(new URL('../../',import.meta.url));
const win = process.platform==='win32';
const tmp = fs.mkdtempSync(path.join(os.tmpdir(),'dsh test-'));
const home = path.join(tmp,'home');
const dir = path.join(home,win?'DSHRelay':'.dsh-relay');
Object.assign(process.env,{HOME:home,LOCALAPPDATA:home,DSH_HOME:path.join(tmp,'dsh')});
const profile = path.join(process.env.DSH_HOME,'profiles/desktop');
const manifest = path.join(profile,'package.json');
const input = path.join(tmp,'agent-demo.toml');
const original = {name:'dsh-profile-desktop', dsh:{profile:{bundles:['other']}}, dependencies:{other:'1'}};
const sample = `gateway = "203.0.113.10"\ndevice = "demo"\nagent_token = "${randomBytes(32).toString('hex')}"\ndsh_port = 8080\ndesktop = false\n`;
function invoke(script,args=[],fail=false) {
  const result=spawnSync(process.execPath,[path.join(root,script),...args],{encoding:'utf8',timeout:20000});
  if (result.error) throw result.error;
  assert.equal(result.status===0,!fail,result.stderr);
  assert(!result.stderr.includes(sample.split('"')[5]));
}
const args=['install',input,'--no-startup','--bin',path.resolve(process.argv[2])];
const cli='scripts/relay.mjs';
try {
  fs.mkdirSync(profile,{recursive:true});
  fs.writeFileSync(manifest, JSON.stringify(original));
  fs.writeFileSync(input, sample.replace('8080','0'));
  invoke(cli,args,true);
  assert(!fs.existsSync(path.join(dir,'agent.toml')));
  fs.writeFileSync(input,sample);
  invoke(cli,args); invoke(cli,args);
  const installed=JSON.parse(fs.readFileSync(manifest));
  assert.equal(installed.dsh.profile.bundles.length,4);
  const file=path.join(dir,'agent.toml');
  assert.equal(fs.readFileSync(file,'utf8'),sample.replace('false','true'));
  fs.writeFileSync(input,sample.replace('8080','8888'));
  invoke(cli,args,true);
  assert.equal(fs.readFileSync(file,'utf8'),sample.replace('false','true'));
  if(!win) {
    assert.equal(fs.statSync(dir).mode&0o777,0o700);
    assert.equal(fs.statSync(file).mode&0o777,0o600);
  }
  const modulePath=path.join(profile,'node_modules/dsh-bundle-relay-pairing/lib/index.js');
  const {apply}=await import(pathToFileURL(modulePath));
  const endpoint=path.join(dir,win?'desktop.endpoint':'desktop.sock');
  let dispose;
  const boot=(port,host='127.0.0.1')=>apply({webServer:{port,getOrigin:()=>`http://${host}:${port}`},effect:fn=>{dispose=fn()}});
  boot(1234,'0.0.0.0');assert.equal(dispose,undefined);
  for (const port of [5555,5556]) {
    boot(port);
    if(win) {
      assert(fs.readFileSync(endpoint,'utf8').startsWith(`${port} ${process.pid} `));
      dispose();
    } else {
      for(let i=0;i<50 && !fs.existsSync(endpoint);i++) await sleep(10);
      const client=connect(endpoint);
      const [data]=await once(client,'data');
      assert.equal(data.readUInt16BE(),port);
      const closed=once(client,'end');dispose();await closed;
    }
    assert(!fs.existsSync(endpoint));
  }
  invoke('desktop/install.mjs',['--remove']);
  assert.deepEqual(JSON.parse(fs.readFileSync(manifest)),original);
  const webHome=path.join(tmp,'web');
  Object.assign(process.env,{HOME:webHome,LOCALAPPDATA:webHome,DSH_HOME:path.join(tmp,'missing')});
  invoke(cli,[...args,'--web']);
  assert.equal(fs.readFileSync(path.join(webHome,win?'DSHRelay':'.dsh-relay','agent.toml'),'utf8'),sample.replace('8080','8888'));
  console.log(`OK: ${process.platform} install, permissions, duplicate, conflict, endpoint lifecycle, remove, web mode`);
} finally {
  assert.equal(path.dirname(fs.realpathSync(tmp)),fs.realpathSync(os.tmpdir()));
  fs.rmSync(tmp,{force:true,recursive:true});
}
