const fs=require('node:fs'),path=require('node:path'),os=require('node:os');
const {spawnSync}=require('node:child_process');
const [root,deps,output]=process.argv.slice(2).map(p=>path.resolve(p));
const temp=fs.mkdtempSync(path.join(os.tmpdir(),'rscode-comments-'));
const source=`
import {BlockCommentCommand} from './src/vs/editor/contrib/comment/browser/blockCommentCommand.ts';
import {LineCommentCommand} from './src/vs/editor/contrib/comment/browser/lineCommentCommand.ts';
const data={commands:[],normalize:[],preflight:[]};let name='';setup(function(){name=this.currentTest.fullTitle()});
const orig=LineCommentCommand._normalizeInsertionPoint;
LineCommentCommand._normalizeInsertionPoint=function(model,lines,start,size){
 const text=lines.map((_,i)=>model.getLineContent(start+i));const before=structuredClone(lines);
 const r=orig.call(this,model,lines,start,size);data.normalize.push({name,text,before,size,after:structuredClone(lines)});return r;};
const analyze=LineCommentCommand._analyzeLines;
LineCommentCommand._analyzeLines=function(type,space,model,lines,start,empty,first,service,lang){
 const text=lines.map((_,i)=>model.getLineContent(start+i));const before=structuredClone(lines);const cfg=service.getLanguageConfiguration(lang).comments;
 const r=analyze.call(this,type,space,model,lines,start,empty,first,service,lang);
 data.preflight.push({name,text,type,space,empty,first,noIndent:!!cfg?.lineCommentNoIndent,before,result:structuredClone(r)});return r;};
globalThis.runComment=(m,v,command,run)=>{
 const range=v.getSelection();const b=command instanceof BlockCommentCommand;const cfg=command.languageConfigurationService.getLanguageConfiguration(m.getLanguageIdAtPosition(range.startLineNumber,b?range.startColumn:1)).comments;
 const selection=()=>{const s=v.getSelection();return [m.getOffsetAt(s.getSelectionStart()),m.getOffsetAt(s.getPosition())]};
 const sample={name,block:b,type:command._type??0,spaces:command._insertSpace,ignoreEmpty:!!command._ignoreEmptyLines,ignoreFirst:!!command._ignoreFirstLine,indent:command._indentSize??4,config:cfg??{},text:m.getValue(),eol:m.getEOL(),before:selection()};
 const changes=[];const l=m.onDidChangeContent(e=>changes.push(e.changes.map(c=>[c.rangeOffset,c.rangeLength,c.text])));
 run();l.dispose();data.commands.push({...sample,after:selection(),out:m.getValue(),changes});
};
require('./src/vs/editor/contrib/comment/test/browser/lineCommentCommand.test.ts');
require('./src/vs/editor/contrib/comment/test/browser/blockCommentCommand.test.ts');
suiteTeardown(()=>require('node:fs').writeFileSync(process.env.RSCODE_COMMENTS,JSON.stringify(data)+'\\n'));
`;
async function main(){await require(path.join(deps,'esbuild')).build({stdin:{contents:source,resolveDir:root,loader:'ts'},bundle:true,format:'cjs',platform:'node',loader:{'.css':'empty'},outfile:path.join(temp,'tests.cjs'),external:['sinon'],nodePaths:[deps],logLevel:'error',tsconfigRaw:{compilerOptions:{experimentalDecorators:true,useDefineForClassFields:false}},plugins:[{name:'observe-comment-command',setup(build){build.onLoad({filter:/[\\/]testCommand\.ts$/},args=>({contents:fs.readFileSync(args.path,'utf8').replace("viewModel.executeCommand(command, 'tests');","globalThis.runComment(model,viewModel,command,()=>viewModel.executeCommand(command,'tests'));"),loader:'ts',resolveDir:path.dirname(args.path)}));}}]});
 const res=spawnSync(process.execPath,[path.join(deps,'mocha/bin/mocha.js'),'--require',path.join(__dirname,'test-dom.cjs'),'--ui','tdd','--reporter','dot',path.join(temp,'tests.cjs')],{stdio:'inherit',env:{...process.env,NODE_PATH:deps,RSCODE_COMMENTS:output}});process.exitCode=res.status??1;
}main().catch(e=>{console.error(e);process.exitCode=1});

