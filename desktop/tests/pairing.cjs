// Real Chromium + React; the two DSH owner operations and slot registry are fixtures.
const assert = require('node:assert/strict');
const path = require('node:path');
const { chromium } = require('../../mobile/node_modules/playwright');
const { buildSync } = require('esbuild');
const ui = buildSync({stdin:{contents:`
  window.React = require('react');
  window.createRoot = require('react-dom/client').createRoot;`,resolveDir:__dirname},
  bundle:true,write:false,platform:'browser'}).outputFiles[0].text;
(async()=>{
  const browser = await chromium.launch();
  try {
    const page = await browser.newPage({viewport:{width:900,height:660}});
    page.setDefaultTimeout(4500);
    const errors=[];
    page.on('pageerror',err=>errors.push(err.message));
    await page.addScriptTag({content:ui});
    await page.evaluate(()=>{ window.__ModuleLoader__={load:bundle=>{window.plugin=bundle.factory(()=>window.React)}}; });
    await page.addScriptTag({path:path.join(__dirname,'../plugin/lib/client.js')});
    await page.evaluate(()=>{
      plugin.apply({inject:()=>{throw Error('mounted in browser')}});
      window.dshDesktop={};
      window.answer=[];
      window.list=[{id:'test1',code:'ABCD2345',expiresInMs:30000},{id:'test2',code:'2345JKLM',expiresInMs:30000}];
      window.off=[];
      window.reads=0;
      const ctx={
        inject:(_,cb)=>cb(ctx),
        remoteAccess:{whenAccess:(_,cb)=>{window.off=[...cb()];}},
        remote:{remoteConnection:{
          async pairingRequests(){window.reads++;return {ok:true,value:{requests:window.list,pollIntervalMs:100}};},
          async decidePairing(id,decision){
            answer.push([id,decision]);
            await new Promise(r=>setTimeout(r,60));
            window.list=window.list.filter(r=>r.id!==id);
            return {ok:true,value:decision==='allow'?'approved':'denied'};
          }
        }},
        slots:{inject:(_,cb)=>cb(),register:({name,label},View)=>{
          const el=document.body.appendChild(document.createElement('div'));
          el.dataset.name=name;
          if(label) el.title=label();
          const root=createRoot(el);root.render(React.createElement(View));
          return ()=>root.unmount();
        }}
      };
      plugin.apply(ctx);
    });
    const overlay = page.locator('aside');
    await overlay.getByText('ABCD 2345').waitFor();
    await page.locator('[title="手机连接"]').getByText('2345 JKLM').waitFor();
    const approve = overlay.getByRole('button',{name:'批准 ABCD2345'});
    await approve.evaluate(el=>el.click()); // JS does not constitute user consent
    assert.deepEqual(await page.evaluate(()=>answer),[]);
    await approve.click();
    await overlay.getByText('已批准连接').waitFor();
    await overlay.getByRole('button',{name:'拒绝 2345JKLM'}).click();
    await overlay.getByText('已拒绝连接').waitFor();
    await page.getByText('暂时没有配对申请').waitFor();
    assert.deepEqual(await page.evaluate(()=>answer),[['test1','allow'],['test2','deny']]);
    await page.evaluate(()=>{window.list=[{id:'expire',code:'ZXCV2345',expiresInMs:400}];});
    await page.getByText('刷新').click();
    await overlay.getByText('ZXCV 2345').waitFor();
    await overlay.getByText('ZXCV 2345').waitFor({state:'detached'});
    const reads=await page.evaluate(()=>{off.reverse().forEach(f=>f()); return window.reads});
    await page.waitForTimeout(2100);
    assert.equal(await page.evaluate(()=>window.reads), reads);
    assert.deepEqual(errors,[]);
    console.log('OK: desktop-only, explicit approval, denial, expiry, shared state, disposal');
  } finally { await browser.close(); }
})().catch(e=>{console.error(e);process.exitCode=1;});
