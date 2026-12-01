// Folding controller imports browser services. These suites exercise models with a DOM host.
const { JSDOM } = require('jsdom');
const dom = new JSDOM('<!doctype html><html><head></head><body></body></html>',{url:'http://localhost/',pretendToBeVisual:true});
const window=dom.window;
const {createCanvas}=require('@napi-rs/canvas');
const surfaces=new WeakMap();
window.HTMLCanvasElement.prototype.getContext=function(type,...args){
 if(type!=='2d')return null;let canvas=surfaces.get(this);
 if(!canvas||canvas.width!==this.width||canvas.height!==this.height){canvas=createCanvas(this.width,this.height);surfaces.set(this,canvas);}
 return canvas.getContext('2d',...args);
};
for(const name of ['window','document','customElements','HTMLDivElement','HTMLInputElement','Document','HTMLElement','Element','Node','MutationObserver','DOMParser','UIEvent','MouseEvent','KeyboardEvent','CustomEvent']) {
 Object.defineProperty(globalThis,name,{configurable:true,value:window[name]});
}
window.matchMedia ??= query=>Object.assign(new window.EventTarget(),{media:query,matches:false,addListener(){},removeListener(){}});
