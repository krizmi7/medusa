const {createHash} = require("node:crypto");
const fs = require("node:fs/promises");
const path = require("node:path");
const hash = x => createHash("sha256").update(x).digest("hex");
const norm = x => x.normalize("NFKD").replace(/\p{M}/gu,"").toLowerCase().replace(/[^\p{L}\p{N}]+/gu," ").trim();
// Formato das fontes da Hydra Library (o mesmo que o Hydra original aceita):
// { "name": "Fonte", "downloads": [ { "title": "...", "uris": ["magnet:..."|"https://..."], "uploadDate": "...", "fileSize": "..." } ] }
// O Hydra manda a URL para o servidor dele, que baixa, valida e casa os títulos. Aqui tudo acontece no PC.
function decodeSource(json,url,previous) {
  if (!json || typeof json.name!=="string" || !json.name.trim() || json.name.length>255 || !Array.isArray(json.downloads)) throw Error("JSON de fonte Hydra inválido (esperado: name e downloads)");
  const id=hash(url);
  const now=new Date().toISOString();
  // Quando cada download apareceu pela primeira vez (para avisar "novas opções de download").
  const seen=new Map((previous?.downloads??[]).map(row=>[row.id,row.firstSeen??previous.addedAt??now]));
  let skipped=0;
  // Entradas malformadas são ignoradas (em vez de invalidar a fonte inteira).
  // Mesmos limites do esquema do Hydra (zod: textos até 255 caracteres, uris = lista de textos).
  const downloads=json.downloads.filter(row=>{const ok=typeof row?.title==="string" && row.title.trim() && row.title.length<=255 && Array.isArray(row.uris) && (row.fileSize==null||String(row.fileSize).length<=255) && (row.uploadDate==null||String(row.uploadDate).length<=255); if(!ok)skipped++; return ok;}).map(row=>{
    const uris=row.uris.filter(s=>typeof s==="string" && /^(https?:\/\/|magnet:\?xt=urn:bt)/i.test(s));
    const rowId=hash(JSON.stringify([id,row.title,uris]));
    return {id:rowId,title:row.title.trim(),uris,unavailableUris:[],fileSize:row.fileSize??null,uploadDate:row.uploadDate??null,createdAt:row.uploadDate||"1970-01-01T00:00:00Z",downloadSourceId:id,downloadSourceName:json.name.trim(),steamId:row.steamId?String(row.steamId):null,firstSeen:seen.get(rowId)??now};
  }).filter(row=>{if(!row.uris.length){skipped++;return false;}return true;});
  if(!downloads.length) throw Error("A fonte não tem nenhum download válido");
  return {id,url,name:json.name.trim(),status:"MATCHED",downloadCount:downloads.length,skippedCount:skipped,fingerprint:id,addedAt:previous?.addedAt??now,checkedAt:now,downloads};
}

// Aceita o que o usuário colar: URL(s) http(s), caminho/URL de arquivo .json, ou o link
// "Instalar" da Hydra Library (hydralauncher://install-source?urls=... ou hydralivre://...).
function parseSourceInput(text) {
  const out=[];
  // Separa por espaço/linha; vírgulas só separam URLs simples (dentro do link "Instalar" pode haver uma lista JSON).
  const tokens=String(text??"").split(/\s+/).flatMap(x=>/^(hydralauncher|hydralivre):/i.test(x)?[x]:x.split(","));
  for (const raw of tokens.map(x=>x.trim()).filter(Boolean)) {
    let value=raw.replace(/^["'<]+|["'>]+$/g,"");
    if(/^(hydralauncher|hydralivre):\/\//i.test(value)){
      try{
        const link=new URL(value);
        for(const param of link.searchParams.getAll("urls").concat(link.searchParams.getAll("url"))){
          let list=[param];
          try{const parsed=JSON.parse(param);if(Array.isArray(parsed))list=parsed;}catch{/* URL simples */}
          for(const item of list) if(typeof item==="string") out.push(...parseSourceInput(item));
        }
      }catch{/* link inválido */}
      continue;
    }
    if(/^[a-z]:[\\/]/i.test(value)) value="file:///"+value.replace(/\\/g,"/");
    if(/^(https?|file):/i.test(value)) out.push(value);
  }
  return [...new Set(out)];
}
// ---------------------------------------------------------------------------------------------
// Identificação dos jogos. Cada download vira um jogo com ID único e estável:
//   1. appid da Steam informado pela própria fonte (campo "steamId", quando existir);
//   2. appid encontrado pelo nome no índice local da loja (title-match.cjs: ~130 mil jogos, sem rede);
//   3. appid encontrado antes pela busca da loja Steam (cache "aliases", feito em segundo plano);
//   4. senão, um ID local derivado do nome-base normalizado ("local-<hash>").
// Assim o mesmo jogo vindo de fontes diferentes ("GTA V / GTA 5 Free Download (v1.0)" na SteamRIP e
// "Grand Theft Auto V / GTA 5 (Legacy) – v1.0 + Bonus" na FitGirl) vira UM item com as duas fontes.
// ---------------------------------------------------------------------------------------------
const match = require("./title-match.cjs");
// Fórmula antiga do ID local (até a 3.9.11): jogos já adicionados à biblioteca com esse ID continuam abrindo.
const legacyClean=t=>t.replace(/\s+(?:[-–—]\s+|\[|\(|v(?:ersion)?\.?\s*\d|build\s+\d).*$/i,"").trim() || t;
const legacyLocalId=title=>"local-"+hash(norm(legacyClean(title))).slice(0,20);
const localIdOf=base=>"local-"+hash("v2:"+match.key(base)).slice(0,20);
const EMPTY=Object.freeze([]);
const unpackUri=uri=>typeof uri==="string"?uri:uri[0]+uri[1];
const yearOf=release=>{const y=release?new Date(release*1000).getUTCFullYear():null;return y&&y>1980?y:null;};

/**
 * Monta o catálogo a partir das fontes ativas.
 * options.index   → índice de nomes da loja (title-match.createNameIndex)
 * options.aliases → Map nome normalizado → appid (buscas na loja já feitas)
 * options.meta    → (appid) => metadados em cache (nome, tags, análises, lançamento) ou null
 * options.tagName → (tagid) => nome da tag no idioma do app ou null
 */
function createCatalogue(sources, options = {}) {
  const {index=null, aliases=null, meta=()=>null, tagName=()=>null, art=()=>null} = options;
  const groups=new Map();   // id -> { rows, bases: Map(base -> contagem), keys: Set }
  const moved=new Map();    // ID antigo (local) -> ID atual
  const aliasOf=c=>aliases?.get(norm(c)) ?? null;
  const group=id=>{let g=groups.get(id);if(!g){g={rows:[],bases:new Map(),keys:new Set()};groups.set(id,g);}return g;};
  // Textos repetidos em milhares de linhas (ID e nome da fonte) ficam uma vez só na memória.
  const interned=new Map();
  const intern=x=>{if(typeof x!=="string")return x;const hit=interned.get(x);if(hit!==undefined)return hit;interned.set(x,x);return x;};
  // Magnets: a lista de trackers ("&tr=…") é quase sempre a mesma em milhares de linhas e era a maior
  // parte da memória do catálogo. Cada cauda diferente fica guardada uma vez; a linha guarda só o começo
  // do link ([começo, cauda]) e o endereço inteiro é remontado quando alguém pede os downloads (repacks).
  const tails=new Map();
  // Cópia de verdade: slice() manteria o link original inteiro vivo na memória.
  const copy=x=>Buffer.from(x,"utf8").toString("utf8");
  const packUri=uri=>{
    const cut=uri.startsWith("magnet:")?uri.indexOf("&tr="):-1;
    if(cut<0)return uri;
    const tail=uri.slice(cut);
    let shared=tails.get(tail);
    if(shared===undefined){shared=copy(tail);tails.set(shared,shared);}
    return [copy(uri.slice(0,cut)),shared];
  };
  for(const source of sources) for(const raw of source.downloads) {
    // Só o que a interface usa; o resto da linha da fonte (e a fonte inteira) é liberado.
    const row={id:raw.id,title:raw.title,uris:raw.uris.map(packUri),unavailableUris:raw.unavailableUris?.length?raw.unavailableUris:EMPTY,
      fileSize:raw.fileSize??null,uploadDate:raw.uploadDate??null,createdAt:raw.createdAt,downloadSourceId:intern(raw.downloadSourceId),
      downloadSourceName:intern(raw.downloadSourceName),steamId:raw.steamId??null,firstSeen:raw.firstSeen??null};
    const parsed=match.parse(row.title);
    const base=parsed.base;
    let id=row.steamId && /^\d+$/.test(row.steamId) ? row.steamId : null;
    if(!id && index) id=index.match(row.title, aliasOf, parsed)?.id ?? null;
    if(!id) for(const c of parsed.candidates){ id=aliasOf(c); if(id)break; }
    const local=localIdOf(base);
    id=id ?? local;
    const legacy=legacyLocalId(row.title);
    if(legacy!==id) moved.set(legacy,id);
    if(local!==id) moved.set(local,id);
    // IDs locais da fórmula anterior (ano no nome, " v.1.2" sem corte) continuam abrindo o jogo certo.
    if(!/^\d+$/.test(id)){const old=localIdOf(match.legacyBase(row.title));if(old!==id)moved.set(old,id);}
    const g=group(id);
    g.rows.push(row);
    g.bases.set(base,(g.bases.get(base)??0)+1);
    // Texto pesquisável: nome-base e apelidos ("GTA 5", "GTA 4").
    g.keys.add(match.key(base));
    for(const part of base.split(/\s+\/\s+|(?<=^[A-Z0-9]{2,5})\/(?=[A-Z][a-z])/)) g.keys.add(match.key(part));
    // Para juntar com um jogo da loja vale o nome com o ano ("Resident Evil 4 (2005)" ≠ o remake).
    if(parsed.year) {g.yearKeys=(g.yearKeys??new Set()).add(match.key(base+" "+parsed.year));(g.years??=new Set()).add(Number(parsed.year));}
  }
  // Segunda passada: um jogo sem appid cujo nome-base é igual ao de um jogo já identificado se junta a ele.
  const mergeKeys=g=>g.yearKeys?.size?[...g.yearKeys]:[...g.keys];
  const steamByKey=new Map(), idsByKey=new Map();
  for(const [id,g] of groups) if(/^\d+$/.test(id)) for(const k of [...g.keys,...(g.yearKeys??[])]) {
    if(!steamByKey.has(k)) steamByKey.set(k,id);
    (idsByKey.get(k)??idsByKey.set(k,new Set()).get(k)).add(id);
  }
  // Sem jogo da loja com o mesmo nome+ano, vale o nome sozinho quando ele aponta para um único jogo
  // ("GTA 5 / Grand Theft Auto V (2015)" → GTA V); nomes ambíguos (Resident Evil 4 de 2005 × remake) ficam separados.
  const nearYear=(g,id)=>{const y=yearOf(meta(id)?.release);return !y||!g.years?.size||[...g.years].some(v=>Math.abs(v-y)<=1);};
  const uniqueByKey=(g,k)=>{const ids=idsByKey.get(k);if(ids?.size!==1)return null;const id=[...ids][0];return nearYear(g,id)?id:null;};
  for(const [id,g] of [...groups]) {
    if(/^\d+$/.test(id)) continue;
    const target=mergeKeys(g).map(k=>steamByKey.get(k)).find(Boolean)
      ?? (g.yearKeys?.size?[...g.keys].map(k=>uniqueByKey(g,k)).find(Boolean):null);
    if(!target) continue;
    const t=group(target);
    t.rows.push(...g.rows);
    for(const [b,n] of g.bases) t.bases.set(b,(t.bases.get(b)??0)+n);
    for(const k of g.keys) t.keys.add(k);
    groups.delete(id);
    for(const [from,to] of moved) if(to===id) moved.set(from,target);
    moved.set(id,target);
  }
  // Uma linha idêntica em duas fontes iguais (mesma fonte importada duas vezes) aparece uma vez só.
  for(const g of groups.values()) {
    if(g.rows.length<2) continue;
    const seen=new Set();
    g.rows=g.rows.filter(r=>{const k=r.downloadSourceName+"\u0000"+r.title+"\u0000"+(r.uris.length?unpackUri(r.uris[0]):"");if(seen.has(k))return false;seen.add(k);return true;});
  }
  for(const g of groups.values()) g.rows.sort((a,b)=>(Date.parse(b.uploadDate||"")||0)-(Date.parse(a.uploadDate||"")||0));
  const resolveId=id=>{id=String(id);return groups.has(id)?id:(moved.get(id)??id);};
  /** Nome exibido: nome da loja (metadados > índice); sem appid, o nome-base mais frequente nas fontes. */
  function titleOf(id) {
    const m=/^\d+$/.test(id)?meta(id):null;
    if(m?.name) return m.name;
    const named=/^\d+$/.test(id)?index?.name(id):null;
    if(named) return named;
    const g=groups.get(id);
    if(!g) return null;
    return [...g.bases].sort((a,b)=>b[1]-a[1]||a[0].length-b[0].length)[0][0];
  }
  const genresOf=m=>(m?.tags??[]).slice().sort((a,b)=>b[1]-a[1]).map(([tag])=>tagName(tag)).filter(Boolean).slice(0,3);
  // Arte provisória para jogo sem imagem (fora da loja, ex.: lançamento novo ainda sem página):
  // a do jogo mais parecido do próprio catálogo — mesma série pelo começo do nome ("Grand Theft
  // Auto VI" → GTA V), o mais popular entre os que têm imagem. Índice montado uma vez, sob demanda.
  let seriesIndex=null;
  const WORDS=k=>k.split(" ").filter(w=>w&&w!=="the");
  function buildSeriesIndex(){
    seriesIndex=new Map();
    for(const id of groups.keys()){
      if(!/^\d+$/.test(id)||!art(id))continue;
      const words=WORDS(match.key(titleOf(id)??""));
      const pop=meta(id)?.reviews?.count??0;
      for(let n=1;n<=Math.min(4,words.length);n++){
        const prefix=words.slice(0,n).join(" ");
        const hit=seriesIndex.get(prefix);
        if(!hit||pop>hit.pop)seriesIndex.set(prefix,{id,pop});
      }
    }
  }
  const similarCache=new Map();
  function similarArt(id){
    if(similarCache.has(id))return similarCache.get(id);
    if(!seriesIndex)buildSeriesIndex();
    const words=WORDS(match.key(titleOf(id)??""));
    let found=null;
    // Pelo menos 2 palavras em comum (ou 1 palavra longa e incomum), da mais longa para a mais curta.
    for(let n=Math.min(4,words.length);n>=1&&!found;n--){
      if(n===1&&(words.length<1||words[0].length<6))break;
      const hit=seriesIndex.get(words.slice(0,n).join(" "));
      if(hit&&hit.id!==id)found=hit.id;
    }
    const result=found?{id:found,title:titleOf(found),art:art(found),genres:genresOf(meta(found))}:null;
    similarCache.set(id,result);
    return result;
  }
  function item(rawId) {
    const id=resolveId(rawId);
    const g=groups.get(id);
    const steam=/^\d+$/.test(id);
    if(!g && !(steam && index?.has(id))) return null;
    const m=steam?meta(id):null;
    const media=steam ? "https://cdn.akamai.steamstatic.com/steam/apps/"+id+"/" : "";
    const cdn=n=>media?media+n:null;
    return {shop:"steam",objectId:id,id,title:titleOf(id),genres:genresOf(m),releaseYear:yearOf(m?.release),
      downloadSources:[...new Set((g?.rows||[]).map(r=>r.downloadSourceName))],
      libraryImageUrl:cdn("header.jpg"),iconUrl:null,capsuleImageUrl:cdn("capsule_616x353.jpg"),libraryHeroImageUrl:cdn("library_hero.jpg"),
      coverImageUrl:cdn("library_600x900.jpg"),logoImageUrl:cdn("logo.png"),logoPosition:null,description:m?.desc??null,uri:"hydralivre://game/steam/"+id,
      releaseDate:m?.release??null,reviews:m?.reviews?{percent:m.reviews.percent,count:m.reviews.count,score:m.reviews.score}:null,
      // Arte e gêneros do jogo mais parecido: a interface monta a capa provisória quando o jogo não tem
      // imagem própria ou quando todas as imagens falham (links da loja que mudaram, jogo ainda não lançado).
      fallbackArt:fallbackOf(id)};
  }
  function fallbackOf(id){
    const similar=similarArt(id);
    if(!similar?.art)return null;
    return {image:similar.art.hero||similar.art.capsule||similar.art.cover||null,cover:similar.art.library||similar.art.cover||null,
      similarTitle:similar.title,similarId:similar.id,genres:similar.genres};
  }
  // Relevância da busca: nome exato > começa com > alguma palavra começa com > contém (inclusive
  // apelidos das fontes e siglas: "gta" acha "Grand Theft Auto ...", "rdr 2" acha "Red Dead Redemption 2").
  const searchCache=new Map();
  function searchKeys(id) {
    const name=titleOf(id)??"";
    const hit=searchCache.get(id);
    if(hit && hit.name===name) return hit;
    const title=match.key(name);
    const keys=[...new Set([title,...groups.get(id).keys])];
    const short=[...new Set(keys.flatMap(match.acronyms))];
    const entry={name,title,keys,short};
    searchCache.set(id,entry);
    return entry;
  }
  function relevance(id,q) {
    if(!q) return 0;
    const {title,keys,short}=searchKeys(id);
    if(keys.includes(q)) return 6;
    if(title.startsWith(q+" ")||title.startsWith(q)) return 5;
    if(keys.some(k=>k.startsWith(q))) return 4;
    if(short.some(k=>k===q||k.startsWith(q+" "))) return 3.5;
    const words=q.split(" ");
    const hasAll=k=>{const ws=k.split(" ");return words.every(w=>ws.some(x=>x.startsWith(w)));};
    if(hasAll(title)) return 3;
    if(keys.some(hasAll)) return 2;
    if(short.some(k=>k.startsWith(q))) return 1.5;
    // Trecho no meio de uma palavra só para buscas maiores ("craft" em "Minecraft").
    if(q.length>=4 && keys.some(k=>k.includes(q)||(q.length>=6&&match.compact(k).includes(match.compact(q))))) return 0.5;
    return -1;
  }
  const popularity=id=>meta(id)?.reviews?.count ?? 0;
  // Nota com poucas análises puxada para a média (60%), para não pôr no topo jogo com 3 análises.
  const rating=id=>{const r=meta(id)?.reviews;if(!r||!r.count)return 0;return (r.percent*r.count+60*50)/(r.count+50);};
  function search(q={}) {
    const needle=match.key(String(q.title ?? q.query ?? ""));
    const selected=q.downloadSourceFingerprints?.length ? q.downloadSourceFingerprints : null;
    const tags=(q.tags||[]).map(Number).filter(Boolean);
    const genres=(q.genres||[]).map(x=>String(x).toLowerCase());
    const gte=q.releaseYear?.gte, lte=q.releaseYear?.lte;
    const scored=[];
    for(const [id,g] of groups) {
      if(selected && !g.rows.some(r=>selected.includes(r.downloadSourceId))) continue;
      const m=/^\d+$/.test(id)?meta(id):null;
      if(tags.length && !tags.every(t=>(m?.tags??[]).some(([tag])=>tag===t))) continue;
      if(genres.length && !genres.every(n=>(m?.tags??[]).some(([tag])=>String(tagName(tag)??"").toLowerCase()===n))) continue;
      if(gte||lte){const y=yearOf(m?.release);if(!y||(gte&&y<gte)||(lte&&y>lte))continue;}
      const score=relevance(id,needle);
      if(needle && score<0) continue;
      scored.push([id,score]);
    }
    const desc=q.sortOrder!=="asc";
    const by={
      alphabetical:(a,b)=>String(titleOf(a[0])).localeCompare(String(titleOf(b[0]))),
      releaseDate:(a,b)=>(meta(a[0])?.release??0)-(meta(b[0])?.release??0),
      hydraScore:(a,b)=>rating(a[0])-rating(b[0]),
      reviewScore:(a,b)=>rating(a[0])-rating(b[0]),
      popularity:(a,b)=>popularity(a[0])-popularity(b[0]),
    }[q.sortBy] ?? ((a,b)=>popularity(a[0])-popularity(b[0]));
    const order=(a,b)=>desc?by(b,a):by(a,b);
    scored.sort((a,b)=>(needle && (!q.sortBy || q.sortBy==="popularity") ? b[1]-a[1] : 0) || order(a,b) || groups.get(b[0]).rows.length-groups.get(a[0]).rows.length || String(titleOf(a[0])).localeCompare(String(titleOf(b[0]))));
    const start=Math.max(0,Number(q.skip)||0),take=Math.min(150,Math.max(1,Number(q.take??q.limit)||24));
    return {edges:scored.slice(start,start+take).map(([id])=>item(id)),count:scored.length};
  }
  /** Tags presentes no catálogo (para o filtro), com contagem. */
  function tagCounts() {
    const counts=new Map();
    for(const id of groups.keys()) for(const [tag] of meta(id)?.tags??[]) counts.set(tag,(counts.get(tag)??0)+1);
    return counts;
  }
  return {search,item,title:id=>titleOf(resolveId(id)),resolve:resolveId,tagCounts,
    repacks:id=>(groups.get(resolveId(id))?.rows||[]).map(row=>({...row,uris:row.uris.map(unpackUri)})),
    // Linhas como estão na memória (links encurtados): para quem só olha título, fonte e data.
    rows:id=>groups.get(resolveId(id))?.rows||[],ids:()=>[...groups.keys()],
    // Jogos ainda sem appid da Steam (nome-base), os mais recentes primeiro — para a busca lenta na loja.
    unmatched:()=>[...groups].filter(([id])=>!/^\d+$/.test(id)).map(([id,g])=>[titleOf(id),Date.parse(g.rows[0]?.uploadDate||"")||0]).sort((a,b)=>b[1]-a[1]).map(([t])=>t),
    stats:()=>{const ids=[...groups.keys()];const local=ids.filter(i=>!/^\d+$/.test(i)).length;return {games:ids.length,steam:ids.length-local,local,rows:[...groups.values()].reduce((n,g)=>n+g.rows.length,0),multiSource:[...groups.values()].filter(g=>new Set(g.rows.map(r=>r.downloadSourceId)).size>1).length};}};
}
const MAX_SOURCE_BYTES=64*1024*1024;
/**
 * Baixa e valida uma fonte. Com "previous" faz uma requisição condicional (ETag/Last-Modified):
 * devolve null se o servidor disser que nada mudou (304).
 */
async function fetchSource(url,previous) {
  const target=new URL(url);
  if(target.protocol==="file:"){
    // Fonte salva localmente (ex.: baixada pelo navegador quando o servidor recusa o app).
    const file=require("node:url").fileURLToPath(target);
    const st=await fs.stat(file);
    if(!st.isFile())throw Error("Arquivo de fonte não encontrado");
    if(st.size>MAX_SOURCE_BYTES)throw Error("Fonte maior que 64 MiB");
    if(previous?.mtimeMs===st.mtimeMs)return null;
    const text=(await fs.readFile(file,"utf8")).replace(/^\uFEFF/,"");
    let json;
    try{json=JSON.parse(text);}catch{throw Error(/^\s*</.test(text)?"O arquivo é uma página da web salva, não o JSON da fonte":"O arquivo não é um JSON válido");}
    const s=decodeSource(json,url,previous);
    return {...s,mtimeMs:st.mtimeMs};
  }
  if(!["https:","http:"].includes(target.protocol)||target.username||target.password)throw Error("Use uma URL HTTP(S) ou um arquivo .json");
  // Usa a pilha de rede do Chromium (Electron) quando disponível.
  let http=fetch;
  try{const {net}=require("electron");if(net&&typeof net.fetch==="function")http=net.fetch.bind(net);}catch{/* fora do Electron */}
  const headers={"accept":"application/json,text/plain,*/*","user-agent":"Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36"};
  if(previous?.etag)headers["if-none-match"]=previous.etag;
  if(previous?.lastModified)headers["if-modified-since"]=previous.lastModified;
  const response=await http(target.href,{signal:AbortSignal.timeout(90000),headers});
  if(response.status===304)return null;
  if(!response.ok){
    const blocked=[401,403,429,503].includes(response.status);
    throw Error(blocked?`O servidor ${target.host} recusou o acesso (HTTP ${response.status}). Baixe o .json pelo navegador e importe o arquivo.`:`Fonte HTTP ${response.status} em ${target.host}`);
  }
  let size=0;
  const parts=[];
  for await(const part of response.body){size+=part.length;if(size>MAX_SOURCE_BYTES)throw Error("Fonte maior que 64 MiB");parts.push(part);}
  const text=Buffer.concat(parts).toString("utf8").replace(/^\uFEFF/,"");
  if(/^\s*</.test(text))throw Error(`${target.host} devolveu uma página da web, não o JSON da fonte (proteção anti-robô ou link errado). Baixe o .json pelo navegador e importe o arquivo.`);
  let json;
  try{json=JSON.parse(text);}catch{throw Error("O conteúdo não é um JSON válido");}
  const s=decodeSource(json,url,previous);
  return {...s,etag:response.headers.get("etag")??null,lastModified:response.headers.get("last-modified")??null};
}
function sourceStore(dir,options={}) {
  // options: { index: async () => índice de nomes, aliases: () => {version,map}, meta, tagName, metaVersion: () => número }
  let cached, signature;
  const fileOf=id=>path.join(dir,id+".json");
  async function read(id){try{return JSON.parse(await fs.readFile(fileOf(id),"utf8"));}catch{return null;}}
  async function write(s){
    await fs.mkdir(dir,{recursive:true});
    const dest=fileOf(s.id);
    const tmp=dest+"."+require("crypto").randomUUID();
    await fs.writeFile(tmp,JSON.stringify(s));
    await fs.rename(tmp,dest);
    cached=null;
  }
  const metaOf=({downloads,...meta})=>meta;
  async function add(url) {
    const id=hash(url);
    const s=await fetchSource(url,null);
    const previous=await read(id);
    await write(previous?{...s,addedAt:previous.addedAt}:s);
    return metaOf(s);
  }
  /**
   * Atualiza uma fonte já instalada. Devolve { changed, meta, added } — added = downloads que não
   * existiam antes. Sem mudança no servidor (304 / arquivo igual) não baixa nem regrava nada.
   */
  async function refresh(url) {
    const id=hash(url);
    const previous=await read(id);
    const s=await fetchSource(url,previous);
    if(!s){
      // Nada mudou no servidor/arquivo: não regrava a fonte inteira (eram dezenas de MB a cada hora).
      return {changed:false,meta:previous?metaOf(previous):null,added:[]};
    }
    const before=new Set((previous?.downloads??[]).map(row=>row.id));
    const added=s.downloads.filter(row=>!before.has(row.id));
    const changed=!previous||added.length>0||before.size!==s.downloads.length;
    await write(s);
    return {changed,meta:metaOf(s),added};
  }
  // Novos casamentos da busca na loja (aliases) chegam aos poucos em segundo plano; refazer o
  // catálogo inteiro a cada um (reler todas as fontes e casar ~25 mil títulos) pesava muito.
  // Por isso: fontes mudaram → refaz já; só aliases novos → no máximo a cada 3 min (ou com fresh).
  let builtAt=0, building=null;
  const ALIAS_REBUILD_MS=3*60*1000;
  async function catalogue(ids,{fresh=false}={}) {
    const keys=ids.filter(id=>/^[a-f0-9]{64}$/.test(id)).sort();
    const index=await options.index?.();
    const al=options.aliases?.();
    const base=keys.join()+"|"+(index?.size ?? 0);
    const sig=base+"|"+(al?.version ?? 0);
    if(cached && signature===sig)return cached;
    if(cached && !fresh && signature?.startsWith(base+"|") && Date.now()-builtAt<ALIAS_REBUILD_MS)return cached;
    if(building && building.sig===sig)return building.job;
    const job=(async()=>{
      const sources=(await Promise.all(keys.map(read))).filter(Boolean);
      const built=createCatalogue(sources,{index,aliases:al?.map,meta:options.meta,tagName:options.tagName,art:options.art});
      cached=built;signature=sig;builtAt=Date.now();
      // As fontes lidas do disco (dezenas de MB) já viraram catálogo: quem usa pode liberar a sobra.
      options.onBuilt?.();
      return built;
    })().finally(()=>{if(building?.job===job)building=null;});
    building={sig,job};
    return job;
  }
  // releaseCatalogue: modo leve (o catalogo montado e refeito na proxima consulta).
  /** Backup: a fonte no formato original da Hydra Library ({ name, downloads }), como está neste PC. */
  async function exportRaw(id){
    const s=await read(id);
    if(!s)return null;
    return {name:s.name,downloads:s.downloads.map(row=>({title:row.title,uris:row.uris,uploadDate:row.uploadDate,fileSize:row.fileSize,...(row.steamId?{steamId:row.steamId}:{})}))};
  }
  /** Restauração do backup: grava a fonte com o mesmo ID (o arquivo original pode não existir neste PC). */
  async function importRaw(url,json){
    const id=hash(url);
    const previous=await read(id);
    const s=decodeSource(json,url,previous);
    await write(previous?{...s,addedAt:previous.addedAt,mtimeMs:previous.mtimeMs}:s);
    return metaOf(s);
  }
  /** Data e tamanho dos arquivos das fontes: muda sempre que uma delas é regravada (sem ler o conteúdo). */
  async function fileSignature(ids){
    const parts=await Promise.all([...ids].sort().map(async id=>{const st=await fs.stat(fileOf(id)).catch(()=>null);return id+":"+(st?st.size+":"+Math.round(st.mtimeMs):"0");}));
    return parts.join("|");
  }
  return {add,refresh,catalogue,exportRaw,fileSignature,importRaw,releaseCatalogue:()=>{cached=null;signature=null;builtAt=0;},info:async id=>{const s=await read(id);return s?metaOf(s):null;}};
}
module.exports={decodeSource,createCatalogue,sourceStore,parseSourceInput};

