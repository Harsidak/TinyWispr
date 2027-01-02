'use strict';
const $=id=>document.getElementById(id),call=(op,arg={})=>window.__TAURI__.core.invoke('control',{op,arg});
let timer,page,revision=-1,ready=false,bound=false,original,loading=false;
function say(msg){clearTimeout(timer);$('toast').textContent=String(msg);$('toast').hidden=false;timer=setTimeout(()=>$('toast').hidden=true,4200)}
window.onunhandledrejection=e=>say(e.reason);
const keyName=k=>k>=112?'F'+(k-111):k==32?'Space':String.fromCharCode(k);
['None','Alt','Ctrl','Ctrl + Alt','Shift','Alt + Shift','Ctrl + Shift','Ctrl + Alt + Shift'].forEach((s,i)=>$('mods').add(new Option(s,i)));
function keys(k){
 const list=Array.from({length:24},(_,i)=>112+i).filter(x=>x!==123);
 if(+$('mods').value&3) list.push(32,...Array.from('ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789',x=>x.charCodeAt(0)));
 $('key').replaceChildren(...list.map(n=>new Option(keyName(n),n)));
 $('key').value=list.includes(k)?k:119
}
function config(){return {key:+$('key').value,mods:+$('mods').value,mic:$('mic').value,startup:$('startup').checked}}
function update(){
 let c=config();$('shortcut').textContent=(c.mods?$('mods').selectedOptions[0].text+' + ':'')+keyName(c.key);
 $('save').disabled=!ready||(bound&&Object.keys(c).every(k=>c[k]===original[k]))
}
$('mods').onchange=()=>{keys(+$('key').value);update()};
for(let id of ['key','startup','mic'])$(id).onchange=update;
async function devices(mic){
 const d=await call('inputs'),names=[...new Set(d.devices)];
 if(mic&&!names.includes(mic)) names.push(mic);
 $('mic').replaceChildren(new Option('Windows default'+(d.default?' · '+d.default:''),''),
 ...names.map(s=>{let n=d.devices.filter(k=>k===s).length;let o=new Option(s+(n===1?'':n?' (duplicate)':' (disconnected)'),s);o.disabled=n!==1;return o}));
 $('mic').value=mic;$('mic').title=$('mic').selectedOptions[0]?.text||'';update()
}
$('refresh').onclick=()=>devices($('mic').value);
async function init(){
 const data=await call('settings');original=data.config;bound=data.bound;
 $('warning').textContent=data.warning||(!data.durable?'History is only available in memory.':'');
 $('mods').value=original.mods;keys(original.key);$('startup').checked=original.startup;
 try{await devices(original.mic)}catch(e){$('mic').add(new Option(original.mic||'Windows default',original.mic));say(e)}
 ready=true;update()
}
$('save').onclick=async()=>{
 const c=config();$('save').disabled=true;
 try{await call('save',c);original=c;bound=true;$('warning').textContent='';say('Changes saved')}finally{update()}
};
function button(label,handler){let b=document.createElement('button');b.textContent=label;b.onclick=handler;return b}
async function historyList(){
 if(loading)return;loading=true;
 try{
 let {items,revision:r,durable,undoLearn}=await call('history');revision=r;
 $('summary').textContent=!items.length?'No dictations yet. Your next dictation will appear here.':durable?'Your last 50 dictations are encrypted on this PC.':'History is in memory only.';
 $('undoLearn').hidden=!undoLearn;
 $('clear').disabled=!items.length;
 $('entries').replaceChildren(...items.map((text,index)=>{
 let a=document.createElement('article'),ref={index,rev:r};a.textContent=text;
 a.append(document.createElement('br'),button('Copy',async()=>{await call('copy',ref);say('Copied')}),button('Correct',()=>ask(ref,text)));
 return a
 }))
 }finally{loading=false}
}
$('undoLearn').onclick=async()=>{
 await call('undoLearn');
 $('undoLearn').hidden=true;
 say('Dictionary addition undone. Your history correction is unchanged.')
};
$('clear').onclick=()=>ask({rev:revision});
$('cancel').onclick=()=>$('modal').close();
function ask(ref,text){
 let clear=text===undefined;
 $('question').textContent=clear?'Permanently clear all history?':'Correct dictation';
 $('edit').hidden=clear;$('edit').value=text||'';$('learnBox').hidden=true;$('learn').checked=false;
 $('confirm').textContent=clear?'Clear history':'Save correction';
 $('modal').showModal();
 $('edit').oninput=()=>{$('learnBox').hidden=true;$('learn').checked=false};
 $('confirm').onclick=async()=>{
 if(clear)await call('clear',ref);
 else{
 let data={...ref,text:$('edit').value};
 if($('learnBox').hidden){
 let change=await call('change',{...data,preview:true});
 if(data.text!==$('edit').value)return;
 if(change){$('learnBox').hidden=false;$('pair').textContent='Also save “'+change[0]+'” → “'+change[1]+'” in dictionary.json (plain text)';return}
 }
 await call('change',{...data,learn:$('learn').checked})
 }
 $('modal').close();await historyList()
 }
}
let wordsLoaded=false;
for(let op of ['dictionary','reload','saveWords'])$(op).onclick=async()=>{
 await call(op,op==='saveWords'?{text:$('rules').value}:{});
 if(op==='reload')$('undoLearn').hidden=true;
 if(op!=='dictionary')say(op==='reload'?'Dictionary reloaded':'Words and snippets saved')
};
window.navigateTo=async name=>{
 page=name;document.querySelectorAll('section').forEach(s=>s.hidden=s.id!==name);
 document.querySelectorAll('nav button').forEach(b=>b.classList.toggle('active',b.dataset.page===name));
 document.querySelector('main').scrollTop=0;
 if(name==='history')await historyList();
 if(name==='words'&&!wordsLoaded){$('rules').value=await call('words');wordsLoaded=true}
};
document.querySelectorAll('nav button').forEach(b=>b.onclick=()=>navigateTo(b.dataset.page));
async function poll(){
 if(document.hidden)return;
 let s=await call('status');$('state').textContent=s.busy?'Dictating':!ready?'Starting…':bound?'Ready':'Set shortcut';
 if(page==='history'&&!$('modal').open&&revision!==s.rev)await historyList()
}
navigateTo('settings');init().then(poll);setInterval(poll,850);document.addEventListener('visibilitychange',poll);
