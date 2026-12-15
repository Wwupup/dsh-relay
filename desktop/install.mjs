// Install an isolated, local DSH bundle. No downloads or modification of app.asar.
import fs from 'node:fs';
import path from 'node:path';
import os from 'node:os';
import {randomUUID} from 'node:crypto';
import {fileURLToPath} from 'node:url';
import assert from 'node:assert/strict';

assert(process.argv.length===2 || (process.argv.length===3 && process.argv[2]==='--remove'), 'Usage: node desktop/install.mjs [--remove]');
const remove=process.argv[2]==='--remove';
const profile=path.join(process.env.DSH_HOME || path.join(os.homedir(),'.dsh'),'profiles','desktop');
const win=process.platform==='win32';
assert(win || process.platform==='linux','Only Windows and Linux are supported');
const root=win?path.join(process.env.LOCALAPPDATA,'DSHRelay'):path.join(os.homedir(),'.dsh-relay');
const manifest=path.join(profile,'package.json');
const original=fs.readFileSync(manifest,'utf8');
const pkg=JSON.parse(original);
assert.equal(pkg.name,'dsh-profile-desktop');
assert(Array.isArray(pkg.dsh.profile.bundles));
assert(fs.existsSync(root),'Install the agent first');
const dir=fs.lstatSync(root);
assert(dir.isDirectory() && (win || (dir.uid===process.getuid() && !(dir.mode & 0o077))),'Unsafe agent directory');
if(!win) assert(Buffer.byteLength(path.join(root,'desktop.sock'))<104,'Unix socket path too long');
if(!remove) fs.mkdirSync(path.join(profile,'node_modules'),{recursive:true});
pkg.dependencies ??= {};
const atomic=(file,bytes)=>{
  const tmp=file+'.'+randomUUID()+'.tmp';
  fs.writeFileSync(tmp,bytes,{flag:'wx',mode:fs.statSync(file,{throwIfNoEntry:false})?.mode ?? 0o600});
  fs.renameSync(tmp,file);
};
const bundles = [
  ['plugin', 'dsh-bundle-relay-pairing', []],
  ['remote', 'dsh-bundle-relay-remote', ['lib/compat.js']],
  ['touch', 'dsh-bundle-relay-touch', []]
];
const lock=path.join(profile,'pnpm-lock.yaml');
const old=fs.existsSync(lock)?fs.readFileSync(lock,'utf8'):'';
let next=old;
for (const [folder,name,extra] of bundles) {
  const source=fileURLToPath(new URL(`./${folder}/`,import.meta.url));
  assert.equal(JSON.parse(fs.readFileSync(path.join(source,'package.json'),'utf8')).name,name);
  const target=path.join(root,name);
  const link=path.join(profile,'node_modules',name);
  const spec='link:'+target.replaceAll('\\','/');
  assert(!pkg.dependencies[name] || pkg.dependencies[name]===spec,'Another installation owns this name');
  const linked=fs.lstatSync(link,{throwIfNoEntry:false});
  if(linked) assert(linked.isSymbolicLink() && fs.realpathSync(link)===fs.realpathSync(target),'Unexpected profile link');
  if(remove){
    pkg.dsh.profile.bundles=pkg.dsh.profile.bundles.filter(n=>n!==name);
    delete pkg.dependencies[name];
  } else {
    fs.mkdirSync(path.join(target,'lib'),{recursive:true});
    for(const part of ['package.json','cordis.patch.yml','lib/index.js','lib/client.js',...extra]) {
      const bytes=fs.readFileSync(path.join(source,part));
      const dest=path.join(target,part);
      if(!fs.existsSync(dest)||!fs.readFileSync(dest).equals(bytes)) atomic(dest,bytes);
    }
    if(!linked) fs.symlinkSync(target,link,win?'junction':'dir');
    pkg.dependencies[name]=spec;
    if(!pkg.dsh.profile.bundles.includes(name)) pkg.dsh.profile.bundles.push(name);
  }
  // Keep the pnpm v9 linked importer in sync without reinstalling dependencies.
  const anchor='\n  .:\n    dependencies:\n';
  const entry=`      ${name}:\n        specifier: ${spec}\n        version: ${spec}\n`;
  if(old.startsWith("lockfileVersion: '9.0'") && old.includes(anchor) && !/[#\r\n]/.test(spec)) {
    next=remove?next.replace(entry,''):next.includes(`      ${name}:`)?next:next.replace(anchor,anchor+entry);
  }
}
if(next!==old) atomic(lock,next);
const updated=JSON.stringify(pkg,null,2)+'\n';
assert.equal(fs.readFileSync(manifest,'utf8'),original,'Profile changed concurrently; rerun installation');
if(updated!==original) atomic(manifest,updated);
console.log(remove?'Disabled in Desktop profile':'Installed in Desktop profile');

