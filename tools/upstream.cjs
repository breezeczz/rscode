// Run against an extracted checkout of microsoft/vscode @ 661626d0.
// Usage: node tools/upstream.cjs <checkout> <test-tool node_modules> [fixture-output]
const fs = require('node:fs');
const path = require('node:path');
const os = require('node:os');
const { spawnSync } = require('node:child_process');
const [root, dependencies, output] = process.argv.slice(2).map(p => path.resolve(p));
const esbuild = require(path.join(dependencies,'esbuild'));
const common='src/vs/editor/common/';
const test='src/vs/editor/test/common/';
const tmp=fs.mkdtempSync(path.join(os.tmpdir(),'rscode-upstream-'));
const tree=common+'model/pieceTreeTextBuffer/pieceTreeBase.ts';
const source = `
import {PieceTreeBase} from './${tree}';
import {Range} from './${common}core/range.ts';
import {Position} from './${common}core/position.ts';
let seed=0x661626d0;
Math.random=()=>{seed=(Math.imul(seed,1664525)+1013904223)>>>0;return seed/4294967296;};
const searchCases=[];
import {TextModelSearch} from './${common}model/textModelSearch.ts';
const find=TextModelSearch.findMatches;
TextModelSearch.findMatches=function(model,params,range,capture,limit) {
 const result=find.call(this,model,params,range,capture,limit);
 if (model.getValueLength()<3000) {
 const off=p=>model.getOffsetAt(p);
 searchCases.push({name:running,text:model.getValue(),query:params.searchString,regex:params.isRegex,word:params.wordSeparators!==null,case:params.matchCase,scope:[off(range.getStartPosition()),off(range.getEndPosition())],limit,
 hits:result.map(m=>[off(m.range.getStartPosition()),off(m.range.getEndPosition())])});
 }
 return result;
};
import {parseReplaceString} from './${common}../contrib/find/browser/replacePattern.ts';
import {getLanguageService} from 'vscode-json-languageservice';
import {TextDocument} from 'vscode-languageserver-textdocument';
const replacements=[];
for(const pattern of ['hello','$0','$&','$$','$1','$10','$99','$100','A-$2_$1','\\\\t$1','\\\\u$2','\\\\U$1','\\\\l$1','\\\\L$1','hello-world','next_token']){
 for(const groups of [['A-B','A','B'],['sOME_word','sOME','word'],['😀好','😀']]){
 for(const preserve of [false,true])replacements.push({pattern,groups,preserve,result:parseReplaceString(pattern).buildReplaceString(groups,preserve)});
 }}
const formatter=getLanguageService({});const jsonCases=[];
for(const text of ['{"x":[true,null,{}],"x":1.000}', ' [1, 2, [3]] ', '{}\\r\\n','    {"e":"😀","n":9e99}', '{"a":"\\\\u4e2d","b":-0.00}', '{\\r\\n"one":[], "two": {}\\r\\n}']){
 const d=TextDocument.create('file:///test.json','json',1,text);
 const edits=formatter.format(d,{start:d.positionAt(0),end:d.positionAt(text.length)},{tabSize:4,insertSpaces:true});
 jsonCases.push({text,edits:edits.map(e=>[d.offsetAt(e.range.start),d.offsetAt(e.range.end),e.newText]),result:TextDocument.applyEdits(d,edits)});
}
const modelCases=[];
import {createTextModel} from './${test}testTextModel.ts';
import {Selection} from './${common}core/selection.ts';
import {DefaultEndOfLine} from './${common}model.ts';
function traceModel(initial, actions) {
 const m=createTextModel(initial,null,{defaultEOL:DefaultEndOfLine.CRLF});let events=[];
 const listener=m.onDidChangeContent(e=>events.push({version:e.versionId,undo:e.isUndoing,redo:e.isRedoing,changes:e.changes.map(c=>[c.rangeOffset,c.rangeLength,c.text])}));
 let state=[new Selection(1,1,1,1)];const steps=[];
 for(const action of actions){
 events=[];
 if(action==='undo')m.undo();else if(action==='redo')m.redo();else{
 m.pushStackElement();
 const ops=action.map(([a,z,text])=>({range:Range.fromPositions(m.getPositionAt(a),m.getPositionAt(z)),text}));
 state=m.pushEditOperations(state,ops,inverse=>inverse.map(op=>Selection.fromPositions(op.range.getEndPosition())));
 m.pushStackElement();}
 steps.push({action,text:m.getValue(),version:m.getVersionId(),alt:m.getAlternativeVersionId(),events});
 }
 listener.dispose();m.dispose();modelCases.push({initial,steps});
}
traceModel('one\\r\\n😀two',[[[0,1,'大'],[7,10,'Rust']],'undo','redo',[[0,0,'a\\nb']],'undo','undo','redo']);
traceModel('abc',[[[0,1,'x'],[2,3,'z']],'undo',[[1,1,'中文😀']],'undo','redo']);
const traces=[]; const byTree=new WeakMap(); let running='';
const originalTest=globalThis.test;
globalThis.test=Object.assign((name,fn)=>originalTest(name,function(...args) {
  running=name; try{return fn.apply(this,args);} finally {running='';}
}), originalTest);
const prototype=PieceTreeBase.prototype;
const create=prototype.create;
prototype.create=function(...args) {
  create.apply(this,args);
  if (!running || this.getLength()>400) return;
  const trace={name:running,initial:this.getLinesRawContent(),edits:[]};
  traces.push(trace);byTree.set(this,trace);
};
for(const method of ['insert','delete']){
  const original=prototype[method];
  prototype[method]=function(offset,arg,...rest){
    const trace=byTree.get(this);
    original.call(this,offset,arg,...rest);
    if(!trace || trace.skip) return;
    if(trace.edits.length>=40 || this.getLength()>500){trace.skip=true;return;}
    const lines=Array.from({length:this.getLineCount()},(_,i)=>this.getOffsetAt(i+1,1));
    const pos=Array.from({length:this.getLength()+1},(_,i)=>this.getPositionAt(i)).map(p=>[p.lineNumber,p.column]);
    trace.edits.push({offset,remove:method==='delete'?arg:0,insert:method==='insert'?arg:'',text:this.getLinesRawContent(),lines,pos});
  };
}
require('./${test}core/range.test.ts');
require('./${test}model/pieceTreeTextBuffer/pieceTreeTextBuffer.test.ts');
require('./${test}model/textModelSearch.test.ts');
require('./${test}model/editStack.test.ts');
require('./${test}model/textChange.test.ts');
require('./${common}../contrib/find/test/browser/replacePattern.test.ts');
suiteTeardown(()=> {
 if(process.env.RSCODE_FIXTURE) require('node:fs').writeFileSync(require('node:path').join(require('node:path').dirname(process.env.RSCODE_FIXTURE),'search.json'),JSON.stringify(searchCases)+'\\n');
 if(process.env.RSCODE_FIXTURE) require('node:fs').writeFileSync(require('node:path').join(require('node:path').dirname(process.env.RSCODE_FIXTURE),'model.json'),JSON.stringify(modelCases)+'\\n');
 if(process.env.RSCODE_FIXTURE)for(const [name,data] of [['replace',replacements],['json',jsonCases]])require('node:fs').writeFileSync(require('node:path').join(require('node:path').dirname(process.env.RSCODE_FIXTURE),name+'.json'),JSON.stringify(data)+'\\n');
 const valid=traces.filter(t=>!t.skip && t.edits.length && !/random tests?$/i.test(t.name));
 if(process.env.RSCODE_FIXTURE) require('node:fs').writeFileSync(process.env.RSCODE_FIXTURE,JSON.stringify(valid)+'\\n');
});
`;
esbuild.buildSync({stdin:{contents:source,resolveDir:root,loader:'ts'},bundle:true,platform:'node',format:'cjs',
  outfile:path.join(tmp,'upstream.cjs'),nodePaths:[dependencies],external:['sinon'],logLevel:'warning',
  tsconfigRaw:{compilerOptions:{experimentalDecorators:true,useDefineForClassFields:false}}});
const result=spawnSync(process.execPath,[path.join(dependencies,'mocha/bin/mocha.js'),'--ui','tdd','--reporter','dot',path.join(tmp,'upstream.cjs')],
  {stdio:'inherit',env:{...process.env,NODE_PATH:dependencies,RSCODE_FIXTURE:output||''}});
process.exitCode=result.status??1;
