// Exercise the original model, shift commands and indentation actions on the pinned implementation.
const fs=require('node:fs'),path=require('node:path'),os=require('node:os');
const {spawnSync}=require('node:child_process');
const [root,deps,output]=process.argv.slice(2).map(p=>path.resolve(p));
const source=String.raw`import {IQuickInputService} from './src/vs/platform/quickinput/common/quickInput.ts';
import {MonospaceLineBreaksComputerFactory} from './src/vs/editor/common/viewModel/monospaceLineBreaksComputer.ts';
import {AutoIndentOnPaste} from './src/vs/editor/contrib/indentation/browser/indentation.ts';
import {EditorOption,EditorOptions} from './src/vs/editor/common/config/editorOptions.ts';
import {computeRanges} from './src/vs/editor/contrib/folding/browser/indentRangeProvider.ts';
import {DeleteOperations} from './src/vs/editor/common/cursor/cursorDeleteOperations.ts';
import {format,parse} from 'jsonc-parser';
import {TokenizationRegistry,EncodedTokenizationResult} from './src/vs/editor/common/languages.ts';
import {NullState} from './src/vs/editor/common/languages/nullTokenize.ts';
import {MetadataConsts} from './src/vs/editor/common/encodedTokenAttributes.ts';
import {withAsyncTestCodeEditor,withTestCodeEditor} from './src/vs/editor/test/browser/testCodeEditor.ts';
import {Range} from './src/vs/editor/common/core/range.ts';
import {Selection} from './src/vs/editor/common/core/selection.ts';
import {ModelService} from './src/vs/editor/common/services/modelService.ts';
import {createTextModel} from './src/vs/editor/test/common/testTextModel.ts';
import {CoreEditingCommands} from './src/vs/editor/browser/coreCommands.ts';
import {ILanguageConfigurationService} from './src/vs/editor/common/languages/languageConfigurationRegistry.ts';
import {ILanguageService} from './src/vs/editor/common/languages/language.ts';
import {EditorExtensionsRegistry} from './src/vs/editor/browser/editorExtensions.ts';
import './src/vs/editor/contrib/indentation/browser/indentation.ts';
import './src/vs/editor/contrib/linesOperations/browser/linesOperations.ts';
const data={documents:[],guess:[],settings:[],actions:[],shift:[],picks:[],conversions:[],folds:[],backspace:[],format:[],processed:[],paste:[],pasteFlows:[]};
const docs=new Map();let recordGuess=false,recordProcessor=false;
setup(function(){recordProcessor=/Indentation Context Processor|Processed Indent Rules Support/.test(this.currentTest.fullTitle());});
globalThis.recordProcessed=(t,configuration,out)=>{
 if(!recordProcessor)return;
 let at=0;const ignored=[];t.forEach(i=>{const start=at;at+=t.getTokenText(i).length;if(t.getStandardTokenType(i)!==0)ignored.push([start,at]);});
 data.processed.push({text:t.getLineContent(),ignored,brackets:configuration.underlyingConfig.brackets,result:out.getLineContent()});
};
setup(function(){recordGuess=/guess indentation|#44991|#55818|#70832|#62143|#84217|#65668|#249040/i.test(this.currentTest.fullTitle())});
globalThis.recordGuess=(b,tab,spaces,result)=>{
 if(!recordGuess)return;
 const lines=Array.from({length:b.getLineCount()},(_,i)=>b.getLineContent(i+1)),text=lines.join('\n');
 if(!docs.has(text)){docs.set(text,data.documents.length);data.documents.push(text);}
 data.guess.push([docs.get(text),tab,spaces,result.tabSize,result.insertSpaces]);
};
function snap(m,cs){return {text:m.getValue(),cs:cs.map(s=>[m.getOffsetAt(s.getSelectionStart()),m.getOffsetAt(s.getPosition())])};}
const opts=m=>{const o=m.getOptions();return {tab:o.tabSize,indent:o.originalIndentSize,spaces:o.insertSpaces};};
const configData=c=>JSON.parse(JSON.stringify(c||{},(k,v)=>v instanceof RegExp?{source:v.source,flags:v.flags}:v));
function tokens(m){
 return m.getLinesContent().map((_,i)=>{const n=i+1;m.tokenization.forceTokenization(n);const t=m.tokenization.getLineTokens(n);
  return Array.from({length:t.getCount()},(_,i)=>[t.getStartOffset(i),t.getEndOffset(i),t.getStandardTokenType(i)]).filter(t=>t[2]!==0);});
}
const originalPaste=AutoIndentOnPaste.prototype.trigger;
AutoIndentOnPaste.prototype.trigger=function(r){
 const e=this.editor,m=e.getModel(),before=snap(m,e.getSelections()),rules=configData(this._languageConfigurationService.getLanguageConfiguration(m.getLanguageId()).underlyingConfig);
 const auto=e.getOption(EditorOption.autoIndent),within=e.getOption(EditorOption.autoIndentOnPasteWithinString),options=m.getOptions();
 const cheap=m.tokenization.isCheapToTokenize(r.startLineNumber);
 const tok=m.tokenization,get=tok.getLineTokens,types=m.getLinesContent().map(()=>[]),changes=[];
 tok.getLineTokens=function(n){const t=get.call(this,n);types[n-1]=Array.from({length:t.getCount()},(_,i)=>[t.getStartOffset(i),t.getEndOffset(i),t.getStandardTokenType(i)]).filter(v=>v[2]!==0);return t;};
 const sub=m.onDidChangeContent(ev=>changes.push(ev.changes.map(c=>[c.rangeOffset,c.rangeLength,c.text])));
 try{originalPaste.call(this,r);}finally{delete tok.getLineTokens;sub.dispose();}data.paste.push({before,types,changes,rules,auto,within,cheap,tab:options.tabSize,indent:options.indentSize,spaces:options.insertSpaces,eol:m.getEOL(),range:[r.startLineNumber,r.startColumn,r.endLineNumber,r.endColumn],after:snap(m,e.getSelections())});
};
globalThis.recordShift=(m,v,cmd,run)=>{
 if(cmd.constructor.name.startsWith('IndentationTo')){
  const before=snap(m,v.getSelections()),types=tokens(m),changes=[];
  const l=m.onDidChangeContent(e=>changes.push(e.changes.map(c=>[c.rangeOffset,c.rangeLength,c.text])));
  run();l.dispose();data.conversions.push({eol:m.getEOL(),tab:cmd.tabSize,spaces:cmd.constructor.name==='IndentationToSpacesCommand',before,types,changes,after:snap(m,v.getSelections())});return;
 }
 if(cmd.constructor.name!=='ShiftCommand'){run();return;}
 const before=snap(m,v.getSelections()),options=cmd._opts,rules=configData(cmd._languageConfigurationService.getLanguageConfiguration(m.getLanguageId()).underlyingConfig),types=tokens(m),changes=[];
 const l=m.onDidChangeContent(e=>changes.push(e.changes.map(c=>[c.rangeOffset,c.rangeLength,c.text])));
 run();l.dispose();data.shift.push({eol:m.getEOL(),before,options,rules,types,changes,after:snap(m,v.getSelections())});
};
require('./src/vs/editor/test/common/model/textModel.test.ts');
require('./src/vs/editor/test/browser/commands/shiftCommand.test.ts');
require('./src/vs/editor/contrib/indentation/test/browser/indentation.test.ts');
require('./src/vs/editor/contrib/indentation/test/browser/indentationLineProcessor.test.ts');
const languageConfigs=GLOBAL_CONFIGS.map(text=>parse(text));
function registerLexer(inst,k){const code=inst.get(ILanguageService).languageIdCodec.encodeLanguageId(k);
       return TokenizationRegistry.register(k,{getInitialState:()=>NullState,tokenizeEncoded:(line,h,state)=>{
        const starts=new Map([[0,0]]);
        for(const match of line.matchAll(/\/\/.*|"(?:\\.|[^"\\])*"/g)){starts.set(match.index,match[0][0]==='/'?1:2);if(match.index+match[0].length<line.length)starts.set(match.index+match[0].length,0);}
        const arr=Array.from(starts).flatMap(([at,type])=>[at,(code<<MetadataConsts.LANGUAGEID_OFFSET)|(type<<MetadataConsts.TOKEN_TYPE_OFFSET)]);
        return new EncodedTokenizationResult(new Uint32Array(arr),[],state);
       }});
}
function languageConfig(raw){
 const decode=x=>typeof x==='string'?new RegExp(x):new RegExp(x.source||x.pattern,x.flags||'');
 return {brackets:raw.brackets,indentationRules:raw.indentationRules&&Object.fromEntries(Object.entries(raw.indentationRules).map(([a,b])=>[a,decode(b)])),onEnterRules:(raw.onEnterRules||[]).map(r=>({beforeText:decode(r.beforeText),afterText:r.afterText&&decode(r.afterText),previousLineText:r.previousLineText&&decode(r.previousLineText),action:{...r.action,indentAction:['none','indent','indentOutdent','outdent'].indexOf(r.action.indent)}}))};
}
suite('rsCode indentation comparisons',()=>{
 test('model creation, detection and updates',()=>{
  for(const config of [{},{tabSize:2,indentSize:6,insertSpaces:false},{detectIndentation:false,tabSize:'6x',indentSize:3,insertSpaces:'false'},{detectIndentation:'false',tabSize:-5,indentSize:'tabSize'},{tabSize:120,indentSize:'bad',detectIndentation:false}]){
   const creation=ModelService._readModelOptions({editor:config},false);
   for(const text of ['x\n  y\n    z','x\n\ty\n\t\tz','untabbed']){
    const m=createTextModel(text,undefined,creation),initial=opts(m);m.updateOptions({tabSize:8});const display=opts(m);
    m.detectIndentation(creation.insertSpaces,creation.tabSize);const detected=opts(m);
    m.updateOptions({tabSize:7});const next=opts(m);ModelService._setModelOptionsForModel(m,creation,creation);const same=opts(m);
    const config2={...config,detectIndentation:!creation.detectIndentation,tabSize:3};const creation2=ModelService._readModelOptions({editor:config2},false);
    ModelService._setModelOptionsForModel(m,creation2,creation);const changed=opts(m);m.dispose();data.settings.push({config,text,creation,initial,display,detected,next,same,config2,changed});
   }
  }
 });
 test('indentation consumers use resolved model options',()=>{
  for(const tab of [2,6]){
   const text='if foo\r\n    nested\r\n\tbody\r\nend\r\n\tabc def ghi jkl mno';
   const m=createTextModel(text);m.updateOptions({tabSize:tab});const r=computeRanges(m,false);
   const ctx={getLineContent:n=>m.getLineContent(n),getLineInjectedText:()=>null};
   const factory=new MonospaceLineBreaksComputerFactory(EditorOptions.wordWrapBreakBeforeCharacters.defaultValue,EditorOptions.wordWrapBreakAfterCharacters.defaultValue);
   const worker=factory.createLineBreaksComputer(ctx,{typicalHalfwidthCharacterWidth:8,typicalFullwidthCharacterWidth:16},tab,12,0,'normal',false,false);
   worker.addRequest(m.getLineCount(),null);const breaks=worker.finalize()[0].breakOffsets;
   data.folds.push({tab,text,breaks,regions:Array.from({length:r.length},(_,i)=>[r.getStartLineNumber(i),r.getEndLineNumber(i)])});m.dispose();
  }
  for(const line of ['       word','\t word',' \t   word','\t\t  '])for(const [tab,indent] of [[2,6],[6,2],[4,4]]){
   withTestCodeEditor(line,{useTabStops:true},(e,v)=>{const m=e.getModel();m.updateOptions({tabSize:tab,indentSize:indent});
    for(let i=1;i<=line.match(/^[ \t]*/)[0].length;i++){const s=new Selection(1,i+1,1,i+1),r=DeleteOperations.getDeleteLeftRange(s,m,v.cursorConfig);data.backspace.push({line,tab,indent,at:i,to:r.startColumn-1});}
   });
  }
  for(const tab of [2,3,8])for(const spaces of [false,true]){
   const text='{"a":[1,2],"x":{"😀":true}}',edits=format(text,undefined,{tabSize:tab,insertSpaces:spaces,eol:'\r\n'});data.format.push({tab,spaces,text,edits});
  }
 });
 test('original quick picks and display-only model updates',async function(){
  this.timeout(8000);
  const ids=['editor.action.indentUsingTabs','editor.action.indentUsingSpaces','editor.action.changeTabDisplaySize'];
  const actions=[...EditorExtensionsRegistry.getEditorActions()];
  for(const id of ids)for(const [configured,current,indent,chosen] of [[2,2,'tabSize',5],[4,3,6,8],[3,12,2,null],[6,3,6,1]]){
   await withAsyncTestCodeEditor('doc',{},async e=>{
    const m=e.getModel();m.updateOptions({tabSize:current,indentSize:indent,insertSpaces:true});let complete;
    const done=new Promise(r=>complete=r);let choices,focus;
    const picker={pick:(items,options)=>{choices=items.map(p=>p.description||'');focus=options.activeItem.id;complete();return Promise.resolve(chosen?items[chosen-1]:undefined);}};
    actions.find(a=>a.id===id).run({get:key=>key===IQuickInputService?picker:{getCreationOptions:()=>({tabSize:configured})}},e);
    await done;await Promise.resolve();data.picks.push({id,configured,current,indent,chosen,choices,focus,after:opts(m)});
   });
  }
 });
 test('respect the string option at both ends of a pasted range',()=>{
  for(const within of [false,true])for(const [a,z] of [[5,4],[1,15],[1,3]]){
   withTestCodeEditor('fn f() {\n    "one",\n          "two"\n}',{autoIndent:'full',autoIndentOnPasteWithinString:within},(e,v,inst)=>{
    const k='paste-strings',m=e.getModel(),svc=inst.get(ILanguageConfigurationService);
    const lng=inst.get(ILanguageService).registerLanguage({id:k}),reg=svc.register(k,languageConfig(languageConfigs[0])),lexer=registerLexer(inst,k);
    m.setLanguage(k);m.updateOptions({tabSize:2,indentSize:2,insertSpaces:true});m.tokenization.forceTokenization(4);
    const ctrl=e.registerAndInstantiateContribution(AutoIndentOnPaste.ID,AutoIndentOnPaste);e.setSelection(new Selection(3,z,3,z));
    ctrl.trigger(new Range(2,a,3,z));lexer.dispose();reg.dispose();lng.dispose();
   });
  }
 });
 test('actual keyboard paste and separate undo boundaries',function(){this.timeout(20000);
  const samples=[
   ['fn f() {\r\n\r\n}',[[2,1,2,1]],'if ok {\r\n  x();\r\n}',false],
   ['[\n\n]',[[2,1,2,1]],'{\n"a": [1]\n}',false],
   ['one\n  two\nlast',[[2,6,2,3]],'\txyz\n  y',false],
   ['[\n\n]',[[2,1,2,1]],'\n  \n',false],
   ['[\n\n]',[[2,1,2,1]],'a\n\n\n b',true],
   ['fn f() {\n  ready\n}',[[2,1,2,1],[3,1,3,1]],'x\ny',false],
   ['{\n    "x":"z"\n}',[[2,10,2,10]],'a\n  b',false],
  ];
  for(const [k,l] of [['rust',0],['json',1]])for(const [doc,sels,clip,linewise] of samples)for(const [enabled,auto,tab,indent,spaces] of [[true,'full',2,2,true],[false,'full',4,4,true],[true,'keep',3,6,true],[true,'full',6,3,false]]){
   withTestCodeEditor(doc,{autoIndent:auto,autoIndentOnPaste:!enabled},(e,v,inst)=>{
    const m=e.getModel(),lng=inst.get(ILanguageService).registerLanguage({id:k}),svc=inst.get(ILanguageConfigurationService),reg=svc.register(k,languageConfig(languageConfigs[l]));
    m.setLanguage(k);m.updateOptions({tabSize:tab,indentSize:indent,insertSpaces:spaces});
    e.registerAndInstantiateContribution(AutoIndentOnPaste.ID,AutoIndentOnPaste);
    e.updateOptions({autoIndentOnPaste:enabled});e.setSelections(sels.map(s=>new Selection(...s)));
    const before=snap(m,e.getSelections()),pasteIndex=data.paste.length,changes=[];
    const sub=m.onDidChangeContent(ev=>changes.push(ev.changes.map(c=>[c.rangeOffset,c.rangeLength,c.text])));
    e.trigger('keyboard','paste',{text:clip,pasteOnNewLine:linewise});sub.dispose();
    const after=snap(m,e.getSelections()),undos=[],redos=[];
    for(let i=0;i<changes.length;i++){m.undo();undos.push(snap(m,e.getSelections()));}
    for(let i=0;i<changes.length;i++){m.redo();redos.push(snap(m,e.getSelections()));}
    data.pasteFlows.push({k,eol:m.getEOL(),before,after,undos,redos,changes,clip,linewise,enabled,auto,tab,indent,spaces,trigger:data.paste.length>pasteIndex?pasteIndex:null});
    reg.dispose();lng.dispose();
   });
  }
 });
 test('native batch edits, tab stops and selection scopes',function(){ this.timeout(30000);
  const actions=[...EditorExtensionsRegistry.getEditorActions()];const configs=languageConfigs;data.languages=configs.slice(0,2);
  const samples=[
   {text:' \talpha\n    \tbeta\r\n \t \nlast',sels:[[1,2,3,3],[4,2,4,3]]},
   {text:'abcdefgh',sels:[[1,3,1,3],[1,7,1,7]]}, {text:'中文😀 xy',sels:[[1,5,1,5]]},
   {text:'x\n  ab\n    \n\nlast\n',sels:[[2,2,5,1]]},{text:'  whole line\nend',sels:[[1,1,1,13]]},
   {text:'  abc\n\tdef',sels:[[1,5,1,2]]},{text:'abc\n\nend',sels:[[2,1,2,1]]},
   {text:'fn f() {\n    ',sels:[[2,5,2,5]]}, {text:'[\n    ',sels:[[2,5,2,5]]},
   {text:'fn f() {\n  // }\n  let s = "{";\n  work();\n}',sels:[[2,1,4,6]],lex:true},
   {text:'{\n"foo": ["}"],\n"bar": {\n"x":true\n}\n}',sels:[[3,1,6,2]],lex:true},
   {text:'"string { x"\nnext\n  last',sels:[[1,3,2,2]],lex:true},
   {text:'fn main() {\nlet n = 4;\nif ready {\nwork();\n}\n}',sels:[[3,1,5,2]]},
   {text:'{\n"a": [\n"b",\n1\n],\n}',sels:[[2,1,5,1]]},
   {text:'fn f() {\n\n}',sels:[[2,1,2,1]]}, {text:'  fn main() {}',sels:[[1,14,1,14]]},
   {text:'  // a comment',sels:[[1,8,1,8]]}, {text:'    x\r\n    y\r\n  z',sels:[[1,3,1,3],[3,3,3,3]]},
  ];
  for(const [k,which] of [['rust',0],['json',1],['text',2]])for(const sample of samples)for(const [tab,indent,spaces,stops] of [[4,4,true,true],[6,3,false,true],[3,2,true,false]]){
    for(const auto of (sample.lex||sample.text==='  fn main() {}'?['none','keep','brackets','advanced','full']:['full']))
    for(const id of ['type:}', 'type:]','enter','lineBreakInsert','editor.action.insertLineBefore','editor.action.insertLineAfter','tab','outdent','editor.action.indentationToSpaces','editor.action.indentationToTabs','editor.action.reindentlines','editor.action.reindentselectedlines']){
     if(auto!=='full'&&!['type:}','enter','lineBreakInsert','tab'].includes(id))continue;
     withTestCodeEditor(sample.text,{useTabStops:stops,autoIndent:auto},(e,v,inst)=>{
      const m=e.getModel();const l=inst.get(ILanguageService).registerLanguage({id:k});const svc=inst.get(ILanguageConfigurationService);
      const raw=configs[which];
      const conf=languageConfig(raw);
      const lexer=sample.lex?registerLexer(inst,k):null;
      const reg=svc.register(k,conf);m.setLanguage(k);m.updateOptions({tabSize:tab,indentSize:indent,insertSpaces:spaces});
      e.setSelections(sample.sels.map(s=>new Selection(...s)));const before=snap(m,e.getSelections()),types=tokens(m),changes=[];
      const sub=m.onDidChangeContent(ev=>changes.push(ev.changes.map(c=>[c.rangeOffset,c.rangeLength,c.text])));
      if(id.startsWith('type:'))v.type(id.slice(5),'keyboard');
      else if(id==='enter')v.type('\n','keyboard');
      else if(id==='lineBreakInsert')CoreEditingCommands.LineBreakInsert.runEditorCommand(null,e,{});
      else if(id==='tab'||id==='outdent')(id==='tab'?CoreEditingCommands.Tab:CoreEditingCommands.Outdent).runEditorCommand(null,e,{});
      else actions.find(a=>a.id===id).run({get:()=>svc},e);
      sub.dispose();const after=snap(m,e.getSelections()),options=opts(m);
      data.actions.push({eol:m.getEOL(),k,id,tab,indent,spaces,stops,auto:['none','keep','brackets','advanced','full'].indexOf(auto),before,after,types,options,changes});
      lexer?.dispose();reg.dispose();l.dispose();
     });
    }
  }
 });
});
suiteTeardown(()=>require('node:fs').writeFileSync(process.env.INDENT_FIXTURE,JSON.stringify(data)+'\n'));`;
async function main(){
 const tmp=fs.mkdtempSync(path.join(os.tmpdir(),'rscode-indentation-'));
 try {
  const bundle=path.join(tmp,'suite.cjs');
  await require(path.join(deps,'esbuild')).build({stdin:{contents:source.replace('GLOBAL_CONFIGS',()=>JSON.stringify(['rust','json'].map(x=>fs.readFileSync(path.join(root,'extensions',x,'language-configuration.json'),'utf8')).concat(['{}']))),resolveDir:root,loader:'ts'},plugins:[{name:'record-original-model-results',setup(b){
 b.onLoad({filter:/[\\/]indentationLineProcessor\.ts$/},args=>{
  const body=fs.readFileSync(args.path,'utf8')+'\nconst original=IndentationLineProcessor.prototype.getProcessedTokens;IndentationLineProcessor.prototype.getProcessedTokens=function(t){const out=original.call(this,t);globalThis.recordProcessed?.(t,this.languageConfigurationService.getLanguageConfiguration(t.getLanguageId(0)),out);return out;};';
  return {contents:body,loader:'ts',resolveDir:path.dirname(args.path)};
 });
 b.onLoad({filter:/[\\/]indentationGuesser\.ts$/},args=>({contents:fs.readFileSync(args.path,'utf8').replace('export function guessIndentation(', 'function originalGuess(')+'\nexport function guessIndentation(...args){const r=originalGuess(...args);globalThis.recordGuess?.(...args,r);return r;}',loader:'ts',resolveDir:path.dirname(args.path)}));
 b.onLoad({filter:/[\\/]testCommand\.ts$/},args=>{
  const s=fs.readFileSync(args.path,'utf8'),line="viewModel.executeCommand(command, 'tests');";if(!s.includes(line))throw Error('Unknown test command harness');
  return {contents:s.replace(line,"globalThis.recordShift(model,viewModel,command,()=>viewModel.executeCommand(command,'tests'));"),loader:'ts',resolveDir:path.dirname(args.path)};
 });}}],bundle:true,platform:'node',format:'cjs',outfile:bundle,loader:{'.css':'empty','.ttf':'empty','.svg':'text'},external:['sinon'],nodePaths:[deps],logLevel:'error',tsconfigRaw:{compilerOptions:{experimentalDecorators:true,useDefineForClassFields:false}}});
  const r=spawnSync(process.execPath,[path.join(deps,'mocha/bin/mocha.js'),'--require',path.join(__dirname,'test-dom.cjs'),'--ui','tdd','--reporter','dot','--grep','guess indentation|#44991|#55818|#70832|#62143|#84217|#65668|#249040|Editor Commands - ShiftCommand|Change Indentation to|Indent With Tab|Auto Indent On Paste|Indentation Context Processor|Processed Indent Rules Support|rsCode indentation comparisons',bundle],{stdio:'inherit',env:{...process.env,NODE_PATH:deps,INDENT_FIXTURE:output}});
  if(r.status!==0)throw Error('Indentation comparisons failed');
 } finally { fs.rmSync(tmp,{recursive:true,force:true}); }
}
main().catch(e=>{console.error(e);process.exitCode=1});




