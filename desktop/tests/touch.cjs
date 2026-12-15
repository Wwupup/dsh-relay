// Run with DSH_TOUCH_TEST=1 cargo test -p relay-server mobile_browser -- --ignored
// Uses a test-only SessionFace over the real relay + Agent. No real DSH accounts.
const assert = require('node:assert/strict');
const path = require('node:path');
const {buildSync} = require('esbuild');
module.exports = async function testTouch(page) {
  assert.equal(page.url(),'https://192.0.2.111/');
  const script = buildSync({stdin:{contents:`window.React=require('react');
    window.createRoot=require('react-dom/client').createRoot`,resolveDir:__dirname},
    bundle:true,write:false,platform:'browser'}).outputFiles[0].text;
  await page.addScriptTag({content:script});
  await page.evaluate(()=>{
    window.__ModuleLoader__={load:bundle=>{window.touch=bundle.factory(()=>React)}};
  });
  await page.addScriptTag({path:path.join(__dirname,'../touch/lib/client.js')});
  await page.evaluate(()=>{
    window.test={calls:0,focus:0,native:0,refreshes:0,allowed:true,running:true,turn:1,mode:'lost-push'};
    const h=React.createElement;
    const listeners=new Set();
    const binding={session:{
      getSnapshot:()=>({running:test.running,removed:false}),
      subscribe:fn=>{listeners.add(fn);return ()=>listeners.delete(fn)},
      async cancel(){
        test.calls++;
        if(test.mode==='rejected')return {ok:false};
        if(test.mode==='offline')throw Error('disconnected');
        if(test.mode==='hanging')return new Promise(()=>{});
        const rpcId=crypto.randomUUID();
        const res=await fetch('api/session/cancel',{method:'POST',headers:{'content-type':'application/json'},
          body:JSON.stringify({type:'client-request',rpcId,method:'session/cancel',payload:{args:{request:{sessionId:'touch-test'}}}})});
        const data=await res.json();
        if(data.rpcId!==rpcId) throw Error('wrong response');
        if(test.mode==='next') test.turn++;
        return data.result;
      }
    }};
    window.push=running=>{test.running=running;for(const cb of listeners)cb()};
    const root=createRoot(document.body.appendChild(document.createElement('main')));
    window.dshDesktop={};touch.apply({effect(){throw Error('installed in desktop')}});delete window.dshDesktop;
    touch.apply({
      effect:fn=>{window.dispose=fn()},locale:{bind:()=>()=> '停止生成'},
      uiConversation:{binding:()=>({openTurn:{getSnapshot:()=>test.turn}})},
      sessions:{binding:id=>id==='touch-test'?binding:undefined,
        async refresh(){test.refreshes++;if(test.mode==='lost-push')push(false);}},
      remoteAccess:{source:(kind,id,method)=>({getSnapshot:()=>kind==='session'&&id==='touch-test'&&method==='session/cancel'&&test.allowed})},
      slots:{inject:(_,cb)=>cb(),register:({inject},Notice)=>{
        const props=inject('touch-test');
        root.render(h('div',{'data-conversation-session':'touch-test',style:{paddingTop:150}},
          h('div',{'data-composer-card':'',style:{position:'relative'}},
            h('div',{'data-composer-overlay':''},h(Notice,props)),
            h('button',{'aria-label':'停止生成',onMouseDown:()=>test.focus++,onClick:()=>test.native++,
              style:{width:48,height:48}},h('svg',{width:16,height:16},h('rect',{width:12,height:12}))),
            h('button',{'aria-label':'发送消息',onClick:()=>test.native++},'Send')),
          h('button',{'aria-label':'NodeJS 诊断与 Host CPU 采样'},'Debug')));
      }}
    });
    window.cleanup=()=>{root.unmount();dispose();return listeners.size};
  });
  const stop=page.getByRole('button',{name:'停止生成'});
  await stop.waitFor();
  assert(!await page.locator('[aria-label^="NodeJS"]').isVisible());
  assert.equal(await stop.evaluate(e=>getComputedStyle(e).webkitTapHighlightColor),'rgba(0, 0, 0, 0)');
  await stop.tap();
  await page.getByText('电脑已收到，等待当前轮结束…').waitFor();
  await stop.tap();
  await page.getByText('当前会话已停止运行').waitFor();
  assert.deepEqual(await page.evaluate(()=>[test.calls,test.native,test.focus,test.refreshes]),[1,0,0,1]);
  await page.evaluate(()=>{push(true);test.allowed=false});
  await stop.tap();
  await page.getByText('没有停止此会话的权限').waitFor();
  await page.getByRole('button',{name:'发送消息'}).tap();
  assert.deepEqual(await page.evaluate(()=>[test.calls,test.native]),[1,1]);
  await page.evaluate(()=>{test.allowed=true;test.mode='rejected'});
  await stop.tap();await page.getByText('停止未获确认，请检查连接或会话权限').waitFor();
  await page.evaluate(()=>{test.mode='offline'});
  await stop.tap();await page.getByText('未确认停止，请检查连接').waitFor();
  await page.evaluate(()=>{test.mode='next'});
  await stop.tap();await page.getByText('已进入下一轮，未停止新任务').waitFor();
  await page.evaluate(()=>{test.mode='hanging'});
  await stop.tap();await page.getByText('正在请求停止…').waitFor();
  await page.evaluate(()=>push(false));await page.getByText('当前会话已停止运行').waitFor();
  // A gesture starting on one turn must not stop the next turn, nor act on a
  // primary button that turned into Send between pointerdown and click.
  await page.evaluate(()=>push(true));
  const box=await stop.boundingBox();
  await page.mouse.move(box.x+20,box.y+20);await page.mouse.down();
  await page.evaluate(()=>test.turn++);await page.mouse.up();
  await page.getByText('当前轮已变化，请重新确认').waitFor();
  await page.mouse.down();
  await stop.evaluate(el=>el.setAttribute('aria-label','发送消息'));
  await page.mouse.up();
  await page.locator('button:has(svg)').evaluate(el=>el.setAttribute('aria-label','停止生成'));
  assert.deepEqual(await page.evaluate(()=>[test.calls,test.native,test.focus]),[5,1,0]);
  // No automatic retry, even if the network request never resolves.
  await stop.tap();
  await page.getByText('尚未确认停止，请检查电脑状态或重新连接').waitFor({timeout:14500});
  assert.deepEqual(await page.evaluate(()=>[test.calls,test.native,test.focus,cleanup()]),[6,1,0,0]);
  console.log('OK: touch stop, relay POST, missed push recovery, access, deduplication, failure and next turn');
};
