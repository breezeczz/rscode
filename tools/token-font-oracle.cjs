// Run vscode-textmate's original theme tests; compare scope resolution and real Rust/JSON grammar font runs.
const fs=require('node:fs'),path=require('node:path'),os=require('node:os');
const {spawnSync}=require('node:child_process');
const [root,deps,output]=process.argv.slice(2).map(p=>path.resolve(p));
const tmp=fs.mkdtempSync(path.join(os.tmpdir(),'rscode-token-fonts-'));
const source=`
import {Theme,ScopeStack} from './src/theme.ts';
import {Registry} from './src/main.ts';
import {getOniguruma} from './src/tests/onigLibs.ts';
const data={matches:[],grammars:[]},ids=new WeakMap(),seen=new Map();
let enabled=false;
setup(function(){enabled=/Theme matching|Theme resolving|rsCode/.test(this.currentTest.fullTitle())});
const create=Theme.createFromRawTheme;
Theme.createFromRawTheme=function(raw,colors){const t=create.call(this,raw,colors);if(raw&&enabled)ids.set(t,raw.settings);return t;};
function pack(t,s){
 if(!s)return null;
 const color=i=>{const c=t.getColorMap()[i];if(!c)return null;let v=c.slice(1);if(v.length<=4)v=[...v].map(x=>x+x).join('');return parseInt(v.length===6?v+'ff':v,16)};
 return [s.fontStyle===-1?null:s.fontStyle,color(s.foregroundId),color(s.backgroundId),s.fontFamily||null,s.fontSize||null,s.lineHeight||null];
}
const original=Theme.prototype.match;
Theme.prototype.match=function(scope){
 const value=original.call(this,scope);const rules=ids.get(this);
 if(rules&&enabled){const stack=[];for(let p=scope;p;p=p.parent)stack.unshift(p.scopeName);const key=JSON.stringify([rules,stack]);if(!seen.has(key)){data.matches.push({rules,stack,out:pack(this,value)});seen.set(key,true);}}
 return value;
};
require('./src/tests/themes.test.ts');
suite('rsCode text editor token annotations',()=>{
 test('font scope inheritance and real grammar annotations',async()=>{
 const rules=[
 {settings:{foreground:'#bbbebf',background:'#121314'}},
 {scope:'comment',settings:{fontStyle:'italic',lineHeight:2.5}},
 {scope:'comment.line',settings:{fontSize:1.4}},
 {scope:'source.rust > comment.line.double-slash.rust',settings:{fontFamily:'Courier New',foreground:'#8A4'}},
 {scope:['keyword','storage.type'],settings:{fontStyle:'bold underline',fontSize:1.3,lineHeight:1.55}},
 {scope:'string',settings:{lineHeight:0.65,foreground:'#03f'}},
 {scope:'meta.structure.dictionary.json string',settings:{fontSize:1.2}},
 {scope:'punctuation.definition.string',settings:{fontStyle:'strikethrough'}},
 {scope:'comment.line storage',settings:{fontStyle:''}}];
 const t=Theme.createFromRawTheme({settings:rules});t.match(null);
 for(const path of [['source.rust','comment.line.double-slash.rust'],['source.rust','meta.block.rust','comment.line.double-slash.rust'],['string.quoted','punctuation.definition.string.begin'],['source.json','meta.structure.dictionary.json','string.quoted.double.json']]){
 for(let i=1;i<=path.length;i++)t.match(ScopeStack.from(...path.slice(0,i)));}
 const grammars=JSON.parse(require('node:fs').readFileSync(process.env.RSCODE_GRAMMARS,'utf8'));
 for(const [lang,lines] of [['rust',['fn main() {','    // comment 😀','    let x: u32 = 10;','    let s = "abc";','}']],['json',['{','    "text": "hello 😀",','    "flag": true','}']]]){
 const grammar=grammars[lang],registry=new Registry({theme:{settings:rules},onigLib:getOniguruma(),loadGrammar:async key=>key===grammar.scopeName?grammar:null});
 const g=await registry.loadGrammar(grammar.scopeName);let state=null;const rows=[];
 for(const line of lines){const v=g.tokenizeLine2(line,state);state=v.ruleStack;rows.push(v.fonts.map(f=>[f.startIndex,f.endIndex,f.fontFamily||null,f.fontSizeMultiplier||null,f.lineHeightMultiplier||null]));}
 data.grammars.push({lang,lines,rules,rows});registry.dispose();
 }
 });
});suiteTeardown(()=>require('node:fs').writeFileSync(process.env.RSCODE_FONTS,JSON.stringify(data)+'\\n'));
`;
async function main(){
 const bundle=path.join(tmp,'tests.cjs'),grammars=path.join(tmp,'grammars.json'),assets=path.resolve(__dirname,'../assets');
 fs.writeFileSync(grammars,JSON.stringify(Object.fromEntries([['rust','rust.tmLanguage.json'],['json','JSON.tmLanguage.json']].map(([key,name])=>[key,JSON.parse(fs.readFileSync(path.join(assets,name),'utf8'))]))));
 await require(path.join(deps,'esbuild')).build({stdin:{contents:source,resolveDir:root,loader:'ts'},bundle:true,platform:'node',format:'cjs',outfile:bundle,nodePaths:[deps],external:['vscode-oniguruma'],logLevel:'error',plugins:[{name:'original-fixture-paths',setup(b){b.onLoad({filter:/[\\/]tests[\\/].*\.ts$/},a=>{
 let s=fs.readFileSync(a.path,'utf8').replaceAll('__dirname',JSON.stringify(path.dirname(a.path)));
 if(a.path.endsWith('onigLibs.ts'))s=s.replace("path.join("+JSON.stringify(path.dirname(a.path))+", '../../node_modules/vscode-oniguruma/release/onig.wasm')",JSON.stringify(path.join(deps,'vscode-oniguruma/release/onig.wasm')));
 return {contents:s,loader:'ts',resolveDir:path.dirname(a.path)};});}}]});
 const run=spawnSync(process.execPath,[path.join(deps,'mocha/bin/mocha.js'),'--ui','tdd','--timeout','20000','--reporter','dot',bundle],{stdio:'inherit',env:{...process.env,NODE_PATH:deps,RSCODE_FONTS:output,RSCODE_GRAMMARS:grammars}});
 if(run.status!==0)throw Error('TextMate reference suite failed');fs.unlinkSync(bundle);fs.unlinkSync(grammars);fs.rmdirSync(tmp);
}
main().catch(e=>{console.error(e);process.exitCode=1;});
