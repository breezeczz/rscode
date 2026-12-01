// Exercise the original tab selection and drop handlers with the real EditorGroupModel and GroupView move/copy methods.
const fs=require('node:fs'),path=require('node:path'),os=require('node:os');
const {spawnSync}=require('node:child_process');
const [root,deps,output]=process.argv.slice(2).map(p=>path.resolve(p));
const temp=fs.mkdtempSync(path.join(os.tmpdir(),'rscode-tab-gestures-'));
const extra=`
test('rsCode tab gesture comparison', async()=>{
 const inputs=Array.from({length:6},()=>input());
 const noop=()=>{};
 const views=[0,1].map(()=>{
   const v=Object.create(EditorGroupView.prototype),m=createEditorGroupModel();
   Object.assign(v,{model:m,titleControl:{moveEditor:noop,pinEditor:noop},_onWillMoveEditor:{fire:noop},focus:noop,
     setSelection:(a,s)=>m.setSelection(a,s),
     doOpenEditor:(e,o)=>m.openEditor(e,{...o,pinned:true,active:true}),
     doCloseEditor:(e,_focus,o)=>m.closeEditor(e,o.context)});
   return v;
 });
 [[0,1,2,3],[4,5]].forEach((editors,g)=>editors.forEach(n=>views[g].model.openEditor(inputs[n],{active:true,pinned:true})));
 views[0].model.stick(inputs[0]);views[1].model.stick(inputs[4]);
 const number=e=>inputs.indexOf(e);
 const snap=()=>views.map(v=>({editors:v.model.editors.map(number),mru:v.model.mru.map(number),selected:v.model.selection.map(number),sticky:v.model.sticky}));
 const data={initial:snap(),steps:[],strip:[]};
 const scroll=new Scrollable({forceIntegerValues:true,smoothScrollDuration:0,scheduleAtNextAnimationFrame:()=>({dispose(){}})});
 const layout=Object.create(MultiEditorTabsControl.prototype),container=document.createElement('div'),active=document.createElement('div');
 Object.assign(layout,{tabsModel:{stickyCount:0,activeEditor:inputs[0]},parent:document.createElement('div'),groupsView:{partOptions:{pinnedTabSizing:'normal'}},
   stickyTabsBackground:document.createElement('div'),getTabAndIndex:()=>[active,0],tabsContainer:container,
   clearConnectedTabClipping:noop,updateConnectedTabClipping:noop,tabsScrollbar:{
     getScrollDimensions:()=>scroll.getScrollDimensions(),getScrollPosition:()=>scroll.getCurrentScrollPosition(),
     setScrollDimensions:v=>scroll.setScrollDimensions(v,false),setScrollPosition:v=>scroll.setScrollPositionNow(v)}});
 for (const [width,total,left,tab,force,delta] of [[280,640,0,100,true,0],[280,640,400,98,true,0],[280,640,400,98,false,-130],[280,640,400,98,true,0],[160,640,15,175,true,0],[100,640,560,80,true,0],[100,640,0,98,false,-800],[180,210,102,108,false,0],[400,210,102,108,false,0]]){
   scroll.setScrollPositionNow({scrollLeft:scroll.getCurrentScrollPosition().scrollLeft+delta});
   const dim=(node,key,value)=>Object.defineProperty(node,key,{configurable:true,value});
   dim(container,'offsetWidth',width);dim(container,'scrollWidth',total);dim(active,'offsetLeft',left);dim(active,'offsetWidth',tab);
   layout.doLayoutTabsNonWrapping({forceRevealActiveTab:force});
   data.strip.push({width,total,left,tab,force,delta,scroll:scroll.getCurrentScrollPosition().scrollLeft});
 }
 scroll.dispose();
 let anchor;
 for(const op of [
   ['ctrl',0,1],['shift',0,3],['ctrl',0,3],['shift',0,0],
   ['drop',0,0,4,false],['ctrl',0,3],['drop',0,1,1,true],
   ['drop',0,1,1,false],['ctrl',1,4],['drop',1,1,3,false]
 ]){
   const [action,g,n,i,copy]=op;
   const view=views[g], ctl=Object.create(MultiEditorTabsControl.prototype);
   if(action==='drop'){
     const dest=views[n], items=view.selectedEditors.map(e=>({identifier:{editor:e,groupId:view.id}}));
     Object.assign(ctl,{groupView:dest,tabsModel:dest.model,updateDropFeedback:noop,groupTransfer:{hasData:()=>false},editorPartsView:{getGroup:()=>view},editorTransfer:{hasData:()=>true,getData:()=>items,clearData:noop}});
     await ctl.onDrop({ctrlKey:copy,preventDefault:noop,stopPropagation:noop},i,{classList:{remove:noop}});
   }else{
     Object.assign(ctl,{groupView:view,tabsModel:view.model});
     if(action==='ctrl'){
       if(view.model.isSelected(inputs[n]))await ctl.unselectEditor(inputs[n]);else{await ctl.selectEditor(inputs[n]);anchor=inputs[n];}
     }else{if(!anchor||!view.model.isSelected(anchor))anchor=view.activeEditor;await ctl.selectEditorsBetween(inputs[n],anchor);}
   }
   data.steps.push({op,after:snap()});
 }
 require('node:fs').writeFileSync(process.env.RSCODE_TAB_GESTURES,JSON.stringify(data)+'\\n');
});
`;
async function main(){
 const bundle=path.join(temp,'tabs.cjs');
 await require(path.join(deps,'esbuild')).build({stdin:{contents:"require('./src/vs/workbench/test/browser/parts/editor/editorGroupModel.test.ts')",resolveDir:root,loader:'ts'},bundle:true,platform:'node',format:'cjs',loader:{'.css':'empty','.svg':'text','.ttf':'empty','.woff':'empty'},outfile:bundle,nodePaths:[deps],external:['sinon'],logLevel:'error',tsconfigRaw:{compilerOptions:{experimentalDecorators:true,useDefineForClassFields:false}},plugins:[{name:'tab-gestures',setup(b){
  b.onLoad({filter:/[\\/]editorGroupModel\.test\.ts$/},a=>{
   const prefix="import { Scrollable } from '../../../../../base/common/scrollable.js';\nimport { EditorGroupView } from '../../../../browser/parts/editor/editorGroupView.js';\nimport { MultiEditorTabsControl } from '../../../../browser/parts/editor/multiEditorTabsControl.js';\n";
   const text=fs.readFileSync(a.path,'utf8'),marker="test('Clone Group'";
   if(!text.includes(marker))throw Error('Pinned group suite changed');
   return {contents:prefix+text.replace(marker,extra+marker),loader:'ts',resolveDir:path.dirname(a.path)};
  });
 }}]});
 const result=spawnSync(process.execPath,[path.join(deps,'mocha/bin/mocha.js'),'--require',path.join(__dirname,'test-dom.cjs'),'--ui','tdd','--grep','rsCode tab gesture comparison',bundle],{stdio:'inherit',env:{...process.env,NODE_PATH:deps,RSCODE_TAB_GESTURES:output}});
 if(result.status!==0)throw Error('Tab controller comparison failed');
 fs.unlinkSync(bundle);fs.rmdirSync(temp);
}
main().catch(e=>{console.error(e);process.exitCode=1;});
