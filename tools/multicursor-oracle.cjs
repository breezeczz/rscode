const fs=require('node:fs'),path=require('node:path'),os=require('node:os');
const {spawnSync}=require('node:child_process');
const [root,deps,output]=process.argv.slice(2).map(s=>path.resolve(s));
const temp=fs.mkdtempSync(path.join(os.tmpdir(),'rscode-multicursor-'));
const source=`
const cases=[];let name='';setup(function(){name=this.currentTest.fullTitle()});
globalThis.recordMulti=(id,editor,args,call,find,controller,mode)=>{
 const model=editor.getModel();const state=()=>editor.getSelections().map(s=>[model.getOffsetAt(s.getSelectionStart()),model.getOffsetAt(s.getPosition())]);
 const session=()=>{const s=controller?.getSession(find);return s?{query:s.searchText,whole:s.wholeWord,matchCase:s.matchCase,takesFind:s.usesFindOptions,disconnected:s.isDisconnectedFromFindController,current:s.currentMatch?[model.getOffsetAt(s.currentMatch.getStartPosition()),model.getOffsetAt(s.currentMatch.getEndPosition())]:null}:null};
 const f=find?.getState();const opts=f?{shown:f.isRevealed,query:f.searchString,matchCase:f.matchCase,whole:f.wholeWord,regex:f.isRegex,scope:f.searchScope?.map(r=>[model.getOffsetAt(r.getStartPosition()),model.getOffsetAt(r.getEndPosition())])}:null;
 const sample={name,id,args,text:model.getValue(),eol:model.getEOL(),before:state(),focused:editor.hasTextFocus(),mode,find:opts,session:session()};
 const result=call();sample.after=state();sample.nextSession=session();cases.push(sample);return result;
};
require('./src/vs/editor/contrib/multicursor/test/browser/multicursor.test.ts');
suiteTeardown(()=>require('node:fs').writeFileSync(process.env.RSCODE_MULTI,JSON.stringify(cases)+'\\n'));
`;
async function main(){await require(path.join(deps,'esbuild')).build({stdin:{contents:source,resolveDir:root,loader:'ts'},bundle:true,platform:'node',format:'cjs',loader:{'.css':'empty'},outfile:path.join(temp,'tests.cjs'),nodePaths:[deps],external:['sinon'],logLevel:'error',tsconfigRaw:{compilerOptions:{experimentalDecorators:true,useDefineForClassFields:false}},plugins:[{name:'observe-multicursor',setup(build){build.onLoad({filter:/[\\/]multicursor\.ts$/},args=>{
 let s=fs.readFileSync(args.path,'utf8');const actions=[...s.matchAll(/registerEditorAction\((\w+)\)/g)].map(x=>x[1]);s+='\nfor(const action of ['+actions.join(',')+']){const original=action.prototype.run;action.prototype.run=function(...args){const e=args[1];return globalThis.recordMulti(this.id,e,args[2],()=>original.apply(this,args),CommonFindController.get(e),MultiCursorSelectionController.get(e),e.getOption(EditorOption.selectedTextMatchMode));}}';return {contents:s,loader:'ts',resolveDir:path.dirname(args.path)};
 });}}]});
 const res=spawnSync(process.execPath,[path.join(deps,'mocha/bin/mocha.js'),'--require',path.join(__dirname,'test-dom.cjs'),'--ui','tdd','--reporter','dot',path.join(temp,'tests.cjs')],{stdio:'inherit',env:{...process.env,NODE_PATH:deps,RSCODE_MULTI:output}});process.exitCode=res.status??1;
}main().catch(e=>{console.error(e);process.exitCode=1});

