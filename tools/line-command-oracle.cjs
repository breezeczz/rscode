const fs=require('node:fs'),path=require('node:path'),os=require('node:os');
const {spawnSync}=require('node:child_process');
const [root,deps,output]=process.argv.slice(2).map(p=>path.resolve(p));
const temp=fs.mkdtempSync(path.join(os.tmpdir(),'rscode-commands-'));
const source=`
const cases=[];let name='';setup(function(){name=this.currentTest.fullTitle()});
const snapshot=(model,selections)=>({text:model.getValue(),cursors:selections.map(s=>[model.getOffsetAt(s.getSelectionStart()),model.getOffsetAt(s.getPosition())])});
globalThis.recordLineCommand=(cmd,model,getSelections,run,config,indent,direct=false)=>{
 const before=snapshot(model,getSelections());
 const changes=[];const listener=model.onDidChangeContent(e=>changes.push(e.changes.map(c=>[c.rangeOffset,c.rangeLength,c.text])));
 const result=run();listener.dispose();
 cases.push({name,cmd,before,after:snapshot(model,getSelections()),changes,direct,eol:model.getEOL(),options:model.getOptions(),config,indent});return result;
};
require('./src/vs/editor/contrib/linesOperations/test/browser/linesOperations.test.ts');
require('./src/vs/editor/contrib/linesOperations/test/browser/sortLinesCommand.test.ts');
require('./src/vs/editor/contrib/linesOperations/test/browser/moveLinesCommand.test.ts');
require('./src/vs/editor/contrib/linesOperations/test/browser/copyLinesCommand.test.ts');
suiteTeardown(()=>require('node:fs').writeFileSync(process.env.RSCODE_COMMAND_FIXTURE,JSON.stringify(cases,(k,v)=>v instanceof RegExp?{source:v.source,flags:v.flags}:v)+'\\n'));
`;
async function main(){
 await require(path.join(deps,'esbuild')).build({stdin:{contents:source,resolveDir:root,loader:'ts'},bundle:true,platform:'node',format:'cjs',loader:{'.css':'empty'},outfile:path.join(temp,'tests.cjs'),nodePaths:[deps],external:['sinon'],logLevel:'warning',tsconfigRaw:{compilerOptions:{experimentalDecorators:true,useDefineForClassFields:false}},plugins:[{name:'observe-commands',setup(build){
 build.onLoad({filter:/[\\/]linesOperations\.ts$/},args=>{
 let s=fs.readFileSync(args.path,'utf8');const actions=[...s.matchAll(/registerEditorAction\((\w+)\)/g)].map(m=>m[1]);
 s+='\nfor(const action of ['+actions.join(',')+']){const run=action.prototype.run;action.prototype.run=function(...args){const editor=args[1];return globalThis.recordLineCommand(this.id,editor.getModel(),()=>editor.getSelections(),()=>run.apply(this,args));}}';return{contents:s,loader:'ts',resolveDir:path.dirname(args.path)};
 });
 build.onLoad({filter:/[\\/]testCommand\.ts$/},args=>{
 let s=fs.readFileSync(args.path,'utf8');s=s.replace("viewModel.executeCommand(command, 'tests');",`const cmd=command.constructor.name;
 const id=cmd==='CopyLinesCommand'?(command._isCopyingDown?'copyLinesDownAction':'copyLinesUpAction'):
 cmd==='MoveLinesCommand'?(command._isMovingDown?'moveLinesDownAction':'moveLinesUpAction'):(command.descending?'sortLinesDescending':'sortLinesAscending');
 globalThis.recordLineCommand('editor.action.'+id,model,()=>viewModel.getSelections(),()=>viewModel.executeCommand(command,'tests'),command._languageConfigurationService?.getLanguageConfiguration(model.getLanguageId()).underlyingConfig,command._autoIndent,true);`);
 return {contents:s,loader:'ts',resolveDir:path.dirname(args.path)};
 });}}]});
 const result=spawnSync(process.execPath,[path.join(deps,'mocha/bin/mocha.js'),'--require',path.join(__dirname,'test-dom.cjs'),'--ui','tdd','--reporter','dot',path.join(temp,'tests.cjs')],{stdio:'inherit',env:{...process.env,NODE_PATH:deps,RSCODE_COMMAND_FIXTURE:output}});process.exitCode=result.status??1;
}
main().catch(e=>{console.error(e);process.exitCode=1});

