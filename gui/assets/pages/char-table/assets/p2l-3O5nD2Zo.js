(function(){let e=document.createElement(`link`).relList;if(e&&e.supports&&e.supports(`modulepreload`))return;for(let e of document.querySelectorAll(`link[rel="modulepreload"]`))t(e);new MutationObserver(e=>{for(let n of e)if(n.type===`childList`)for(let e of n.addedNodes)e.tagName===`LINK`&&e.rel===`modulepreload`&&t(e)}).observe(document,{childList:!0,subtree:!0});function t(e){var t;if(e.ep)return;e.ep=!0;let n=(t={},e.integrity&&(t.integrity=e.integrity),e.referrerPolicy&&(t.referrerPolicy=e.referrerPolicy),t.credentials=e.crossOrigin===`use-credentials`?`include`:e.crossOrigin===`anonymous`?`omit`:`same-origin`,t);fetch(e.href,n).catch(()=>{})}})();var e=8,t=`
attribute vec2 position;
attribute vec2 uv;
uniform vec4 view; // scale x, scale y, offset x, offset y
varying vec2 vUv;
void main() {
  vUv = uv;
  gl_Position = vec4(position * view.xy + view.zw, 0.0, 1.0);
}`,n=`
attribute vec2 position;
void main() {
  gl_Position = vec4(position, 0.0, 1.0);
}`,r=`
#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif
`,i=`
uniform sampler2D maskTexture;
uniform vec2 targetSize;
uniform int maskMode; // 0: none, 1: regular, 2: inverted

float maskCoverage() {
  if (maskMode == 0) return 1.0;
  float coverage = texture2D(maskTexture, gl_FragCoord.xy / targetSize).a;
  return maskMode == 2 ? 1.0 - coverage : coverage;
}
`,a=`
uniform sampler2D tex;
varying vec2 vUv;
void main() {
  gl_FragColor = vec4(0.0, 0.0, 0.0, texture2D(tex, vUv).a);
}`,o=`
uniform sampler2D destination;
uniform int colorBlend;
uniform int alphaBlend;

float lum(vec3 c) { return dot(c, vec3(0.3, 0.59, 0.11)); }

vec3 clipColor(vec3 c) {
  float l = lum(c);
  float n = min(c.r, min(c.g, c.b));
  float x = max(c.r, max(c.g, c.b));
  if (n < 0.0) c = l + (c - l) * l / (l - n);
  if (x > 1.0) c = l + (c - l) * (1.0 - l) / (x - l);
  return c;
}

vec3 setLum(vec3 c, float l) { return clipColor(c + (l - lum(c))); }

float sat(vec3 c) { return max(c.r, max(c.g, c.b)) - min(c.r, min(c.g, c.b)); }

vec3 setSat(vec3 c, float s) {
  float lo = min(c.r, min(c.g, c.b));
  float hi = max(c.r, max(c.g, c.b));
  return hi > lo ? (c - lo) * s / (hi - lo) : vec3(0.0);
}

// W3C HardLight(Cb, Cs): multiply below one half, screen above.
float hardLight(float b, float s) {
  if (s <= 0.5) return b * 2.0 * s;
  float t = 2.0 * s - 1.0;
  return b + t - b * t;
}

float softLightD(float b) { return b <= 0.25 ? ((16.0 * b - 12.0) * b + 4.0) * b : sqrt(b); }

// The separable blend function B(Cb, Cs) of the color blend mode.
float separable(float b, float s) {
  if (colorBlend == 1 || colorBlend == 3 || colorBlend == 4) return min(1.0, b + s);
  if (colorBlend == 2 || colorBlend == 6) return b * s;
  if (colorBlend == 5) return min(b, s);
  if (colorBlend == 7) return b >= 1.0 ? 1.0 : (s <= 0.0 ? 0.0 : 1.0 - min(1.0, (1.0 - b) / s));
  if (colorBlend == 8) return max(0.0, b + s - 1.0);
  if (colorBlend == 9) return max(b, s);
  if (colorBlend == 10) return b + s - b * s;
  if (colorBlend == 11) return b <= 0.0 ? 0.0 : (s >= 1.0 ? 1.0 : min(1.0, b / (1.0 - s)));
  if (colorBlend == 12) return hardLight(s, b);
  if (colorBlend == 13) return s <= 0.5 ? b - (1.0 - 2.0 * s) * b * (1.0 - b) : b + (2.0 * s - 1.0) * (softLightD(b) - b);
  if (colorBlend == 14) return hardLight(b, s);
  if (colorBlend == 15) return clamp(b + 2.0 * s - 1.0, 0.0, 1.0);
  return s;
}

vec3 blendColor(vec3 b, vec3 s) {
  if (colorBlend == 16) return setLum(setSat(s, sat(b)), lum(b));
  if (colorBlend == 17) return setLum(s, lum(b));
  return vec3(separable(b.r, s.r), separable(b.g, s.g), separable(b.b, s.b));
}

vec4 composite(vec4 s) {
  vec4 d = texture2D(destination, gl_FragCoord.xy / targetSize);
  vec4 o;
  if (colorBlend == 1) {
    o = vec4(s.rgb + d.rgb, d.a);
  } else if (colorBlend == 2) {
    o = vec4(s.rgb * d.rgb + d.rgb * (1.0 - s.a), d.a);
  } else if (colorBlend == 0 && alphaBlend == 0) {
    o = s + d * (1.0 - s.a);
  } else {
    float sa = s.a, da = d.a;
    vec3 cs = sa > 0.0 ? clamp(s.rgb / sa, 0.0, 1.0) : vec3(0.0);
    vec3 cb = da > 0.0 ? clamp(d.rgb / da, 0.0, 1.0) : vec3(0.0);
    // How much of the source overlaps the destination, by the alpha mode's coverage model.
    float p = alphaBlend == 3 ? min(sa, da) : (alphaBlend == 4 ? max(sa + da - 1.0, 0.0) : sa * da);
    float w = sa > 0.0 ? p / sa : 0.0;
    vec3 m = (1.0 - w) * cs + w * blendColor(cb, cs);
    // Porter-Duff factors: over, atop, out (the source erases), conjoint and disjoint over.
    float fa = 1.0, fb = 1.0 - sa;
    if (alphaBlend == 1) fa = da;
    else if (alphaBlend == 2) fa = 0.0;
    else if (alphaBlend == 3) fb = (da <= 0.0 || sa >= da) ? 0.0 : 1.0 - sa / da;
    else if (alphaBlend == 4) fb = da <= 0.0 ? 0.0 : min(1.0, (1.0 - sa) / da);
    o = vec4(sa * fa * m + da * fb * cb, sa * fa + da * fb);
  }
  return clamp(o, 0.0, 1.0);
}
`,s=`
uniform sampler2D tex;
uniform vec3 multiply;
uniform vec3 screen;
uniform float opacity;
varying vec2 vUv;
void main() {
  vec4 c = texture2D(tex, vUv);
  c.rgb *= multiply;
  c.rgb += screen * c.a - c.rgb * screen;
  c *= opacity * maskCoverage();
#ifdef COMPOSITE
  if (c.a <= 0.0) discard;
  gl_FragColor = composite(c);
#else
  gl_FragColor = c;
#endif
}`,c=`
uniform sampler2D layer;
uniform vec3 multiply;
uniform vec3 screen;
uniform float opacity;
void main() {
  vec4 l = texture2D(layer, gl_FragCoord.xy / targetSize) * (opacity * maskCoverage());
  vec3 c = l.a > 0.0 ? clamp(l.rgb / l.a, 0.0, 1.0) : vec3(0.0);
  c *= multiply;
  c = c + screen - c * screen;
  vec4 s = vec4(c * l.a, l.a);
#ifdef COMPOSITE
  if (s.a <= 0.0) discard;
  gl_FragColor = composite(s);
#else
  gl_FragColor = s;
#endif
}`;function l(e,t){return e===1||e===2||e===0&&t===0}var u=class u{static async create(e,t,n){let[r,i]=await Promise.all([fetch(t).then(e=>e.arrayBuffer()),fetch(n).then(e=>e.arrayBuffer())]),{instance:a}=await WebAssembly.instantiate(r,{}),o=new u(e,a.exports,new Uint8Array(i));return await o.loadTextures(),o.start(),o}static async fromBytes(e,t,n){let r=new u(e,t,n);return await r.loadTextures(),r}constructor(e,t,n){this.canvas=e,this.rt=t,this.wasmCubism=null;let r=t.p2l_alloc(n.length);new Uint8Array(t.memory.buffer,r,n.length).set(n);let i=null;if(typeof t.p2l_wasm_extract_moc3==`function`){let e=t.p2l_alloc(4),a=t.p2l_wasm_extract_moc3(r,n.length,e),o=new Uint32Array(t.memory.buffer,e,1)[0];if(t.p2l_dealloc(e,4),a&&o>0){let e=new Uint8Array(t.memory.buffer,a,o).slice();t.p2l_dealloc(a,o),i=u.#e(t,e)}}let a=t.p2l_alloc(512);if(this.rig=t.p2l_rig_load(r,n.length,a,512),t.p2l_dealloc(r,n.length),!this.rig){i&&i.release();let e=this.string(a);throw t.p2l_dealloc(a,512),Error(`The rig could not be loaded: `+e)}t.p2l_dealloc(a,512),i&&typeof t.p2l_wasm_last_instance==`function`&&(i.bindInstance(t.p2l_wasm_last_instance()),this.wasmCubism=i,this.wasmCubism.syncStep(this.rig),typeof t.p2l_wasm_commit==`function`&&t.p2l_wasm_commit(this.rig)),this.behaviorFlags=7,t.p2l_behaviors(this.rig,this.behaviorFlags);let o=t.p2l_alloc(8);t.p2l_canvas(this.rig,o,o+4),[this.width,this.height]=new Float32Array(t.memory.buffer,o,2),t.p2l_dealloc(o,8),this.clips=this.list(t.p2l_clip_count,t.p2l_clip_id),this.clipNames=typeof t.p2l_clip_name==`function`?this.list(t.p2l_clip_count,t.p2l_clip_name):[],this.clipGroups=typeof t.p2l_clip_group==`function`?this.list(t.p2l_clip_count,t.p2l_clip_group):[],this.parameters=this.list(t.p2l_parameter_count,t.p2l_parameter_id),this.expressions=this.list(t.p2l_expression_count,t.p2l_expression_id),this.expressionNames=typeof t.p2l_expression_name==`function`?this.list(t.p2l_expression_count,t.p2l_expression_name):[],this.hitAreas=this.list(t.p2l_hit_area_count,t.p2l_hit_area_id),this.advancedFeatures=t.p2l_advanced_available(this.rig),this.meshes=[];let s=t.p2l_mesh_count(this.rig),c=t.p2l_alloc(16);for(let e=0;e<s;e++){let n=t.p2l_mesh_vertex_count(this.rig,e),r=t.p2l_mesh_indices(this.rig,e,c),i=new Uint32Array(t.memory.buffer,c,1)[0],a=t.p2l_mesh_blend(this.rig,e,c+4),o=new Uint8Array(t.memory.buffer,c+4,1)[0]!==0,s=t.p2l_mesh_alpha_blend(this.rig,e),u=this.indices((n,r,i)=>t.p2l_mesh_masks(this.rig,e,n,r,i),!0);this.meshes.push({vertices:n,uvs:new Float32Array(new Float32Array(t.memory.buffer,t.p2l_mesh_uvs(this.rig,e),n*2)),indices:new Uint32Array(new Uint32Array(t.memory.buffer,r,i)),texture:t.p2l_mesh_texture(this.rig,e),blend:a,alphaBlend:s,culling:o,fixed:l(a,s),masks:u.list,invertMask:u.inverted})}this.groups=[];let d=t.p2l_part_count(this.rig);for(let e=0;e<d;e++){t.p2l_part_group(this.rig,e,c,c+4,c+8);let[n,r]=new Int32Array(t.memory.buffer,c,2),i=new Uint8Array(t.memory.buffer,c+8,1)[0]!==0,a=this.indices((n,r)=>t.p2l_part_masks(this.rig,e,n,r),!1).list;this.groups.push({blend:n,alphaBlend:r,invertMask:i,masks:a,fixed:l(n,r)})}t.p2l_dealloc(c,16),this.commandCapacity=s+2*d,this.commandsPointer=t.p2l_alloc(this.commandCapacity*4+4),this.colors=t.p2l_alloc(28),this.meshIds=this.list(t.p2l_mesh_count,t.p2l_mesh_id),this.bones=this.list(t.p2l_bone_count,t.p2l_bone_id),this.view={zoom:1,x:0,y:0},this.setupGl()}indices(e,t){let n=this.rt,r=e(0,0,0),i=n.p2l_alloc(r*4+4);e(i,r,t?i+r*4:0);let a=Array.from(new Uint32Array(n.memory.buffer,i,r)),o=t&&new Uint8Array(n.memory.buffer,i+r*4,1)[0]!==0;return n.p2l_dealloc(i,r*4+4),{list:a,inverted:o}}parameterRanges(){let e=this.rt,t=e.p2l_alloc(12),n=this.parameters.map((n,r)=>{e.p2l_parameter_range(this.rig,r,t,t+4,t+8);let[i,a,o]=new Float32Array(e.memory.buffer,t,3);return{id:n,min:i,max:a,default:o}});return e.p2l_dealloc(t,12),n}parameterValues(){return Array.from(new Float32Array(this.rt.memory.buffer,this.rt.p2l_parameter_current(this.rig),this.parameters.length))}meshVertices(e){return new Float32Array(this.rt.memory.buffer,this.rt.p2l_mesh_vertices(this.rig,e),this.meshes[e].vertices*2)}hitAreaMeshes(e){let t=this.rt.p2l_hit_area_meshes(this.rig,e,0,0),n=this.rt.p2l_alloc(t*4+4);this.rt.p2l_hit_area_meshes(this.rig,e,n,t);let r=Array.from(new Uint32Array(this.rt.memory.buffer,n,t));return this.rt.p2l_dealloc(n,t*4+4),r}boneFrames(){let e=this.rt.p2l_alloc(24),t=[];return this.bones.forEach((n,r)=>{this.rt.p2l_bone_transform(this.rig,r,e)&&t.push({id:n,m:Array.from(new Float32Array(this.rt.memory.buffer,e,6))})}),this.rt.p2l_dealloc(e,24),t}colliders(){let e=this.rt.p2l_sim_colliders(this.rig,0,0);if(e===0)return[];let t=this.rt.p2l_alloc(e*24);this.rt.p2l_sim_colliders(this.rig,t,e);let n=Array.from(new Float32Array(this.rt.memory.buffer,t,e*6));return this.rt.p2l_dealloc(t,e*24),Array.from({length:e},(e,t)=>n.slice(t*6,t*6+6))}poseGroups(){return Array.from({length:this.rt.p2l_pose_group_count(this.rig)},(e,t)=>this.rt.p2l_pose_group_size(this.rig,t))}showPose(e,t){return this.rt.p2l_pose_show(this.rig,e,t)}resetSimulation(){this.rt.p2l_sim_reset(this.rig)}wind(e,t){this.rt.p2l_sim_wind(this.rig,e,t)}behaviors(e){this.behaviorFlags=e>>>0,this.rt.p2l_behaviors(this.rig,this.behaviorFlags)}layout(){let e=this.canvas.getBoundingClientRect(),t=Math.min(e.width/this.width,e.height/this.height)*this.view.zoom;return{scale:t,left:e.width/2+this.view.x-this.width/2*t,top:e.height/2+this.view.y-this.height/2*t,rect:e}}dispose(){this.stop();let e=this.gl;for(let t of this.textures||[])e.deleteTexture(t);for(let t of this.meshes)e.deleteBuffer(t.uvBuffer),e.deleteBuffer(t.indexBuffer);e.deleteBuffer(this.positionBuffer),e.deleteBuffer(this.quadBuffer);for(let t of this.layers)e.deleteFramebuffer(t.framebuffer),e.deleteTexture(t.texture);this.maskSurface&&(e.deleteFramebuffer(this.maskSurface.framebuffer),e.deleteTexture(this.maskSurface.texture)),e.deleteTexture(this.destination);for(let t of Object.values(this.programs))e.deleteProgram(t.program);this.rt.p2l_dealloc(this.commandsPointer,this.commandCapacity*4+4),this.rt.p2l_dealloc(this.colors,28),this.rt.p2l_rig_free(this.rig),this.rig=0,this.wasmCubism&&=(this.wasmCubism.release(),null)}string(e){let t=new Uint8Array(this.rt.memory.buffer,e),n=0;for(;t[n]!==0;)n++;return new TextDecoder().decode(t.subarray(0,n))}list(e,t){return Array.from({length:e(this.rig)},(e,n)=>this.string(t(this.rig,n)))}setupGl(){let e=this.canvas.getContext(`webgl`,{alpha:!0,premultipliedAlpha:!0});if(!e)throw Error(`WebGL is not available`);let l=e.getExtension(`OES_element_index_uint`)!=null;if(this.indexType=l?e.UNSIGNED_INT:e.UNSIGNED_SHORT,!l)for(let e of this.meshes){let t=e.indices;for(let e=0;e<t.length;e++)if(t[e]>65535)throw Error(`This model needs 32-bit mesh indices, which this browser's WebGL does not provide`);e.indices=new Uint16Array(t)}this.gl=e;let u=(t,n)=>{let r=e.createShader(t);if(e.shaderSource(r,n),e.compileShader(r),!e.getShaderParameter(r,e.COMPILE_STATUS))throw Error(e.getShaderInfoLog(r));return r},d=(n,s,c)=>{let l=e.createProgram();e.attachShader(l,u(e.VERTEX_SHADER,n));let d=s===a?``:i,f=c?`#define COMPOSITE
`+o:``;if(e.attachShader(l,u(e.FRAGMENT_SHADER,r+d+f+s)),e.bindAttribLocation(l,0,`position`),n===t&&e.bindAttribLocation(l,1,`uv`),e.linkProgram(l),!e.getProgramParameter(l,e.LINK_STATUS))throw Error(e.getProgramInfoLog(l));let p={};for(let t of[`view`,`tex`,`multiply`,`screen`,`opacity`,`maskTexture`,`maskMode`,`layer`,`destination`,`targetSize`,`colorBlend`,`alphaBlend`])p[t]=e.getUniformLocation(l,t);return e.useProgram(l),p.tex&&e.uniform1i(p.tex,0),p.layer&&e.uniform1i(p.layer,0),p.destination&&e.uniform1i(p.destination,1),p.maskTexture&&e.uniform1i(p.maskTexture,2),{program:l,loc:p}};this.programs={mesh:d(t,s,!1),meshComposite:d(t,s,!0),group:d(n,c,!1),groupComposite:d(n,c,!0),mask:d(t,a,!1)},e.enableVertexAttribArray(0),this.positionBuffer=e.createBuffer(),this.quadBuffer=e.createBuffer(),e.bindBuffer(e.ARRAY_BUFFER,this.quadBuffer),e.bufferData(e.ARRAY_BUFFER,new Float32Array([-1,-1,1,-1,-1,1,1,1]),e.STATIC_DRAW);for(let t of this.meshes)t.uvBuffer=e.createBuffer(),e.bindBuffer(e.ARRAY_BUFFER,t.uvBuffer),e.bufferData(e.ARRAY_BUFFER,t.uvs,e.STATIC_DRAW),t.indexBuffer=e.createBuffer(),e.bindBuffer(e.ELEMENT_ARRAY_BUFFER,t.indexBuffer),e.bufferData(e.ELEMENT_ARRAY_BUFFER,t.indices,e.STATIC_DRAW);this.destination=this.targetTexture(),this.maskSurface=null,this.layers=[],this.targetWidth=0,this.targetHeight=0,this.isolation=!0}targetTexture(){let e=this.gl,t=e.createTexture();return e.bindTexture(e.TEXTURE_2D,t),e.texParameteri(e.TEXTURE_2D,e.TEXTURE_MIN_FILTER,e.NEAREST),e.texParameteri(e.TEXTURE_2D,e.TEXTURE_MAG_FILTER,e.NEAREST),e.texParameteri(e.TEXTURE_2D,e.TEXTURE_WRAP_S,e.CLAMP_TO_EDGE),e.texParameteri(e.TEXTURE_2D,e.TEXTURE_WRAP_T,e.CLAMP_TO_EDGE),t}resizeTargets(e,t){let n=this.gl;this.targetWidth=e,this.targetHeight=t;let r=r=>{n.bindTexture(n.TEXTURE_2D,r),n.texImage2D(n.TEXTURE_2D,0,n.RGBA,e,t,0,n.RGBA,n.UNSIGNED_BYTE,null)};r(this.destination),this.maskSurface&&r(this.maskSurface.texture);for(let e of this.layers)r(e.texture),e.used=null}colorSurface(){let e=this.gl,t=this.targetTexture();e.texImage2D(e.TEXTURE_2D,0,e.RGBA,this.targetWidth,this.targetHeight,0,e.RGBA,e.UNSIGNED_BYTE,null);let n=e.createFramebuffer();e.bindFramebuffer(e.FRAMEBUFFER,n),e.framebufferTexture2D(e.FRAMEBUFFER,e.COLOR_ATTACHMENT0,e.TEXTURE_2D,t,0);let r=e.checkFramebufferStatus(e.FRAMEBUFFER)===e.FRAMEBUFFER_COMPLETE;return e.bindFramebuffer(e.FRAMEBUFFER,null),r?{texture:t,framebuffer:n}:(e.deleteFramebuffer(n),e.deleteTexture(t),null)}layer(e){if(!this.isolation)return null;for(;this.layers.length<=e;){let e=this.colorSurface();if(!e)return this.isolation=!1,null;this.layers.push({...e,used:null})}return this.layers[e]}async loadTextures(){let e=this.gl,t=this.rt,n=t.p2l_alloc(16);this.textures=[],e.pixelStorei(e.UNPACK_PREMULTIPLY_ALPHA_WEBGL,!0),e.pixelStorei(e.UNPACK_COLORSPACE_CONVERSION_WEBGL,e.NONE);for(let r=0;r<t.p2l_texture_count(this.rig);r++){let i=t.p2l_texture_png(this.rig,r,n,n+8,n+12),a=new Uint32Array(t.memory.buffer,n,1)[0];if(!i||a===0){this.textures.push(null);continue}let o=new Uint8Array(t.memory.buffer,i,a).slice(),s=await createImageBitmap(new Blob([o],{type:`image/png`}),{premultiplyAlpha:`premultiply`,colorSpaceConversion:`none`}),c=e.createTexture();e.bindTexture(e.TEXTURE_2D,c),e.texImage2D(e.TEXTURE_2D,0,e.RGBA,e.RGBA,e.UNSIGNED_BYTE,s),e.texParameteri(e.TEXTURE_2D,e.TEXTURE_MIN_FILTER,e.LINEAR),e.texParameteri(e.TEXTURE_2D,e.TEXTURE_MAG_FILTER,e.LINEAR),e.texParameteri(e.TEXTURE_2D,e.TEXTURE_WRAP_S,e.CLAMP_TO_EDGE),e.texParameteri(e.TEXTURE_2D,e.TEXTURE_WRAP_T,e.CLAMP_TO_EDGE),this.textures.push(c)}e.pixelStorei(e.UNPACK_PREMULTIPLY_ALPHA_WEBGL,!1),t.p2l_dealloc(n,16)}play(e){if(e==null){this.rt.p2l_play(this.rig,-1);return}let t=this.clips.indexOf(e);t<0&&this.clipGroups.length>0&&(t=this.clipGroups.indexOf(e)),t<0&&this.clipNames.length>0&&(t=this.clipNames.indexOf(e)),this.rt.p2l_play(this.rig,t)}expression(e){if(e==null){this.rt.p2l_expression(this.rig,-1);return}let t=this.expressions.indexOf(e);if(t<0&&this.expressionNames.length>0&&(t=this.expressionNames.indexOf(e)),t<0&&typeof e==`string`){let n=e.replace(/^.*\//,``).replace(/\.exp3\.json$/i,``).replace(/\.json$/i,``);t=this.expressions.indexOf(n)}this.rt.p2l_expression(this.rig,t)}setAdvanced(e){return this.rt.p2l_set_advanced(this.rig,e)}toRig(e,t){let{scale:n,left:r,top:i,rect:a}=this.layout();return[(e-a.left-r)/n,(t-a.top-i)/n]}hitTest(e,t){let[n,r]=this.toRig(e,t),i=this.rt.p2l_hit_test(this.rig,n,r);return i<0?null:this.hitAreas[i]}lookAt(e,t){this.rt.p2l_look_at(this.rig,e,t)}lipSync(t){(this.behaviorFlags&e)===0&&(this.behaviorFlags=(this.behaviorFlags|e)>>>0,this.rt.p2l_behaviors(this.rig,this.behaviorFlags)),this.rt.p2l_lip_sync(this.rig,t)}setParameter(e,t){let n=this.parameters.indexOf(e);n>=0&&this.rt.p2l_set_parameter(this.rig,n,t)}start(){let e=performance.now(),t=n=>{this.update(Math.min((n-e)/1e3,.1)),e=n,this.draw(),this.animation=requestAnimationFrame(t)};this.animation=requestAnimationFrame(t)}stop(){this.animation&&cancelAnimationFrame(this.animation),this.animation=0}update(e){this.wasmCubism?typeof this.rt.p2l_wasm_prepare_update==`function`&&typeof this.rt.p2l_wasm_commit==`function`?(this.rt.p2l_wasm_prepare_update(this.rig,e,127),this.wasmCubism.syncStep(this.rig),this.rt.p2l_wasm_commit(this.rig)):(this.rt.p2l_update_stages(this.rig,e,127),this.wasmCubism.syncStep(this.rig),this.rt.p2l_evaluate(this.rig)):this.rt.p2l_update(this.rig,e)}static#e(e,t){let n=globalThis.Live2DCubismCore;if(!n||!n.Moc||!n.Model)throw Error(`Live2DCubismCore is not loaded on this page. To load .moc3 or .zip Cubism bundles in the browser, include your own official live2dcubismcore.min.js before creating P2LPlayer.`);let r=t.buffer.slice(t.byteOffset,t.byteOffset+t.byteLength),i=n.Moc.fromArrayBuffer(r);if(!i)throw Error(`Live2DCubismCore.Moc.fromArrayBuffer rejected .moc3 payload`);let a=n.Model.fromMoc(i);if(!a)throw typeof i._release==`function`&&i._release(),Error(`Live2DCubismCore.Model.fromMoc failed`);a.update();let o=new TextEncoder,s=[],c=0,l=e=>{s.push(e),c+=e.byteLength},u=e=>l(Uint8Array.of(e&255)),d=e=>{let t=new Uint8Array(2);new DataView(t.buffer).setUint16(0,e,!0),l(t)},f=e=>{let t=new Uint8Array(4);new DataView(t.buffer).setInt32(0,e|0,!0),l(t)},p=e=>{let t=new Uint8Array(4);new DataView(t.buffer).setUint32(0,e>>>0,!0),l(t)},m=e=>{let t=new Uint8Array(4);new DataView(t.buffer).setFloat32(0,e,!0),l(t)},h=e=>{let t=o.encode(e||``);p(t.byteLength),l(t)},g=a.canvasinfo||{},_=g.PixelsPerUnit>0?g.PixelsPerUnit:1;m(g.CanvasWidth||_*2),m(g.CanvasHeight||_*2),m(g.CanvasOriginX||0),m(g.CanvasOriginY||0),m(_);let v=a.parameters,y=v?v.count:0;p(y);for(let e=0;e<y;e++)h(v.ids[e]),f(v.types?v.types[e]:0),m(v.minimumValues[e]),m(v.maximumValues[e]),m(v.defaultValues[e]),f(v.repeats?v.repeats[e]:0);let b=a.parts,x=b?b.count:0,S=new Float32Array(x);p(x);for(let e=0;e<x;e++){let t=b.opacities?b.opacities[e]:1;S[e]=t,h(b.ids[e]),m(t),f(b.parentPartIndices?b.parentPartIndices[e]:-1),f(b.offscreenIndices?b.offscreenIndices[e]:-1)}let C=a.drawables,w=C?C.count:0;p(w);for(let e=0;e<w;e++){h(C.ids[e]),u(C.constantFlags[e]),u(C.dynamicFlags[e]),f(C.textureIndices[e]),f(C.drawOrders[e]),m(C.opacities[e]),f(C.parentPartIndices?C.parentPartIndices[e]:-1),f(C.blendModes?C.blendModes[e]:-1);let t=C.multiplyColors;m(t?t[e*4]:1),m(t?t[e*4+1]:1),m(t?t[e*4+2]:1),m(t?t[e*4+3]:1);let n=C.screenColors;m(n?n[e*4]:0),m(n?n[e*4+1]:0),m(n?n[e*4+2]:0),m(n?n[e*4+3]:0);let r=C.maskCounts[e]|0;p(r);let i=C.masks[e];for(let e=0;e<r;e++)f(i[e]);let a=C.vertexCounts[e]|0;p(a);let o=C.vertexUvs[e];for(let e=0;e<a*2;e++)m(o[e]);let s=C.indexCounts[e]|0;p(s);let c=C.indices[e];for(let e=0;e<s;e++)d(c[e])}for(let e=0;e<w;e++){let t=C.vertexCounts[e]|0,n=C.vertexPositions[e];for(let e=0;e<t*2;e++)m(n[e])}let T=a.offscreens,E=T?T.count:0;p(E);for(let e=0;e<E;e++){f(T.ownerIndices[e]),u(T.constantFlags[e]),f(T.blendModes?T.blendModes[e]:-1),m(T.opacities?T.opacities[e]:1);let t=T.multiplyColors;m(t?t[e*4]:1),m(t?t[e*4+1]:1),m(t?t[e*4+2]:1),m(t?t[e*4+3]:1);let n=T.screenColors;m(n?n[e*4]:0),m(n?n[e*4+1]:0),m(n?n[e*4+2]:0),m(n?n[e*4+3]:0);let r=T.maskCounts[e]|0;p(r);let i=T.masks[e];for(let e=0;e<r;e++)f(i[e])}let D=w+E,O=C&&C.renderOrders?C.renderOrders:null;for(let e=0;e<D;e++)f(O&&e<O.length?O[e]:e);let k=e.p2l_alloc(c),A=0,j=new Uint8Array(e.memory.buffer,k,c);for(let e of s)j.set(e,A),A+=e.byteLength;let M=n.Version&&typeof n.Version.csmGetVersion==`function`?n.Version.csmGetVersion():83886080,N=e.p2l_wasm_register_moc3(k,c,M);if(e.p2l_dealloc(k,c),!N)throw typeof a.release==`function`&&a.release(),typeof i._release==`function`&&i._release(),Error(`Failed to register Cubism model template in WebAssembly host`);let P=0,F=null;return{bindInstance(t){P=t;let n=e.p2l_alloc(48);e.p2l_wasm_instance_buffers(t,n),F=Array.from(new Uint32Array(e.memory.buffer,n,12)),e.p2l_dealloc(n,48)},syncStep(t){if(!P||!F)return;let n=e.memory.buffer;if(y>0&&v.values.set(new Float32Array(n,F[0],y)),x>0&&b.opacities.set(new Float32Array(n,F[1],x)),typeof C.resetDynamicFlags==`function`&&C.resetDynamicFlags(),a.update(),w>0){new Uint8Array(n,F[2],w).set(C.dynamicFlags.subarray(0,w)),new Int32Array(n,F[3],w).set(C.drawOrders.subarray(0,w));let e=C.renderOrders;e&&new Int32Array(n,F[4],Math.min(D,e.length)).set(e.subarray(0,Math.min(D,e.length))),new Float32Array(n,F[5],w).set(C.opacities.subarray(0,w)),C.multiplyColors&&new Float32Array(n,F[6],w*4).set(C.multiplyColors.subarray(0,w*4)),C.screenColors&&new Float32Array(n,F[7],w*4).set(C.screenColors.subarray(0,w*4));let t=0;for(let e=0;e<w;e++){let r=(C.vertexCounts[e]|0)*2;r>0&&(new Float32Array(n,F[11]+t*4,r).set(C.vertexPositions[e].subarray(0,r)),t+=r)}}E>0&&T&&(T.opacities&&new Float32Array(n,F[8],E).set(T.opacities.subarray(0,E)),T.multiplyColors&&new Float32Array(n,F[9],E*4).set(T.multiplyColors.subarray(0,E*4)),T.screenColors&&new Float32Array(n,F[10],E*4).set(T.screenColors.subarray(0,E*4)))},release(){P&&typeof e.p2l_wasm_free_instance==`function`&&(e.p2l_wasm_free_instance(P),P=0),N&&typeof e.p2l_wasm_free_template==`function`&&e.p2l_wasm_free_template(N),typeof a.release==`function`&&a.release(),typeof i._release==`function`&&i._release()}}}draw(){let e=this.gl,t=this.rt,n=this.canvas,r=typeof window<`u`&&window.devicePixelRatio||globalThis.devicePixelRatio||1,i=Math.round(n.clientWidth*r),a=Math.round(n.clientHeight*r);if((n.width!==i||n.height!==a)&&(n.width=i,n.height=a),i===0||a===0)return;(this.targetWidth!==i||this.targetHeight!==a)&&this.resizeTargets(i,a),e.bindFramebuffer(e.FRAMEBUFFER,null),e.viewport(0,0,i,a),e.disable(e.SCISSOR_TEST),e.clearColor(0,0,0,0),e.clear(e.COLOR_BUFFER_BIT);let o=Math.min(i/this.width,a/this.height)*this.view.zoom,s=2*o/i,c=-2*o/a,l=2*this.view.x*r/i,u=-2*this.view.y*r/a;this.transform=[s,c,-this.width*s/2+l,-this.height*c/2+u];for(let t of Object.values(this.programs))e.useProgram(t.program),t.loc.view&&e.uniform4f(t.loc.view,...this.transform),t.loc.targetSize&&e.uniform2f(t.loc.targetSize,i,a);this.current=null,e.frontFace(e.CCW),e.cullFace(e.BACK),e.enable(e.SCISSOR_TEST);let d=t.p2l_render_commands(this.rig,this.commandsPointer,this.commandCapacity),f=new Int32Array(t.memory.buffer,this.commandsPointer,Math.min(d,this.commandCapacity)).slice(),p=[{framebuffer:null,used:null}];for(let t of f){let n=p[p.length-1];if(t>=0)this.drawCommand(t,n);else if(t<=-2){let r=this.layer(p.length-1);if(!r){e.bindFramebuffer(e.FRAMEBUFFER,n.framebuffer),p.push({pass:!0,framebuffer:n.framebuffer,used:n.used});continue}e.bindFramebuffer(e.FRAMEBUFFER,r.framebuffer),r.used&&(this.scissor(r.used),e.clear(e.COLOR_BUFFER_BIT)),r.used=null,r.part=-2-t,p.push(r)}else if(p.length>1){let t=p.pop(),n=p[p.length-1];if(t.pass){n.used=t.used;continue}e.bindFramebuffer(e.FRAMEBUFFER,n.framebuffer),this.compositeGroup(t,n)}}e.disable(e.SCISSOR_TEST),e.disable(e.CULL_FACE)}use(e){let t=this.programs[e];return this.current!==t&&(this.gl.useProgram(t.program),this.current=t),t.loc}scissor(e){this.gl.scissor(e[0],e[1],e[2]-e[0],e[3]-e[1])}meshRect(e){let t=this.meshVertices(e),[n,r,i,a]=this.transform,o=this.targetWidth,s=this.targetHeight,c=1/0,l=1/0,u=-1/0,d=-1/0;for(let e=0;e<t.length;e+=2){let n=t[e],r=t[e+1];n<c&&(c=n),n>u&&(u=n),r<l&&(l=r),r>d&&(d=r)}if(!(c<=u&&l<=d))return t.length>0&&t.some(e=>!Number.isFinite(e))?[0,0,o,s]:null;let f=e=>(e*n+i+1)/2*o,p=e=>(e*r+a+1)/2*s,m=f(c),h=f(u),g=p(l),_=p(d);return this.clip([Math.floor(Math.min(m,h))-1,Math.floor(Math.min(g,_))-1,Math.ceil(Math.max(m,h))+1,Math.ceil(Math.max(g,_))+1])}clip(e){let t=Math.max(0,e[0]),n=Math.max(0,e[1]),r=Math.min(this.targetWidth,e[2]),i=Math.min(this.targetHeight,e[3]);return t<r&&n<i?[t,n,r,i]:null}touch(e,t){let n=e.used;e.used=n?[Math.min(n[0],t[0]),Math.min(n[1],t[1]),Math.max(n[2],t[2]),Math.max(n[3],t[3])]:t.slice()}copyDestination(e){let t=this.gl;t.activeTexture(t.TEXTURE1),t.bindTexture(t.TEXTURE_2D,this.destination),t.copyTexSubImage2D(t.TEXTURE_2D,0,e[0],e[1],e[0],e[1],e[2]-e[0],e[3]-e[1]),t.activeTexture(t.TEXTURE0)}blendFunction(e){let t=this.gl;t.enable(t.BLEND),e===1?t.blendFuncSeparate(t.ONE,t.ONE,t.ZERO,t.ONE):e===2?t.blendFuncSeparate(t.DST_COLOR,t.ONE_MINUS_SRC_ALPHA,t.ZERO,t.ONE):t.blendFuncSeparate(t.ONE,t.ONE_MINUS_SRC_ALPHA,t.ONE,t.ONE_MINUS_SRC_ALPHA)}drawMaskCoverage(e,t,n){let r=this.gl;if(this.maskSurface||=this.colorSurface(),!this.maskSurface)throw Error(`WebGL mask coverage target is unavailable`);r.activeTexture(r.TEXTURE2),r.bindTexture(r.TEXTURE_2D,null),r.activeTexture(r.TEXTURE0),r.bindFramebuffer(r.FRAMEBUFFER,this.maskSurface.framebuffer),this.scissor(n),r.clear(r.COLOR_BUFFER_BIT),this.blendFunction(0),this.use(`mask`);for(let t of e)this.meshes[t]?.culling?r.enable(r.CULL_FACE):r.disable(r.CULL_FACE),this.drawMesh(t);r.bindFramebuffer(r.FRAMEBUFFER,t),r.activeTexture(r.TEXTURE2),r.bindTexture(r.TEXTURE_2D,this.maskSurface.texture),r.activeTexture(r.TEXTURE0)}drawCommand(e,t){let n=this.gl,r=this.rt,i=this.meshes[e],a=r.p2l_mesh_opacity(this.rig,e);if(!(a>0)||!i||!this.textures[i.texture]||i.vertices===0)return;let o=this.meshRect(e),s;if(!o)return;i.masks.length>0&&this.drawMaskCoverage(i.masks,t.framebuffer,o),this.scissor(o),i.fixed?(s=this.use(`mesh`),this.blendFunction(i.blend)):(this.copyDestination(o),s=this.use(`meshComposite`),n.disable(n.BLEND),n.uniform1i(s.colorBlend,i.blend),n.uniform1i(s.alphaBlend,i.alphaBlend)),i.culling?n.enable(n.CULL_FACE):n.disable(n.CULL_FACE),r.p2l_mesh_colors(this.rig,e,this.colors,this.colors+12);let c=new Float32Array(r.memory.buffer,this.colors,6);n.uniform3f(s.multiply,c[0],c[1],c[2]),n.uniform3f(s.screen,c[3],c[4],c[5]),n.uniform1f(s.opacity,Math.min(a,1)),n.uniform1i(s.maskMode,i.masks.length===0?0:i.invertMask?2:1),this.drawMesh(e),this.touch(t,o)}compositeGroup(e,t){let n=this.gl,r=this.rt,i=e.used,a=this.groups[e.part];if(!i||!a)return;let o=this.colors;if(!r.p2l_part_composite(this.rig,e.part,o,o+4,o+16))return;let s=new Float32Array(r.memory.buffer,o,7),c=Math.min(s[0],1),l;c>0&&(a.masks.length>0&&this.drawMaskCoverage(a.masks,t.framebuffer,i),n.disable(n.CULL_FACE),this.scissor(i),a.fixed?(l=this.use(`group`),this.blendFunction(a.blend)):(this.copyDestination(i),l=this.use(`groupComposite`),n.disable(n.BLEND),n.uniform1i(l.colorBlend,a.blend),n.uniform1i(l.alphaBlend,a.alphaBlend)),n.uniform1f(l.opacity,c),n.uniform1i(l.maskMode,a.masks.length===0?0:a.invertMask?2:1),n.uniform3f(l.multiply,s[1],s[2],s[3]),n.uniform3f(l.screen,s[4],s[5],s[6]),n.bindTexture(n.TEXTURE_2D,e.texture),n.disableVertexAttribArray(1),n.bindBuffer(n.ARRAY_BUFFER,this.quadBuffer),n.vertexAttribPointer(0,2,n.FLOAT,!1,0,0),n.drawArrays(n.TRIANGLE_STRIP,0,4),this.touch(t,i))}drawMesh(e){let t=this.gl,n=this.meshes[e],r=n&&this.textures[n.texture];if(!r||n.vertices===0)return;let i=this.rt.p2l_mesh_vertices(this.rig,e);t.bindBuffer(t.ARRAY_BUFFER,this.positionBuffer),t.bufferData(t.ARRAY_BUFFER,new Float32Array(this.rt.memory.buffer,i,n.vertices*2),t.STREAM_DRAW),t.vertexAttribPointer(0,2,t.FLOAT,!1,0,0),t.enableVertexAttribArray(1),t.bindBuffer(t.ARRAY_BUFFER,n.uvBuffer),t.vertexAttribPointer(1,2,t.FLOAT,!1,0,0),t.bindBuffer(t.ELEMENT_ARRAY_BUFFER,n.indexBuffer),t.bindTexture(t.TEXTURE_2D,r),t.drawElements(t.TRIANGLES,n.indices.length,this.indexType,0)}};async function d(e=`p2l/p2l_runtime.wasm`){let t=await(await fetch(e)).arrayBuffer(),{instance:n}=await WebAssembly.instantiate(t,{});return{player:(e,t)=>u.fromBytes(e,n.exports,t)}}export{d as t};