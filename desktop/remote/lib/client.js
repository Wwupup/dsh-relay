window.__ModuleLoader__.load({
  id:'dsh-bundle-relay-remote',
  factory:require => {
    'use strict';
    const React = require('react');
    const h = React.createElement;
    const button = {font:'inherit',padding:'11px 16px',border:0,borderRadius:12,cursor:'pointer'};
    function DirectoryDialog({busy,onPicked,onCancel}) {
      const ref = React.useRef(null);
      const [path,setPath] = React.useState('');
      // Only absolute local paths. No UNC shares, device paths or drive-relative paths.
      const value = path.trim();
      const valid = /^(?:[a-z]:[\\/]|\/(?![\\/]))/i.test(value) && !/[\x00-\x1f]/.test(value);
      React.useLayoutEffect(() => {
        const el = ref.current;
        el.showModal();
        return () => el.close();
      },[]);
      return h('dialog',{ref,'aria-label':'添加工作区',
        onCancel:e=>{e.preventDefault(); if (!busy) onCancel();},
        style:{position:'fixed',inset:0,margin:'auto',border:0,borderRadius:18,boxSizing:'border-box',
          padding:20,width:'min(400px, 92vw)',maxHeight:'92dvh',overflowY:'auto',fontSize:15,lineHeight:1.5,
          background:'Canvas',color:'CanvasText',colorScheme:'light dark',boxShadow:'0 12px 60px #0004'}},
        h('form',{onSubmit:e=>{e.preventDefault(); if (valid && !busy) onPicked(value);}},
          h('strong',{style:{fontSize:18}},'添加工作区'),
          h('p',{style:{margin:'10px 0'}},'输入电脑上已有文件夹的完整路径。'),
          h('input',{'aria-label':'电脑文件夹路径',autoComplete:'off',autoCapitalize:'none',spellCheck:false,
            placeholder:'E:\\demo 或 /home/me/demo',value:path,disabled:busy,onChange:e=>setPath(e.target.value),
            style:{display:'block',width:'100%',boxSizing:'border-box',padding:12,border:'1px solid #8793ad88',
              borderRadius:10,background:'transparent',color:'inherit',fontSize:16}}),
          value && !valid && h('div',{role:'alert'},'请使用本机绝对路径'),
          h('div',{style:{display:'flex',justifyContent:'end',gap:10,marginTop:16}},
            h('button',{type:'button',disabled:busy,onClick:onCancel,style:{...button,background:'#8793ad26',color:'inherit'}},'取消'),
            h('button',{type:'submit',disabled:busy||!valid,style:{...button,background:'#3659df',color:'white',opacity:busy||!valid?0.45:1}},busy?'正在添加…':'添加'))));
    }
    function Flow(props) { return props.open ? h(DirectoryDialog,props) : null; }
    return {
      inject:['slots','remoteAccess'],
      apply(ctx) {
        if ('dshDesktop' in globalThis || globalThis.__DSH_DIRECTORY_PICKER_BACKEND__?.kind !== 'relay') return;
        ctx.remoteAccess.whenAccess('directoryPicker/pick', function* () {
          for (const name of ['conversation.hero.workspace.directoryFlow','sidebar.workspaces.directoryFlow','workspace.picker.directoryFlow']) {
            yield ctx.slots.inject(name, () => ctx.slots.register({name}, Flow));
          }
        });
      }
    };
  },
  meta:()=>({})
});
