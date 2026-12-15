// Chromium test of the DSH Host index rows and directory-flow contract.
const assert = require('node:assert/strict');
const path = require('node:path');
const {chromium} = require('../../mobile/node_modules/playwright');
const {buildSync} = require('esbuild');
const ui = buildSync({stdin:{contents:`window.React=require('react');
  window.createRoot=require('react-dom/client').createRoot`,resolveDir:__dirname},
  bundle:true,write:false,platform:'browser'}).outputFiles[0].text;
(async()=>{
  const host = await import('../remote/lib/index.js');
  const rows=[];
  host.apply({on:(event,cb)=>{assert.equal(event,'webserver/index-inject'); cb(rows);}});
  const browser = await chromium.launch();
  try {
    const page=await browser.newPage({viewport:{width:360,height:690},hasTouch:true});
    page.setDefaultTimeout(4000);
    const errors=[];
    page.on('pageerror',err=>errors.push(err.message));
    await page.route('**/*', route=>route.fulfill({contentType:'text/html',body:'<!doctype html><head></head><body></body>'}));
    for (const [url,backend,desktop,expected] of [
      ['http://127.0.0.1/','native',false,'native'],['https://host.test/','native',true,'native'],
      ['https://host.test/','browse',false,'browse'],['https://host.test/','native',false,'relay']]) {
      await page.goto(url);
      await page.evaluate(({desktop,backend,rows})=>{
        if(desktop)window.dshDesktop={};
        if(backend==='native') {
          delete AbortSignal.any; delete Promise.withResolvers;
          CSS.supports=()=>false;
        }
        window.originalAny=AbortSignal.any;
        const run=where=>rows.filter(row=>row.placement===where).forEach(({text})=>{
          const script=document.createElement('script'); script.textContent=text; document[where].append(script);
        });
        run('head'); window.__DSH_DIRECTORY_PICKER_BACKEND__={kind:backend}; run('body');
      },{desktop,backend,rows});
      assert.equal(await page.evaluate(()=>__DSH_DIRECTORY_PICKER_BACKEND__.kind),expected);
      if(expected!=='relay') assert.equal(await page.evaluate(()=>AbortSignal.any===originalAny),true);
    }
    assert.deepEqual(await page.evaluate(async()=>{
      const {promise,resolve}=Promise.withResolvers();
      const a=new AbortController(), b=new AbortController();
      const joint=AbortSignal.any([a.signal,b.signal]);
      joint.addEventListener('abort',()=>resolve(joint.reason));
      b.abort('cancelled'); a.abort('first');
      return [await promise,AbortSignal.any([a.signal,b.signal]).reason,AbortSignal.any([]).aborted];
    }),['cancelled','first',false]);
    await page.evaluate(()=>{
      const card=document.body.appendChild(document.createElement('div'));
      card.dataset.anchorSide='bottom';card.dataset.anchorAlign='start';
      card.style.cssText='top:100%;height:1000px;width:550px';card.textContent='选择工作区';
    });
    const rect=await page.locator('[data-anchor-side]').boundingBox();
    assert(rect.y>=0 && rect.y+rect.height<=690 && rect.x>=0 && rect.x+rect.width<=360);
    await page.addScriptTag({content:ui});
    await page.evaluate(()=>{
      document.querySelector('[data-anchor-side]').remove();
      window.__ModuleLoader__={load:bundle=>{window.plugin=bundle.factory(()=>React)}};
    });
    await page.addScriptTag({path:path.join(__dirname,'../remote/lib/client.js')});
    await page.evaluate(()=>{
      window.slots=new Map();window.picks=[];
      const root=createRoot(document.body.appendChild(document.createElement('div')));
      plugin.apply({
        remoteAccess:{whenAccess:(gate,cb)=>{if(gate==='directoryPicker/pick')window.allow=()=>[...cb()]}},
        slots:{inject:(_,cb)=>cb(),register:({name},Flow)=>{
          slots.set(name,Flow);return ()=>slots.delete(name);
        }}
      });
      window.draw=(open,busy=false)=>root.render(React.createElement(slots.get('workspace.picker.directoryFlow'),{
        open,busy,onCancel:()=>draw(false),onPicked:value=>{picks.push(value);draw(true,true);}
      }));
    });
    assert.equal(await page.evaluate(()=>slots.size),0);
    assert.equal(await page.evaluate(()=>{window.off=allow();draw(true);return slots.size;}),3);
    const input=page.getByLabel('电脑文件夹路径');
    const add=page.getByRole('button',{name:'添加',exact:true});
    for(const value of ['x:relative','\\\\server\\share','//server/share','../foo']){
      await input.fill(value); assert(await add.isDisabled());
    }
    await input.fill('/home/user/my project'); assert(await add.isEnabled());
    await page.getByText('取消').tap();
    await input.waitFor({state:'detached'});
    await page.evaluate(()=>draw(true));
    await input.fill(' E:\\projects\\demo ');await add.tap();
    await page.getByText('正在添加…').waitFor();
    assert(await input.isDisabled());
    assert.deepEqual(await page.evaluate(()=>picks),['E:\\projects\\demo']);
    assert.equal(await page.evaluate(()=>{off.forEach(f=>f()); return slots.size;}),0);
    assert.deepEqual(errors,[]);
    console.log('OK: boot guards, stream primitives, menu bounds, gated mobile dialog, cancellation and path adoption');
  } finally {await browser.close();}
})().catch(err=>{console.error(err);process.exitCode=1;});
