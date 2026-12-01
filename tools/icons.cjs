// Convert the pinned Codicons paths to D2D path commands in their original viewBox.
const fs=require('node:fs'),path=require('node:path');
const [modules,images,out]=process.argv.slice(2);
const svgpath=require(path.join(modules,'svgpath'));
const names=['files','search','settings-gear','chevron-down','chevron-right','close','split-horizontal','pinned','pinned-dirty','edit','ellipsis','file','symbol-file','bracket','arrow-left','arrow-right','case-sensitive','whole-word','regex','replace','replace-all','layout-sidebar-left','layout-panel'];
const result={};
for(const [name,file] of [...names.map(n=>[n,path.join(modules,'@vscode/codicons/src/icons',n+'.svg')]),['rust',path.join(images,'rust.svg')],['json',path.join(images,'json.svg')]]){
 if(!fs.existsSync(file))continue;
 const svg=fs.readFileSync(file,'utf8');const box=svg.match(/viewBox="([^"]+)"/)[1].split(/\s+/).map(Number);
 const commands=[];
 for(const match of svg.matchAll(/<path\b[^>]*\sd="([^"]+)"/g)){
 svgpath(match[1]).abs().unshort().unarc().iterate((s,_,x,y)=>{
 let c=s[0].toUpperCase();const p=s.slice(1);if(c==='H'){c='L';p.push(y);}else if(c==='V'){c='L';p.unshift(x);}
 const op=['M','L','C','Q','Z'].indexOf(c);if(op<0)throw Error(c);
 commands.push([op,...p.map(n=>Number((n/box[2]).toFixed(5)))]);
 });}
 result[name]=commands;
}
fs.writeFileSync(out,JSON.stringify(result));
