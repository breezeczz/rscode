// Replay the original bracket contribution suite and observe its actual edits and queries.
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawnSync } = require('node:child_process');
const [root, deps, output] = process.argv.slice(2).map(p => path.resolve(p));
const temp = fs.mkdtempSync(path.join(os.tmpdir(), 'rscode-brackets-'));
const source = `
import { BracketMatchingController } from './src/vs/editor/contrib/bracketMatching/browser/bracketMatching.ts';
const actions = [], queries = [], highlights=[];
function selections(e) {
  const m = e.getModel();
  return e.getSelections().map(s => [m.getOffsetAt(s.getSelectionStart()), m.getOffsetAt(s.getPosition())]);
}
globalThis.bracketHighlights=highlights;
globalThis.collectBrackets = (m, limit=m.getValueLength()) => {
  const api=m.bracketPairs;
  const span=r=>r?[m.getOffsetAt(r.getStartPosition()),m.getOffsetAt(r.getEndPosition())]:null;
  const rows=[];
  for(let i=0;i<=limit;i++){
    const p=m.getPositionAt(i);
    rows.push([m.getOffsetAt(p),api.matchBracket(p)?.map(span)??null,api.findEnclosingBrackets(p)?.map(span)??null,span(api.findNextBracket(p)?.range),span(api.findPrevBracket(p)?.range)]);
  }
  queries.push({text:m.getValue().slice(0,limit),large:m.getValueLength()>5000000,rows});
};
for (const name of ['jumpToBracket','selectToBracket','removeBrackets']) {
  const original=BracketMatchingController.prototype[name];
  BracketMatchingController.prototype[name]=function(...args) {
    const e=this._editor, m=e.getModel(), large=m.getValueLength()>5000000, snapshot=()=>large?m.getLineContent(1).slice(0,-1):m.getValue(), text=snapshot(), before=selections(e), events=[];
    const handle=m.onDidChangeContent(ev=>events.push(ev.changes.map(c=>[c.rangeOffset,c.rangeLength,c.text])));
    try {return original.apply(this,args);}
    finally {handle.dispose(); actions.push({name,large,include:args[0]!==false,text,before,after:selections(e),out:snapshot(),events});}
  };
}
require('./src/vs/editor/contrib/bracketMatching/test/browser/bracketMatching.test.ts');
suiteTeardown(()=>require('node:fs').writeFileSync(process.env.RSCODE_BRACKETS,JSON.stringify({actions,queries,highlights})+'\\n'));
`;
const comparison = `
test('rsCode bracket decorations follow the active caret',()=>{
 const text='( a ) [x] '+ 'x '.repeat(105);
 const e=createCodeEditorWithBrackets(text),m=e.getModel();
 const c=disposables.add(e.registerAndInstantiateContribution(BracketMatchingController.ID,BracketMatchingController));
 let focused=true;
 e.hasWidgetFocus=()=>focused;
 for (const [focus,positions] of [[true,[[1,1],[3,3],[7,8]]],[true,[[3,3],[7,7]]],[false,[[1,1]]],[true,Array.from({length:101},(_,i)=>[11+i*2,11+i*2])]]) {
   focused=focus; e.setSelections(positions.map(([a,b])=>new Selection(1,a,1,b)));
   c._updateBrackets();
   const marks=m.getAllDecorations().filter(d=>d.options.className==='bracket-match').map(d=>[m.getOffsetAt(d.range.getStartPosition()),d.options.description]).sort((a,b)=>a[0]-b[0]||a[1].localeCompare(b[1]));
   globalThis.bracketHighlights.push({text,focus,selections:e.getSelections().map(s=>[m.getOffsetAt(s.getSelectionStart()),m.getOffsetAt(s.getPosition())]),marks});
 }
});
test('rsCode bracket queries above the AST size cutoff',()=>{
 const text=') [{(] } (x)() [';
 const e=createCodeEditorWithBrackets(text+' \\n'+' '.repeat(5000001)),model=e.getModel();
 globalThis.collectBrackets(model,text.length);
 const c=disposables.add(e.registerAndInstantiateContribution(BracketMatchingController.ID,BracketMatchingController));
 e.setPosition(new Position(1,11));c.jumpToBracket();c.selectToBracket(false);c.removeBrackets();
});
test('rsCode bracket queries across malformed pairs and edits',()=>{
 const editor=createCodeEditorWithBrackets('😀 ) [(}x] ({})( \\n [ ]');
 const model=editor.getModel();
 globalThis.collectBrackets(model);
 editor.setPosition(new Position(1,7));
 editor.trigger('keyboard','type',{text:'('});
 globalThis.collectBrackets(model);
 editor.setSelections([new Selection(1,10,1,9),new Selection(2,4,2,4)]);
 const c=disposables.add(editor.registerAndInstantiateContribution(BracketMatchingController.ID,BracketMatchingController));
 c.removeBrackets();
 globalThis.collectBrackets(model);
});
`;
async function main() {
  const bundle=path.join(temp,'suite.cjs');
  await require(path.join(deps,'esbuild')).build({stdin:{contents:source,resolveDir:root,loader:'ts'},bundle:true,platform:'node',format:'cjs',outfile:bundle,loader:{'.css':'empty'},external:['sinon'],nodePaths:[deps],logLevel:'error',tsconfigRaw:{compilerOptions:{experimentalDecorators:true,useDefineForClassFields:false}},plugins:[{name:'query-suite',setup(b){
    b.onLoad({filter:/[\\/]bracketMatching\.test\.ts$/},a=>{
      const file=fs.readFileSync(a.path,'utf8');
      const marker="test('issue #183:";
      if (!file.includes(marker)) throw Error('Bracket suite changed');
      return {contents:file.replace(marker,comparison+marker),loader:'ts',resolveDir:path.dirname(a.path)};
    });
  }}]});
  const run=spawnSync(process.execPath,[path.join(deps,'mocha/bin/mocha.js'),'--require',path.join(__dirname,'test-dom.cjs'),'--ui','tdd','--reporter','dot',bundle],{stdio:'inherit',env:{...process.env,NODE_PATH:deps,RSCODE_BRACKETS:output}});
  if (run.status!==0) throw Error('Bracket controller suite failed');
  fs.unlinkSync(bundle);
  fs.rmdirSync(temp);
}
main().catch(e=>{console.error(e);process.exitCode=1;});
