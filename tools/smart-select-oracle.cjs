// Execute the pinned selection suite and capture ranges from the original provider and real editor.
const fs=require('node:fs'),path=require('node:path'),os=require('node:os');
const {spawnSync}=require('node:child_process');
const [root,deps,output,jsonSources]=process.argv.slice(2).map(p=>path.resolve(p));
const source=String.raw`import {withAsyncTestCodeEditor} from './src/vs/editor/test/browser/testCodeEditor.ts';
import {CancellationToken} from './src/vs/base/common/cancellation.ts';
import {LanguageFeatureRegistry} from './src/vs/editor/common/languageFeatureRegistry.ts';
import {Range} from './src/vs/editor/common/core/range.ts';
import {Selection} from './src/vs/editor/common/core/selection.ts';
import {SmartSelectController,provideSelectionRanges} from './src/vs/editor/contrib/smartSelect/browser/smartSelect.ts';
import {getLanguageService} from 'vscode-json-languageservice';
import {TextDocument} from 'vscode-languageserver-textdocument';
import {EditorOptions} from './src/vs/editor/common/config/editorOptions.ts';
import {NullLogService} from './src/vs/platform/log/common/log.ts';
import {ConfigurationModelParser} from './src/vs/platform/configuration/common/configurationModels.ts';
import {DEFAULT_WORD_REGEXP,getWordAtText} from './src/vs/editor/common/core/wordHelper.ts';
const data={original:[],json:[],controller:[],settings:[],words:[]};
const rr=r=>[r.startLineNumber,r.startColumn,r.endLineNumber,r.endColumn];
const brackets=m=>{const list=[];let p=m.getPositionAt(0);while(true){const b=m.bracketPairs.findNextBracket(p);if(!b)break;list.push(m.getOffsetAt(b.range.getStartPosition()));p=b.range.getEndPosition();}return list;};
globalThis.recordSmart=(m,p,mode,sub,trivia,raw,expected)=>{
 data.original.push({text:m.getValue(),offset:m.getOffsetAt(p),brackets:brackets(m),mode,sub,trivia,raw:raw?.map(r=>rr(r.range)),expected:expected.map(rr)});
};
require('./src/vs/editor/contrib/smartSelect/test/browser/smartSelect.test.ts');
const service=getLanguageService({});
const values=['{\n  "testKey": [1, {"aaa": true}, null],\n  "k": "value",\n}', ' {"k" : false /* xx */, "key":"x\\u263a"} ',
 '[// hello\n{"中😀国": -12.3e+1},true, null , "",]', ' [  ] ', '', '42', 'not json', '{"a":', '[1,2,',
 '{"bad":, "ok":3}', '{unquoted:1, "a"\n"b":true}', '[{"a": 1], {"b":false}', '["unterminated\n , "x", false]',
 '1 2', ' /* only */ ', '{"one": [01, 1e, -., 1.], "two":/* unfinished', '{"a": "$1\\\\\\"x", "a": { }}'
];
function jsonRanges(text,offsets){
 const doc=TextDocument.create('file:///sample.jsonc','jsonc',1,text),tree=service.parseJSONDocument(doc);
 return service.getSelectionRanges(doc,offsets.map(i=>doc.positionAt(i)),tree).map(r=>{
  const chain=[];for(;r;r=r.parent){chain.push([doc.offsetAt(r.range.start),doc.offsetAt(r.range.end)]);}return chain;
 });
}
suite('rsCode smart selections',()=>{
 test('JSON service ranges including invalid and incomplete documents',()=>{
  let seed=249510;const draw=n=>{seed=(Math.imul(seed,1664525)+1013904223)>>>0;return Math.floor(seed/4294967296*n);};
  const tokens=['{','}',':',',','[',']','"a"', ' /*c*/ ', 'true', '01', '0x3', '"bad\\', 'abc', '\n', 'false', '\t'];
  const fragments=Array.from({length:24},()=>'{'+Array.from({length:12},()=>tokens[draw(tokens.length)]).join('')+'}');
  for(const input of [...values,...fragments])for(const eol of ['\n','\r\n']){
   const text=input.replaceAll('\n',eol);
   const pts=Array.from({length:text.length+1},(_,i)=>i).filter(i=>!(text[i]==='\n'&&text[i-1]==='\r'));
   data.json.push({text,pts,expected:jsonRanges(text,pts)});
  }
 });
 test('wordHelper sliding search and bounded line window',()=>{
  for(const text of ['x'.repeat(1605), 'a'.repeat(480)+':: -1.05e+2 中_word-foo.bar_ABC '+'b'.repeat(1024),
   'hello.foo__.1.53_2 _-7 -1e3.75 ', 'foo😀 漢字 -3.4e2 x', '  \t \t ', '']){
   const pts=text.length<100?Array.from({length:text.length+1},(_,i)=>i):[0,1,14,15,16,23,499,500,501,777,1000,text.length-1,text.length];
   data.words.push({text,items:pts.map(i=>{const w=getWordAtText(i+1,DEFAULT_WORD_REGEXP,text,0);return [i,w?[w.startColumn-1,w.endColumn-1]:null];})});
  }
 });
 test('configuration from user, folder and language overrides',()=>{
  const a='editor.smartSelect.selectSubwords',b='editor.smartSelect.selectLeadingAndTrailingWhitespace';
  const parse=v=>{const p=new ConfigurationModelParser('settings',new NullLogService());p.parse(JSON.stringify(v));return p.configurationModel;};
  for(const [u,w,lang] of [[{},{},'rust'],[{[a]:false},{[b]:false},'rust'],[{[a]:false},{'[rust]':{[a]:true,[b]:false}},'rust'],[{'[json]':{[b]:false}},{[b]:true},'json'],[{[a]:'false'},{[b]:0},'jsonc']]){
   const raw=parse(u).merge(parse(w)).override(lang).getValue('editor.smartSelect');data.settings.push({u,w,lang,out:EditorOptions.smartSelect.validate(raw)});
  }
 });
 test('controller expansion, shrink, external selection changes and provider containment',async()=>{
  for(const input of [
   {text:'   oneTwo(foo_bar)\n\n  next',cs:[[4,4],[20,20]]},
   {text:'first_one twoThree',cs:[[8,2],[12,12]]},
   {text:'{ 😀token: true, "x":"a😀',cs:[[5,5],[22,22]],json:true},
   {text:'   \n \t \n',cs:[[4,4]]},{text:'\tlet alphaBeta = (foo);',cs:[[5,5],[20,20]]},
   {text:values[0].replaceAll('\n','\r\n'),cs:[[8,8],[24,24]],json:true},
   {text:'a'.repeat(1600)+' b',cs:[[820,820]]},
   {text:'  αBC_fooBar 中😀文  \n tail',cs:[[3,3],[14,14]]},
  ])for(const sub of [true,false])for(const trivia of [true,false]){
   await withAsyncTestCodeEditor(input.text,{smartSelect:{selectLeadingAndTrailingWhitespace:trivia,selectSubwords:sub}},async(editor)=>{
    const model=editor.getModel();const registry=new LanguageFeatureRegistry();
    const reg=input.json?registry.register('*',{provideSelectionRanges(m,positions){
        return jsonRanges(m.getValue(),positions.map(p=>m.getOffsetAt(p))).map(rs=>rs.map(([a,b])=>({range:Range.fromPositions(m.getPositionAt(a),m.getPositionAt(b))})));
    }}):undefined;
    const ctl=new SmartSelectController(editor,{selectionRangeProvider:registry});
    const set=cs=>editor.setSelections(cs.map(([a,b])=>Selection.fromPositions(model.getPositionAt(a),model.getPositionAt(b))));
    const positions=()=>editor.getSelections().map(s=>[model.getOffsetAt(s.getSelectionStart()),model.getOffsetAt(s.getPosition())]);
    set(input.cs);
    const seq={text:model.getValue(),json:!!input.json,brackets:brackets(model),sub,trivia,before:positions(),steps:[]};
    for(const action of ['shrink','grow','grow','shrink','grow','grow','grow','grow','grow','grow','grow','shrink','shrink','set','grow','shrink','shrink']){
     if(action==='set')set([[1,1]]);else await ctl.run(action==='grow');
     seq.steps.push([action,positions()]);
    }
    data.controller.push(seq);ctl.dispose();reg?.dispose();
   });
  }
 });
});
suiteTeardown(()=>require('node:fs').writeFileSync(process.env.SMART_FIXTURE,JSON.stringify(data)+'\n'));`;
async function main(){
 const tmp=fs.mkdtempSync(path.join(os.tmpdir(),'rscode-smart-'));
 try {
  const bundle=path.join(tmp,'tests.cjs'),editorCases=path.join(tmp,'editor-cases.json');
  const plugin={name:'observe-test-assertions',setup(b){b.onLoad({filter:/[\\/]smartSelect\.test\.ts$/},args=>{
   let s=fs.readFileSync(args.path,'utf8');
   const first='const actualStr = actual.map',second='const ranges = all![0];';
   if(!s.includes(first)||!s.includes(second))throw Error('Unexpected upstream test source');
   s=s.replace(first,"const custom=providers.all(model)[0];const raw=custom?(await custom.provideSelectionRanges(model,[new Position(lineNumber,column)],CancellationToken.None))[0]:undefined;globalThis.recordSmart(model,new Position(lineNumber,column),'combined',true,selectLeadingAndTrailingWhitespace,raw,actual);\n"+first)
   .replace(second,second+"\nglobalThis.recordSmart(model,pos,provider instanceof WordSelectionRangeProvider?'word':'bracket',provider.selectSubwords??true,false,undefined,ranges.map(r=>r.range));");
   return {contents:s,loader:'ts',resolveDir:path.dirname(args.path)};
  });}};
  await require(path.join(deps,'esbuild')).build({stdin:{contents:source,resolveDir:root,loader:'ts'},bundle:true,platform:'node',format:'cjs',outfile:bundle,loader:{'.css':'empty','.ttf':'empty','.svg':'text'},external:['sinon'],nodePaths:[deps],plugins:[plugin],logLevel:'error',tsconfigRaw:{compilerOptions:{experimentalDecorators:true,useDefineForClassFields:false}}});
  const run=spawnSync(process.execPath,[path.join(deps,'mocha/bin/mocha.js'),'--require',path.join(__dirname,'test-dom.cjs'),'--ui','tdd','--reporter','dot',bundle],{stdio:'inherit',env:{...process.env,NODE_PATH:deps,SMART_FIXTURE:editorCases}});
  if(run.status!==0)throw Error('Smart select reference tests failed');
  const testFile=path.join(jsonSources,'src/test/selectionRanges.test.ts');
  const needle='const offsetPairs: [number, string][] = [];';
  const original=fs.readFileSync(testFile,'utf8');
  if(!original.includes(needle))throw Error('Unexpected JSON selection range tests');
  const instrumented=original.replace(needle, `const expectedChain=[];for(let r=actualRanges[0];r;r=r.parent)expectedChain.push([document.offsetAt(r.range.start),document.offsetAt(r.range.end)]);cases.push({text:content,pts:[offset],expected:[expectedChain]});\n`+needle);
  const body="const cases=[];process.on('exit',()=>require('node:fs').writeFileSync(process.env.JSON_SELECTION_OUT,JSON.stringify(cases)));\n"+instrumented;
  const jsonBundle=path.join(tmp,'json-tests.cjs'),captured=path.join(tmp,'cases.json');
  await require(path.join(deps,'esbuild')).build({stdin:{contents:body,loader:'ts',resolveDir:path.dirname(testFile)},bundle:true,platform:'node',outfile:jsonBundle,nodePaths:[deps],logLevel:'error',plugins:[{
   name:'published-language-service',setup(b){b.onResolve({filter:/^\.\.\/jsonLanguageService\.js$/},()=>({path:path.join(deps,'vscode-json-languageservice/lib/esm/jsonLanguageService.js')}));}
  }]});
  const jr=spawnSync(process.execPath,['--test','--test-reporter=dot',jsonBundle],{stdio:'inherit',env:{...process.env,JSON_SELECTION_OUT:captured}});
  if(jr.status!==0)throw Error('Original JSON selection tests failed');
  const fixture=JSON.parse(fs.readFileSync(editorCases,'utf8'));fixture.serviceTests=JSON.parse(fs.readFileSync(captured,'utf8'));
  fs.writeFileSync(output,JSON.stringify(fixture)+'\n');
 }finally{fs.rmSync(tmp,{recursive:true,force:true});}
}
main().catch(e=>{console.error(e);process.exitCode=1});
