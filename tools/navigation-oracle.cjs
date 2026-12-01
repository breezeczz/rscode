const fs=require('node:fs'),path=require('node:path'),os=require('node:os');
const {spawnSync}=require('node:child_process');
const [root,deps,output]=process.argv.slice(2).map(p=>path.resolve(p));
const temp=fs.mkdtempSync(path.join(os.tmpdir(),'rscode-navigation-'));
const source=`
import {CoreNavigationCommands} from './src/vs/editor/browser/coreCommands.ts';
import {EditorOption} from './src/vs/editor/common/config/editorOptions.ts';
import {Position} from './src/vs/editor/common/core/position.ts';
const cases=[];let name='';setup(function(){name=this.currentTest.fullTitle()});
const snap=v=>v.getCursorStates().map(c=>({anchor:v.model.getOffsetAt(c.modelState.selection.getSelectionStart()),active:v.model.getOffsetAt(c.modelState.position),preferred:c.modelState.leftoverVisibleColumns,viewPreferred:c.viewState.leftoverVisibleColumns,view:[c.viewState.position.lineNumber,c.viewState.position.column]}));
for(const command of Object.values(CoreNavigationCommands)){if(typeof command?.runCoreEditorCommand!=='function')continue;
 const run=command.runCoreEditorCommand;command.runCoreEditorCommand=function(v,args){
 const view=v.getCompletelyVisibleViewRange();
 const rows=Array.from({length:v.getLineCount()},(_,i)=>{const l=i+1, min=v.getLineMinColumn(l),max=v.getLineMaxColumn(l),convert=col=>v.model.getOffsetAt(v.coordinatesConverter.convertViewPositionToModelPosition(new Position(l,col)));return [min,max,convert(min),convert(max)];});
 const sample={name,id:this.id,args,before:snap(v),wrap:v._lines.wrappingColumn??-1,indent:v._lines.wrappingIndent??1,hidden:v.getHiddenAreas().map(r=>[r.startLineNumber,r.endLineNumber]),text:v.model.getValue(),eol:v.model.getEOL(),rows,viewport:[view.startLineNumber,view.endLineNumber],tab:v.cursorConfig.tabSize,stickyTabStops:v.cursorConfig.stickyTabStops,stopCount:v.cursorConfig.pageSize};
 const result=run.call(this,v,args);cases.push({...sample,after:snap(v)});return result;};
}
require('./src/vs/editor/test/browser/controller/cursorMoveCommand.test.ts');
suiteTeardown(()=>require('node:fs').writeFileSync(process.env.RSCODE_NAV,JSON.stringify(cases)+'\\n'));
`;
require(path.join(deps,'esbuild')).buildSync({stdin:{contents:source,resolveDir:root,loader:'ts'},bundle:true,format:'cjs',platform:'node',loader:{'.css':'empty'},outfile:path.join(temp,'tests.cjs'),external:['sinon'],nodePaths:[deps],logLevel:'error',tsconfigRaw:{compilerOptions:{experimentalDecorators:true,useDefineForClassFields:false}}});
const res=spawnSync(process.execPath,[path.join(deps,'mocha/bin/mocha.js'),'--require',path.join(__dirname,'test-dom.cjs'),'--ui','tdd','--reporter','dot',path.join(temp,'tests.cjs')],{stdio:'inherit',env:{...process.env,NODE_PATH:deps,RSCODE_NAV:output}});process.exitCode=res.status??1;

