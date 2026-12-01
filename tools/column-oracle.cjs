// Run the pinned controller and clipboard tests in a real, isolated Windows browser.
const fs=require('node:fs'),path=require('node:path'),os=require('node:os');
const {pathToFileURL}=require('node:url');
const {spawnSync}=require('node:child_process');
const [root,deps,output]=process.argv.slice(2).map(x=>path.resolve(x));
const tmp=fs.mkdtempSync(path.join(os.tmpdir(),'rscode-column-'));
const source=`
import {CoreNavigationCommands as commands} from './src/vs/editor/browser/coreCommands.ts';
import {EditorOption} from './src/vs/editor/common/config/editorOptions.ts';
import {ViewModel} from './src/vs/editor/common/viewModel/viewModelImpl.ts';
import {Position} from './src/vs/editor/common/core/position.ts';
import {withTestCodeEditor} from './src/vs/editor/test/browser/testCodeEditor.ts';
const data=globalThis.oracle={columns:[],paste:[],copies:[],cut:[],files:[]};
let name='';setup(function(){name=this.currentTest.fullTitle()});
const snap=v=>v.getSelections().map(s=>[v.model.getOffsetAt(s.getSelectionStart()),v.model.getOffsetAt(s.getPosition())]);
for(const id of ['ColumnSelect','CursorColumnSelectLeft','CursorColumnSelectRight','CursorColumnSelectUp','CursorColumnSelectDown','CursorColumnSelectPageUp','CursorColumnSelectPageDown']){
 const command=commands[id],original=command.runCoreEditorCommand;
 command.runCoreEditorCommand=function(v,args){
 const before={...v.getCursorColumnSelectData()},sample={name,id:command.id,args,text:v.model.getValue(),tab:v.cursorConfig.tabSize,page:v.cursorConfig.pageSize,before,wrap:v._lines.wrappingColumn??-1,hidden:v.getHiddenAreas().map(r=>[r.startLineNumber,r.endLineNumber])};
 const result=original.call(this,v,args);data.columns.push({...sample,after:{...v.getCursorColumnSelectData()},selections:snap(v)});return result;};
}
const cut=ViewModel.prototype.cut;
ViewModel.prototype.cut=function(...args){const sample={name,text:this.model.getValue(),eol:this.model.getEOL(),before:snap(this),empty:this.getEditorOption(EditorOption.emptySelectionClipboard)},events=[];
 const listener=this.model.onDidChangeContent(e=>events.push(e.changes.map(c=>[c.rangeOffset,c.rangeLength,c.text])));const result=cut.apply(this,args);listener.dispose();data.cut.push({...sample,after:snap(this),out:this.model.getValue(),events});return result;};
const paste=ViewModel.prototype.paste;
ViewModel.prototype.paste=function(text,onLine,multicursor,source,block){const model=this.model,cfg=this.cursorConfig;
 const sample={name,text:model.getValue(),eol:model.getEOL(),before:snap(this),payload:{text,onLine:!!onLine,multicursor:multicursor??null,block:!!block},tab:cfg.tabSize,spread:cfg.multiCursorPaste==='spread',overtype:cfg.overtypeOnPaste&&cfg.inputMode==='overtype',readOnly:cfg.readOnly};const events=[];
 const listen=model.onDidChangeContent(e=>events.push(e.changes.map(c=>[c.rangeOffset,c.rangeLength,c.text])));
 const result=paste.call(this,text,onLine,multicursor,source,block);listen.dispose();data.paste.push({...sample,out:model.getValue(),after:snap(this),events});return result;};
globalThis.recordCopy=(v,empty,d)=>{data.copies.push({name,text:v.model.getValue(),eol:v.model.getEOL(),selections:snap(v),empty,block:v.getCursorColumnSelectData().isReal,result:{text:d.text,sourceRanges:d.sourceRanges.map(r=>[v.model.getOffsetAt(r.getStartPosition()),v.model.getOffsetAt(r.getEndPosition())]),multi:d.multicursorText,isBlock:d.isBlock,fromEmpty:d.isFromEmptySelection}});};
require('./src/vs/editor/test/browser/controller/cursor.test.ts');
require('./src/vs/editor/test/browser/controller/columnSelectionPaste.test.ts');
require('./src/vs/editor/test/browser/controller/clipboardUtils.test.ts');
suite('rsCode column select projection comparison',()=>{
 test('tabs, wide text, wrapping and page motion',()=>withTestCodeEditor(['中\\talpha beta hello','  😀 gamma','x','\\tlast line'],{wordWrap:'wordWrapColumn',wordWrapColumn:9,wrappingIndent:'same'},(e,v)=>{
 const p=new Position(1,2); commands.ColumnSelect.runCoreEditorCommand(v,{position:p,viewPosition:v.coordinatesConverter.convertModelPositionToViewPosition(p),mouseColumn:3,doColumnSelect:false});
 for(const id of ['CursorColumnSelectRight','CursorColumnSelectDown','CursorColumnSelectPageDown','CursorColumnSelectLeft','CursorColumnSelectPageUp'])commands[id].runCoreEditorCommand(v,{});
 }));
});
`;
async function main(){
 await require(path.join(deps,'esbuild')).build({stdin:{contents:source,resolveDir:root,loader:'ts'},bundle:true,platform:'browser',format:'iife',loader:{'.css':'empty'},outfile:path.join(tmp,'suite.js'),alias:{assert:path.join(deps,'assert/build/assert.js'),sinon:path.join(deps,'sinon/pkg/sinon-esm.js')},nodePaths:[deps],logLevel:'error',tsconfigRaw:{compilerOptions:{experimentalDecorators:true,useDefineForClassFields:false}},plugins:[{name:'observe-copy-data',setup(b){b.onLoad({filter:/clipboardUtils\.test\.ts$/},a=>({contents:fs.readFileSync(a.path,'utf8').replace('return { text: event.text, metadata: event.metadata };','globalThis.oracle.files.push({paths:files.map(file=>getFilePath?.(file)||file.name),text:event.text,metadata:event.metadata});return { text: event.text, metadata: event.metadata };'),loader:'ts',resolveDir:path.dirname(a.path)}));b.onLoad({filter:/node_modules[\\/](?:assert|util)[\\/].*\.js$/},a=>({contents:'var process=require('+JSON.stringify(path.join(deps,'process/browser.js'))+');\n'+fs.readFileSync(a.path,'utf8'),loader:'js',resolveDir:path.dirname(a.path)}));b.onLoad({filter:/[\\/]clipboardUtils\.ts$/},a=>{
 const input=fs.readFileSync(a.path,'utf8');return {contents:input.replace('return dataToCopy;', 'globalThis.recordCopy(viewModel,emptySelectionClipboard,dataToCopy);return dataToCopy;'),loader:'ts',resolveDir:path.dirname(a.path)};
 });}}]});
 const script=pathToFileURL(path.join(deps,'mocha/mocha.js')).href;
 const html='<!doctype html><meta charset=utf-8><pre id="result"></pre><script src="'+script+'"></script><script>window.errors=[];window.onerror=(msg,src,line,col,err)=>errors.push(err?.stack||String(msg));mocha.setup({ui:"tdd",reporter:function(r){r.on("fail",(t,e)=>errors.push(t.fullTitle()+" "+e.stack));}});mocha.grep(/clipboardutils|column select|column.selection paste|(?:Cut line|cutting multiple lines|multiple cursor paste|paste from multiple cursors|Paste line moves)/i);</script><script src="suite.js"></script><script>const run=mocha.run(f=>{document.getElementById("result").textContent=encodeURIComponent(JSON.stringify({failures:f,errors,passed:run.stats.passes,data:window.oracle}));});</script>';
 const bundle=fs.readFileSync(path.join(tmp,'suite.js'),'utf8').replace(/<\/script/gi,'<\\/script');
 fs.writeFileSync(path.join(tmp,'index.html'),html.replace('<script src="suite.js"></script>',()=>'<script>'+bundle+'</script>'));
 const exe=process.env.RSCODE_TEST_BROWSER||[path.join(process.env['ProgramFiles(x86)']||'','Microsoft/Edge/Application/msedge.exe'),path.join(process.env.ProgramFiles||'','Google/Chrome/Application/chrome.exe')].find(p=>fs.existsSync(p));
 if(!exe)throw Error('Set RSCODE_TEST_BROWSER to the local Edge or Chrome executable');
 const result=spawnSync(exe,['--headless','--disable-gpu','--disable-background-networking','--disable-component-update','--disable-sync','--no-first-run','--no-default-browser-check','--disable-extensions','--user-data-dir='+path.join(tmp,'profile'),'--virtual-time-budget=30000','--dump-dom',pathToFileURL(path.join(tmp,'index.html')).href],{encoding:'utf8',windowsHide:true,timeout:60000,maxBuffer:48*1024*1024});
 const captured=result.stdout?.match(/<pre id="result">([^<]+)<\/pre>/);
 if(!captured)throw Error('Browser returned no test result '+(result.error||result.stderr||'').toString().slice(-900));
 const report=JSON.parse(decodeURIComponent(captured[1]));
 if(report.failures||report.errors.length||!report.passed)throw Error(report.errors.slice(0,3).join('\n')||'No passing tests');
 fs.writeFileSync(output,JSON.stringify(report.data)+'\n');
 const resolved=fs.realpathSync(tmp);
 if(path.dirname(resolved)===fs.realpathSync(os.tmpdir())&&path.basename(resolved).startsWith('rscode-column-'))fs.rmSync(resolved,{recursive:true,force:true,maxRetries:4,retryDelay:150});
 console.log(report.passed+' reference tests/contract cases passed; '+Object.entries(report.data).map(([k,v])=>k+' '+v.length).join(', '));
}
main().catch(e=>{console.error(e);process.exitCode=1});

