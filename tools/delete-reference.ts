import {getLeftDeleteOffset} from './src/vs/base/common/strings.ts';
import {parse} from 'jsonc-parser';
import {CoreEditingCommands} from './src/vs/editor/browser/coreCommands.ts';
import {withTestCodeEditor} from './src/vs/editor/test/browser/testCodeEditor.ts';
import {ViewModel} from './src/vs/editor/common/viewModel/viewModelImpl.ts';
import {Selection} from './src/vs/editor/common/core/selection.ts';
import {ILanguageService} from './src/vs/editor/common/languages/language.ts';
import {ILanguageConfigurationService} from './src/vs/editor/common/languages/languageConfigurationRegistry.ts';
import {AtomicTabMoveOperations} from './src/vs/editor/common/cursor/cursorAtomicMoveOperations.ts';
import {AutoIndentOperation, InterceptorElectricCharOperation} from './src/vs/editor/common/cursor/cursorTypeEditOperations.ts';

const configs = UPSTREAM_CONFIGS.map(s => parse(s));
const data = {languages:[], options:[], atomic:[], whitespace:[], unicode:[], balance:[], original:[], flows:[]};
const compositionStarts = new WeakMap();
let title = '', flow, otherInterceptor = false, observing = false;
setup(function(){title = this.currentTest.fullTitle();});
function intern(list, value) {
    const encoded = JSON.stringify(value, (k, v) => v instanceof RegExp ? {source:v.source,flags:v.flags} : v);
    let index = list.findIndex(v => JSON.stringify(v) === encoded);
    if (index === -1) {index = list.length; list.push(JSON.parse(encoded));}
    return index;
}
function snap(v) {
    const m = v.model;
    return {text:m.getValue(), cursors:v.getSelections().map(s => [m.getOffsetAt(s.getSelectionStart()),m.getOffsetAt(s.getPosition())])};
}
function ranges(m, rs) { return rs.map(r => [m.getOffsetAt(r.getStartPosition()), m.getOffsetAt(r.getEndPosition())]); }
function marks(v) {
    const m=v.model;
    return v._cursor._autoClosedActions.map(action => action._autoClosedCharactersDecorations.map((id,i) => [
        ...ranges(m,[m.getDecorationRange(id)])[0],
        ...ranges(m,[m.getDecorationRange(action._autoClosedEnclosingDecorations[i])])[0]
    ]));
}
function options(v) {
    const c = v.cursorConfig, m=v.model;
    const raw = c.languageConfigurationService.getLanguageConfiguration(m.getLanguageId()).underlyingConfig || {};
    const lang = {};
    for (const k of ['brackets','autoClosingPairs','surroundingPairs','autoCloseBefore','comments']) {
        if (raw[k] !== undefined) lang[k] = raw[k];
    }
    const options = {lang:intern(data.languages,lang),tab:c.tabSize,indent:c.indentSize,spaces:c.insertSpaces};
    for(const name of ['useTabStops','stickyTabStops','trimWhitespaceOnDelete','autoClosingBrackets','autoClosingQuotes',
        'autoClosingComments','autoClosingDelete','autoClosingOvertype','autoSurround','wordSeparators']) options[name]=c[name];
    return intern(data.options,options);
}
function replace(obj,key,fn) {
    const old = obj[key], own = Object.hasOwn(obj,key);
    obj[key] = function(...args) { return fn.call(this,old,...args); };
    return () => {if (own) obj[key]=old; else delete obj[key];};
}
for(const op of [AutoIndentOperation, InterceptorElectricCharOperation]){
    replace(op,'getEdits',function(orig,...args){
        const result=orig.apply(this,args);
        if(observing && result!==undefined)otherInterceptor=true;
        return result;
    });
}
let originalHistory;
function tracksOriginalUndo(){return title.includes('there is an undo stop between');}
teardown(()=>{
    if(originalHistory){data.flows.push(flow);flow=null;for(const restore of originalHistory)restore();originalHistory=null;}
});
function observe(v, action, run) {
    if (observing) return run();
    if(tracksOriginalUndo() && !flow){
        flow={title,before:snap(v),eol:v.model.getEOL(),steps:[]};
        originalHistory=['undo','redo'].map(key=>replace(v.model,key,function(orig,...args){
            const value=orig.apply(this,args);flow.steps.push({history:key,after:snap(v),afterMarks:marks(v)});return value;
        }));
    }
    const m=v.model, t=m.tokenization, syntax={cheap:{},prev:{},neutral:{},orphans:{}};
    const record={action,composing:!!v._cursor._compositionState,eol:m.getEOL(),opts:options(v),before:snap(v),beforeMarks:marks(v),syntax,changes:[]};
    if(action==='compositionEnd') record.compositionStart=compositionStarts.get(v);
    const undo=[];
    const sub=m.onDidChangeContent(e=>record.changes.push(e.changes.map(c=>[c.rangeOffset,c.rangeLength,c.text])));
    undo.push(replace(t,'isCheapToTokenize',function(orig,n){
        const value=orig.call(this,n); syntax.cheap[n]=value; return value;
    }));
    undo.push(replace(t,'getTokenTypeIfInsertingCharacter',function(orig,n,col,ch){
        const value=orig.call(this,n,col,ch); syntax.neutral[m.getOffsetAt({lineNumber:n,column:col})+','+ch.charCodeAt(0)]=value;
        return value;
    }));
    undo.push(replace(m.bracketPairs,'hasUnmatchedClosingBracketAfter',function(orig,pos,open){
        const value=orig.call(this,pos,open); syntax.orphans[m.getOffsetAt(pos)+','+open]=value;return value;
    }));
    for (const pairs of v.cursorConfig.autoClosingPairs.autoClosingPairsOpenByEnd.values()) for (const pair of pairs) {
        let i=0;
        undo.push(replace(pair,'shouldAutoClose',function(orig,context,col){
            const pos=v.getSelections()[i++].getPosition(),offset=m.getOffsetAt(pos);
            syntax.prev[offset-(action==='compositionEnd'?1:0)]=context.getTokenCount() ? context.getStandardTokenType(context.findTokenIndexAtOffset(col-2)) : 0;
            return orig.call(this,context,col);
        }));
    }
    observing=true; otherInterceptor=false;
    try {run();} finally {observing=false;sub.dispose();for(const restore of undo.reverse())restore();}
    record.after=snap(v);record.afterMarks=marks(v);
    if (!otherInterceptor) {
        if(flow)flow.steps.push(record);
        else data.original.push({...record,title});
    } else if(flow) throw Error('Unrelated interceptor in deletion flow: '+action);
}
for(const [cmd,key] of [[CoreEditingCommands.DeleteLeft,'left'],[CoreEditingCommands.DeleteRight,'right']]){
    replace(cmd,'runCoreEditingCommand',function(orig,e,v,...args){
        return observe(v,key,()=>orig.call(this,e,v,...args));
    });
}
replace(ViewModel.prototype,'startComposition',function(orig,...args){
    compositionStarts.set(this,snap(this));
    return orig.apply(this,args);
});
replace(ViewModel.prototype,'endComposition',function(orig,...args){
    if(!compositionStarts.has(this))return orig.apply(this,args);
    try{return observe(this,'compositionEnd',()=>orig.apply(this,args));}
    finally{compositionStarts.delete(this);}
});
replace(ViewModel.prototype,'type',function(orig,text,source){
    if(tracksOriginalUndo() && source==='keyboard' && text.length>1) return observe(this,'text '+text,()=>orig.call(this,text,source));
    if(source!=='keyboard'||text.length!==1||text==='\n')return orig.call(this,text,source);
    return observe(this,'type '+text,()=>orig.call(this,text,source));
});
replace(AtomicTabMoveOperations,'whitespaceVisibleColumn',function(orig,line,at,tab){
    const result=orig.call(this,line,at,tab);data.whitespace.push([line,at,tab,result]);return result;
});
replace(AtomicTabMoveOperations,'atomicPosition',function(orig,line,at,tab,dir){
    const result=orig.call(this,line,at,tab,dir);
    data.atomic.push([line,at,tab,dir,result]);return result;
});

require('./src/vs/base/test/common/strings.test.ts');
require('./src/vs/editor/test/browser/controller/cursor.test.ts');
require('./src/vs/editor/test/common/controller/cursorAtomicMoveOperations.test.ts');

function exercise(doc, sels, steps, settings, lang) {
    withTestCodeEditor(doc,{...settings, autoIndent:'none'},(e,v,inst)=>{
        const m=e.getModel(), disposables=[];
        if(lang) {
            const id='delete-'+lang;
            disposables.push(inst.get(ILanguageService).registerLanguage({id}));
            const raw=configs[lang==='rust'?0:1];
            const decode = p => Array.isArray(p) ? {open:p[0],close:p[1]} : p;
            disposables.push(inst.get(ILanguageConfigurationService).register(id,{brackets:raw.brackets,
                autoClosingPairs:raw.autoClosingPairs.map(decode),surroundingPairs:raw.surroundingPairs?.map(decode)}));
            m.setLanguage(id);
        }
        m.updateOptions({tabSize:settings.tabSize??4,indentSize:settings.indentSize??4});
        e.setSelections(sels.map(s=>new Selection(...s)));
        flow={before:snap(v),eol:m.getEOL(),steps:[]};
        for(const step of steps){
            if(step==='imeStart') v.startComposition();
            else if(step==='imeEnd') v.endComposition('keyboard');
            else if(step==='left'||step==='right') e.runCommand(step==='left'?CoreEditingCommands.DeleteLeft:CoreEditingCommands.DeleteRight,null);
            else if(Array.isArray(step)){
                e.setSelections(step.map(s=>new Selection(...s)));
                flow.steps.push({select:snap(v).cursors,afterMarks:marks(v)});
            } else if(step==='undo'||step==='redo') {
                m[step]();flow.steps.push({history:step,after:snap(v),afterMarks:marks(v)});
            } else v.type(step,'keyboard');
        }
        data.flows.push(flow);flow=null;for(const d of disposables.reverse())d.dispose();
    });
}
suite('rsCode deletion and character pairs',()=>{
    test('incremental unmatched closing brackets at every offset',()=>{
        for(const initial of ['{a}\n ] ((', '[(])\n(}])','{}\n\n{\n)\n}x','🇨🇳(\r\n{) ]\r\n','']) {
            withTestCodeEditor(initial,{},(e,v)=>{
                const m=e.getModel(),states=[];
                function collect(edit) {
                    const text=m.getValue(),queries=[];
                    for(let n=1;n<=m.getLineCount();n++)for(let col=1;col<=m.getLineMaxColumn(n);col++){
                        const pos=m.getPositionAt(m.getOffsetAt({lineNumber:n,column:col}));
                        queries.push([m.getOffsetAt(pos), ...['(','[','{'].map(open=>m.bracketPairs.hasUnmatchedClosingBracketAfter(pos,open))]);
                    }
                    states.push({edit,text,queries});
                }
                collect(null);
                for(const clip of ['[',']}', '){\n', '']){
                    const before=m.getValue();
                    const start=m.getPositionAt(Math.floor(before.length/3));
                    const end=m.getPositionAt(Math.min(before.length,m.getOffsetAt(start)+(clip===''?3:1)));
                    const sel=new Selection(start.lineNumber,start.column,end.lineNumber,end.column);
                    const edit=[m.getOffsetAt(start),m.getOffsetAt(end),clip];
                    m.applyEdits([{range:sel,text:clip}]);collect(edit);
                }
                data.balance.push(states);
            });
        }
    });
    test('UTF-16 Backspace offsets including malformed input',()=>{
        for(const text of ['plain','\u0301x\u0301\u0327','🇩🇪🇨🇳','👩🏽‍💻❤️‍🔥','1️⃣2⃣','️🏽🏽','\u200d🪿','🌶️a⭐️',
            'x\ud800a\udfff','\ud800\ud800\udc00\udfff','\u{1f3ff}','\u{1f9d1}\u{e0067}\u{e007f}']){
            const units=Array.from({length:text.length},(_,i)=>text.charCodeAt(i));
            data.unicode.push([units,Array.from({length:text.length+1},(_,i)=>getLeftDeleteOffset(i,text))]);
        }
    });
    test('deletion at UTF-16 positions, tab stops and joins',function(){
        this.timeout(20000);
        const samples=[
            ['e\u0301👶🏽👩‍💻🇨🇳⭐️a',[[1,17,1,17]]], ['1️⃣\t🧒\u200d🧑🏽!',[[1,11,1,11]]],
            ['    ab\r\n  cd\r\n',[[1,7,1,7]]], ['    \n  x\n  ',[[1,5,1,5]]],
            [' \t      x',[[1,3,1,3],[1,7,1,7]]], ['a\n\nb',[[1,1,1,1],[2,1,2,1],[3,2,3,2]]],
            ['a\tb\ncde\nf',[[2,3,1,2],[3,1,3,2]]], ['😀😀(),[]',[[1,3,1,3],[1,6,1,6]]],
        ];
        for (const [doc,sels] of samples) for(const key of ['left','right'])
            for(const [tab,indent,stops,sticky,trim] of [[4,4,true,false,false],[6,2,true,true,true],[2,5,false,true,false]]){
                const reverse=key==='left'?'right':'left';
                exercise(doc,sels,[key,key,key,reverse,'x',key,' ','undo','undo','undo','undo','undo','redo','redo','redo','redo','redo'],
                    {tabSize:tab,indentSize:indent,useTabStops:stops,stickyTabStops:sticky,trimWhitespaceOnDelete:trim},null);
            }
    });
    test('composition commit with a single character and a retained selection',()=>{
        const cases=[
            ['',[[1,1,1,1]],['imeStart','(','imeEnd','left','undo','undo','redo']],
            ['alpha',[[1,6,1,1]],['imeStart','"','imeEnd','undo','undo','redo','redo']],
            ['  xyz',[[1,1,1,3]],['imeStart','(','imeEnd','undo']],
            ['',[[1,1,1,1]],['(','imeStart',')','imeEnd','undo','undo']],
            ['word ',[[1,5,1,5]],['imeStart','"','imeEnd','undo','redo']],
            ['a\nzz',[[1,2,1,2],[2,3,2,3]],['imeStart','"','imeEnd','undo']],
        ];
        for(const [doc,sels,steps] of cases)for(const lang of ['rust','json',null])
            exercise(doc,sels,steps,{},lang);
    });
    test('tracked, manually supplied, nested and multicursor pairs',function(){
        this.timeout(20000);
        const A=(line,col)=>[line,col,line,col];
        const cases=[
            ['', [A(1,1)],['(','[','x','left',']','left','undo','undo','redo']],
            ['a \nb ',[A(1,3),A(2,3)],['{','left','undo','undo','redo','redo']],
            ['() ()',[A(1,2),A(1,5)],['left','undo',')','undo']],
            ['\tword \n x',[[1,6,1,2],[2,2,2,3]],['"','undo','redo','left','undo']],
            ['', [A(1,1)],['(','[',[A(1,1)],[A(1,3)],']','left','left','undo']],
            ['  (x) ]',[A(1,1)],['[','left','undo']],
            ['word here',[A(1,5)],['"','left','undo']],
        ];
        for(const [doc,sels,steps] of cases) for(const lang of ['rust','json',null])
            for(const mode of ['auto','always','never']){
                exercise(doc,sels,steps,{autoClosingDelete:mode,autoClosingOvertype:mode},lang);
            }
    });
});
suiteTeardown(()=>require('node:fs').writeFileSync(process.env.RSCODE_DELETE_FIXTURE,JSON.stringify(data)+'\n'));

