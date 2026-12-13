
const Q=new URLSearchParams(location.search), S=Q.get('s')||'canvas-mac';
const svg={back:'<svg viewBox="0 0 24 24"><path d="M15 5l-7 7 7 7"/></svg>',close:'<svg viewBox="0 0 24 24"><path d="M6 6l12 12M18 6L6 18"/></svg>',fit:'<svg viewBox="0 0 24 24"><path d="M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5"/></svg>',panel:'<svg viewBox="0 0 24 24"><rect x="3" y="4" width="18" height="16"/><path d="M9 4v16"/></svg>',grid:'<svg viewBox="0 0 24 24"><rect x="4" y="4" width="6" height="6"/><rect x="14" y="4" width="6" height="6"/><rect x="4" y="14" width="6" height="6"/><rect x="14" y="14" width="6" height="6"/></svg>',fwd:'<svg viewBox="0 0 24 24"><path d="M9 5l7 7-7 7"/></svg>',full:'<svg viewBox="0 0 24 24"><path d="M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5"/></svg>',canvas:'<svg viewBox="0 0 24 24"><rect x="3" y="3" width="8" height="7"/><rect x="13" y="3" width="8" height="11"/><rect x="3" y="12" width="8" height="9"/><rect x="13" y="16" width="8" height="5"/></svg>'};
const ic=(n,c='')=>'<div class="ib '+c+'">'+svg[n]+'</div>';
const live = Q.get('live')==='1' || S==='live-ipad' || S==='canvas-phone-zoom';
// ---------- world ----------
const X=t=>Math.round(160+(t-9)*36.1);
const lanes=[
 {row:0,t:10.5,title:'gather 规格定稿',at:'12-13 10:30',lk:['>_','文件']},
 {row:0,t:17.33,title:'会话历史第 2 段验收通过',at:'12-13 17:20',lk:['>_']},
 {row:0,t:25.33,title:'画布第 1 段合进 main',at:'01:20',lk:['>_','#f97779']},
 {row:1,t:13.17,title:'补交队列在 Windows 跑通',at:'12-13 13:10',lk:['>_']},
 {row:1,t:18.33,id:'win',title:'Windows 门禁跑通',at:'12-13 18:20',lk:['>_','#3cf4f2','文件','网址']},
 {row:2,t:24.67,title:'读完 Tower.md 的模板',at:'00:40',personal:1,lk:['文件']},
];
const board=[
 [{t:'rapp canvas 的 7 条命令',s:'Windows 上的 Host'},{t:'画布页：拖动容器',s:'Mac 上的 Host'},{t:'把画布效果图过一遍',s:'你',personal:1}],
 [{t:'推导：只按两根轴摆',s:'Mac 上的 Host',b:'High',live:{st:'working',name:'canvas-derive',prog:'claude',dev:'mini-mac',msg:'在跑 cargo test，过了 212 条'}},
  {t:'画布页：画和缩放',s:'Mac 上的 Host',live:{st:'blocked',name:'canvas-page',prog:'codex',dev:'MacBook',msg:'要删掉 gui/assets/pages/canvas/，可以吗？'}},
  {t:'6 个起步模板',s:'Windows 上的 Host'},
  {t:'入口表加接口类别',s:'Mac 上的 Host',tone:'bad'}],
 [{t:'推记录时带上会话',s:'Windows 上的 Host'}],
 [{t:'中心服务加 gather',s:'Mac 上的 Host',tone:'ok'}],
];
function card(o,x,y,w,h,extra=''){
  const L=live&&o.live;
  let cls='card'+(o.personal?' personal':'')+(L?' live'+(o.live.st==='blocked'?' blocked':''):'')+extra;
  let st='left:'+x+'px;top:'+y+'px;width:'+w+'px;height:'+h+'px';
  if(L){const v=o.live, b=v.st==='blocked';
    return '<div class="'+cls+'" style="'+st+'"><div class="t"><span class="lamp '+(b?'wait':'on')+'"></span>'+v.name+'<span class="go">›</span></div>'+
     '<div class="s">&gt;_ '+v.prog+' · '+(b?'<span class="att">等确认</span>':'在干活')+' · '+v.dev+'</div><div class="m">'+v.msg+'</div>'+(b?'':'<div class="flow"></div>')+'</div>';}
  const lk=(o.lk||[]).map(k=>'<span>'+k+'</span>').join('');
  return '<div class="'+cls+'" style="'+st+'">'+(o.tone?'<div class="tone '+o.tone+'"></div>':'')+
   (o.personal?'<div class="ear"></div><div class="pc">个人</div>':'')+(o.b?'<div class="bd">'+o.b+'</div>':'')+
   '<div class="t" style="'+((o.personal||o.b)?'padding-right:44px':'')+'">'+o.t+'</div>'+
   '<div class="s">'+(o.s||'')+(lk?'<span class="lk">'+lk+'</span>':'')+'</div></div>';
}
function frameHead(label,chip,corner,grip){return '<div class="fh">'+(grip?'<span class="grip">⠿</span>':'')+'<span class="lb">'+label+'</span><span class="chip">'+chip+'</span><span class="corner">'+corner+'</span></div>';}
function world(opt={}){
  let h='';
  // c1 lanes
  const c1={x:0,y:0,w:1000,h:330};
  h+='<div class="node frame" id="c1" style="left:0;top:0;width:1000px;height:330px">'+frameHead('交付时间线','时间线','7 条，最新 01:20')+'</div>';
  [[9,'12-13 09:00'],[12,'12:00'],[15,'15:00'],[18,'18:00'],[21,'21:00'],[24,'12-14 00:00'],[27,'03:00']].forEach(([t,l])=>{
    h+='<div class="node tickline" style="left:'+X(t)+'px;top:58px;height:262px"></div><div class="node tick" style="left:'+(X(t)+4)+'px;top:40px">'+l+'</div>';});
  ['Mac 上的 Host','Windows 上的 Host','你'].forEach((n,i)=>{const y=62+i*86;
    h+='<div class="node lanehead" style="left:0;top:'+y+'px;width:150px;height:86px">'+n+'<small>'+[3,2,2][i]+' 条</small></div>';
    if(i) h+='<div class="node rowline" style="left:0;top:'+y+'px;width:1000px"></div>';});
  lanes.forEach(o=>{const x=X(o.t),y=62+o.row*86+16; h+='<div class="node keep">'+card({t:o.title,s:o.at,lk:o.lk,personal:o.personal,tone:'ok'},x,y,186,54,o.id==='win'&&opt.pick?' pickme':'')+'</div>';});
  h+='<div class="node ms" style="left:'+(X(19.33)-6)+'px;top:'+(62+172+28)+'px"><i></i><b>0.16 定方向</b><small>12-13 19:20</small></div>';
  // c2 board
  const by=370;
  h+='<div class="node frame" style="left:0;top:'+by+'px;width:1000px;height:420px">'+frameHead('0.16 的工作项','看板','9 条，最新 01:05')+'</div>';
  const heads=[['待办','3'],['进行中','4 / 3',1],['评审','1'],['完成','1']];
  heads.forEach((c,i)=>{const x=10+i*247; if(i) h+='<div class="node coldiv" style="left:'+(x-5)+'px;top:'+(by+40)+'px;height:372px"></div>';
    h+='<div class="node colh'+(c[2]?' over':'')+'" style="left:'+x+'px;top:'+(by+44)+'px;width:237px"><b>'+c[0]+'</b><span class="n">'+c[1]+'</span>'+(c[2]?'<span class="ov">超了 1 张</span>':'')+'</div>';
    board[i].forEach((o,j)=>{h+='<div class="node keep">'+card(o,x,by+84+j*80,237,70)+'</div>';});});
  // t1
  h+='<div class="node tnode" style="left:1040px;top:0;width:300px;height:120px"><h3>0.16</h3><p>先做汇聚，再做画布。<br>做完一段，Host 往时间线上记一条。</p></div>';
  // c3 mermaid
  const mx=1040,my=150, d=opt.drag;
  const gx=d?mx+d[0]:mx, gy=d?my+d[1]:my;
  if(d) h+='<div class="node ghost" style="left:'+mx+'px;top:'+my+'px;width:300px;height:640px"></div>';
  h+='<div class="node frame'+(d?' dragging':'')+'" style="left:'+gx+'px;top:'+gy+'px;width:300px;height:640px">'+frameHead('数据怎么走','文本图','改于 12-13 16:05',!!d)+mermaid()+(d?'<div class="handle"></div>':'')+'</div>';
  return h;
}
function mermaid(){
  const n=['源系统<tspan class="sm"> ONES、Git</tspan>','Host','中心服务 · 汇聚','推导','画布页'];
  const e=['读','推记录','取记录','场景'];
  let s='<svg width="300" height="600" style="position:absolute;left:0;top:34px" font-family="JBM, PingFang SC, monospace" font-size="13">';
  n.forEach((t,i)=>{const y=24+i*112; s+='<rect x="45" y="'+y+'" width="210" height="48" fill="#07200F" stroke="#3FBF68"/><text x="150" y="'+(y+29)+'" fill="#B6FFC8" text-anchor="middle" font-weight="600">'+t.replace('<tspan class="sm">','<tspan fill="#3FBF68" font-weight="400" font-size="11">')+'</text>';
    if(i<4){s+='<line x1="150" y1="'+(y+48)+'" x2="150" y2="'+(y+106)+'" stroke="#3FBF68" stroke-width="1.5"/><path d="M144 '+(y+100)+' L150 '+(y+110)+' L156 '+(y+100)+'" fill="#3FBF68"/><rect x="160" y="'+(y+64)+'" width="'+(e[i].length*13+12)+'" height="22" fill="#020A04"/><text x="166" y="'+(y+80)+'" fill="#3FBF68" font-size="12">'+e[i]+'</text>';}});
  s+='<rect x="20" y="10" width="20" height="20" fill="none"/></svg>';
  return s;
}
// ---------- pieces ----------
function docbar(title,sub,items=['fit'],done=true){return '<div class="bar">'+ic('back')+'<div class="bt glow">'+title+(sub?'<span class="sub">'+sub+'</span>':'')+'</div>'+items.map(i=>ic(i)).join('')+(done?ic('close'):'')+'</div>';}
function stage(top,scale,ox,oy,opt={}){return '<div class="stage'+(opt.lod?' lod':'')+(opt.dim?' dimmed':'')+'" style="top:'+top+'px"><div class="world" style="transform:translate('+ox+'px,'+oy+'px) scale('+scale+')">'+world(opt)+'</div>'+(opt.nozoom?'':'<div class="zoom"><span>−</span><span class="v">'+Math.round(scale*100)+'%</span><span>+</span><span>适合</span></div>')+'</div>';}
function statusbar(){return '<div class="sbar"><span>1:30</span><span style="font-size:13px;letter-spacing:1px">5G ▮▮▮▮</span></div>';}
function report(phone){
  return '<div class="rp">'+(phone?'<div class="grab"></div>':'')+'<div class="k">这件事的汇报<span class="x">✕</span></div><h2>Windows 门禁跑通</h2>'+
  '<div class="chips"><span class="chip ok">done</span><span class="chip">delivery</span></div>'+
  '<div class="body">check-windows.ps1 全部通过，用时 14 分钟。补交队列的 3 条用例这次也过了。</div>'+
  '<table><tr><td>时间</td><td>12-13 18:20</td></tr><tr><td>谁做的</td><td>Windows 上的 Host</td></tr>'+
  '<tr><td>会话</td><td>462920235/1797150900T02<br><span class="end">已经结束</span></td></tr>'+
  '<tr><td>提交</td><td>3cf4f280<span class="cp">复制</span></td></tr></table>'+
  '<div class="link"><span class="w">文件</span><span class="p">docs/…/2026-12-13-windows-gate.md</span><span class="a">在阅读页打开 ›</span></div>'+
  '<div class="link"><span class="w">网址</span><span class="p">ci.example.com/rapp/runs/7731</span><span class="a">在浏览器打开 ›</span></div>'+
  '</div>';
}
// ---------- scenes ----------
const W=innerWidth,H=innerHeight;
let out='';
if(S==='canvas-mac'||S==='live-ipad'){
  const sc=S==='live-ipad'?0.845:0.9;
  out=docbar('进度 <span class="dd">▾</span>','rapp 的画布')+stage(56,sc,24,20);
}else if(S==='drag-mac'){
  out=docbar('进度 <span class="dd">▾</span>','rapp 的画布')+stage(56,0.8,24,20,{drag:[150,40]})+
   '<div class="tip" style="left:'+(24+(1040+150)*0.8+10)+'px;top:'+(56+20+(150+40)*0.8-34)+'px">松手就放在这里，别的不动</div>'+
   '<svg class="cursor" style="left:'+(24+(1040+150+6)*0.8)+'px;top:'+(56+20+(150+40)*0.8+14)+'px" viewBox="0 0 24 24"><path d="M8 11V5.5a1.5 1.5 0 013 0V10m0-1V4.5a1.5 1.5 0 013 0V10m0-.5V6a1.5 1.5 0 013 0v7c0 4-2.5 7-6.5 7S6 18 5 15.5l-1.6-4a1.4 1.4 0 012.5-1.2L8 13" fill="#F2FFF5" stroke="#020A04" stroke-width="1.2"/></svg>';
}else if(S==='report-mac'){
  out=docbar('进度 <span class="dd">▾</span>','rapp 的画布')+stage(56,0.9,24,20,{pick:1})+'<div class="side">'+report(false)+'</div>';
}else if(S==='canvas-phone-fit'){
  out=statusbar()+docbar('进度','',[],true)+'<div class="note">rapp 的画布 · 画面来自 mini-mac</div>'+stage(131,0.268,12,200,{lod:1});
  // container labels at readable size, overlaid
}else if(S==='canvas-phone-zoom'){
  out=statusbar()+docbar('进度','',[],true)+'<div class="note off">mini-mac 不在线，这是 01:20 的样子</div>'+stage(131,0.62,-6,-370*0.62+14,{live:1});
}else if(S==='report-phone'){
  out=statusbar()+docbar('进度','',[],true)+'<div class="note">rapp 的画布 · 画面来自 mini-mac</div>'+stage(131,0.62,-120,8,{nozoom:1,pick:1})+'<div class="scrim" style="top:0"></div><div class="sheet">'+report(true)+'</div>';
}else if(S==='empty-mac'||S==='empty-phone'){
  const ph=S==='empty-phone';
  out=(ph?statusbar():'')+docbar('画布','rapp',[],true)+'<div class="stage" style="top:'+(ph?103:56)+'px"><div class="empty"><h2>rapp 还没有画布</h2>'+
  '<p>画布把 Host 和你做完的事排成时间线和看板，点一张卡片就能看到当时的汇报。</p>'+
  (ph?'<p>手机上建不了。在一台有 rapp 仓库的电脑上，进到仓库里运行：</p>':'<p>在 rapp 的仓库里打开终端，运行：</p>')+
  '<div class="cmd"><code>rapp canvas new canvas/进度.canvas</code><span class="cp">复制</span></div>'+
  '<p>建好以后，这里会自动显示。</p><p class="m">也可以跟 Host 说「给 rapp 建一张画布」，它会替你运行这条命令。</p></div></div>';
}else if(S==='entry-mac'){
  out=entryMac();
}else if(S==='entry-phone'){
  out=entryPhone();
}
const Z=+Q.get('z')||1; if(Z!==1){document.documentElement.style.zoom=Z; const a=document.getElementById('app'); a.style.width=Q.get('w')+'px'; a.style.height=Q.get('h')+'px';}
document.getElementById('app').innerHTML=out;
// phone fit: overlay readable container labels
if(S==='canvas-phone-fit'){
  const sc=0.268, ox=12, oy=200+131;
  const lab=[['交付时间线','7 条，最新 01:20',0,0,1000],['0.16 的工作项','9 条，最新 01:05',0,370,1000],['数据怎么走','改于 12-13 16:05',1040,150,300]];
  let o='';
  lab.forEach(([a,b,x,y,w])=>{o+='<div style="position:absolute;z-index:3;left:'+(ox+x*sc+1)+'px;top:'+(oy+y*sc+1)+'px;max-width:'+(w*sc-2)+'px;font-size:11px;line-height:13px;background:#041208;padding:2px 4px"><div style="color:#B6FFC8;font-weight:600;white-space:nowrap;overflow:hidden;text-overflow:ellipsis">'+a+'</div><div style="color:#3FBF68;font-size:10px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis">'+b+'</div></div>';});
  o+='<div style="position:absolute;left:16px;right:16px;bottom:104px;color:#3FBF68;font-size:12.5px;text-align:center;line-height:1.6">两指张开放大，拖动平移<br>点卡片看汇报；正在干活的卡片点了进终端</div>';
  document.getElementById('app').insertAdjacentHTML('beforeend',o);
}
if(S.endsWith('phone')||S.startsWith('canvas-phone')){ document.getElementById('app').insertAdjacentHTML('beforeend','<div class="home"><i></i></div>'); const z=document.querySelector('.zoom'); if(z) z.style.bottom='44px'; const c=document.querySelector('.cmd code'); if(c){c.style.whiteSpace='normal';} }
if(S==='report-mac'){const el=document.querySelector('.pickme'); if(el){el.style.border='2px solid #F2FFF5';el.style.boxShadow='0 0 0 3px rgba(242,255,245,.25)';}}
if(S==='report-phone'){const el=document.querySelector('.pickme'); if(el){el.style.border='2px solid #F2FFF5';}}
function entryMac(){
  const bar='<div class="bar">'+ic('panel')+ic('back')+'<div class="ib" style="width:40px">'+svg.fwd+'</div><div class="picked">'+svg.grid.replace('<svg','<svg width="18" height="18" stroke="#7DFF9E" fill="none" stroke-width="1.8"')+' rapp <span style="color:#3FBF68">▾</span></div><div class="bt" style="justify-content:center;color:#3FBF68;font-weight:400">rapp · 全景</div>'+ic('full')+'</div>';
  const m=(h,v,s,cls='',vs='')=>'<div class="mc"><div class="h">'+h+'</div><div class="v '+vs+'">'+v+'</div><div class="s2">'+s+'</div>'+(cls?'<span class="go">›</span>':'')+'</div>';
  const row='<div class="mrow">'+m('▭ 项目','rapp','4 个会话','','sm')+m(svg.canvas.replace('<svg','<svg width="14" height="14" stroke="#3FBF68" fill="none" stroke-width="2"')+' 画布','进度','3 个图 · 最新 01:20','new','sm')+
   m('<span class="lamp wait" style="width:12px;height:12px"></span> 等你','1','')+m('<span class="lamp on"></span> 在忙/空闲','2/1','')+m('<span class="lamp on"></span> 设备 忙/在线','2/2','共 3 台')+m('ϟ 今日算力','41%','claude · codex')+'</div>';
  const sc=(a,b,o,cls='',flow)=>'<div class="sc '+cls+'"><span class="lamp '+(cls==='wait'?'wait':(flow?'on':'idle'))+'"></span><div class="c"><div class="a">'+a+'</div><div class="b">'+b+'</div></div><span class="o">'+o+'</span>'+(flow?'<div class="flow"></div>':'')+'</div>';
  const col=(n,cards)=>'<div class="col"><div class="ch"><b>'+n+'</b><span class="r">⋯ ‹</span></div><div class="st"><span class="lamp on" style="width:8px;height:8px"></span>在线</div>'+cards+'</div>';
  const wall='<div class="wall"><div class="fold">本机<span class="lamp on" style="width:8px;height:8px"></span></div>'+
   col('mini-mac',sc('canvas-derive','&gt;_ claude · 在干活 · 余力 62','切到','',1)+sc('rapp-3','&gt;_ zsh · 空闲','切到'))+
   col('MacBook',sc('canvas-page','&gt;_ codex · <span class="att">等确认</span>','切到','wait'))+
   col('win-box',sc('windows-gate','&gt;_ claude · 在干活','切到','',1))+'</div>';
  return bar+row+wall+'<div class="otherf">其他 2 个项目 ▸</div>';
}
function entryPhone(){
  let h=statusbar()+'<div class="ph">';
  h+='<div class="sec">1 件等你</div><div class="prow" style="border-color:#F2FFF5;background:linear-gradient(rgba(125,255,158,.17),rgba(125,255,158,.17)),#041208"><span class="lamp wait"></span><div class="c"><div class="a">canvas-page</div><div class="b">codex · 等确认 · MacBook</div></div><span class="chev">›</span></div>';
  h+='<div class="sec">2 个在干活</div><div class="prow"><span class="lamp on"></span><div class="c"><div class="a">canvas-derive</div><div class="b">在跑 cargo test，过了 212 条</div></div><span class="chev">›</span></div>'+
     '<div class="prow"><span class="lamp on"></span><div class="c"><div class="a">windows-gate</div><div class="b">干了 12 分钟</div></div><span class="chev">›</span></div>';
  h+='<div class="sec">画布</div>'+
     '<div class="prow new">'+svg.canvas.replace('<svg','<svg width="20" height="20" stroke="#7DFF9E" fill="none" stroke-width="1.8"')+'<div class="c"><div class="a">rapp · 进度</div><div class="b">3 个图 · 最新 01:20</div></div><span class="chev">›</span></div>'+
     '<div class="prow">'+svg.canvas.replace('<svg','<svg width="20" height="20" stroke="#3FBF68" fill="none" stroke-width="1.8"')+'<div class="c"><div class="a">notemd · 发布</div><div class="b">2 个图 · 最新 12-13 22:10</div></div><span class="chev">›</span></div>';
  h+='<div class="sec">我的设备<span class="r">3 台在线</span></div><div class="prow"><span class="lamp on"></span><div class="c"><div class="a">mini-mac</div><div class="b">2 个会话</div></div><span class="chev">›</span></div>';
  h+='</div><div class="say">按住说话，跟助理说</div>';
  return h;
}
