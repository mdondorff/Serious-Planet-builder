const fs=require("fs");const t=fs.readFileSync(process.argv[2],"utf8").split("\n");
let head="";const rows={};const out=[];
const groups={"fine 250-660 m (2.5-6.5 cells)":[0,4],"mid 660-1120 m (6.5-11)":[4,9],"coarse 1.1-3 km (11-30)":[9,12]};
function flush(){ if(!head)return; for(const [g,[a,b]] of Object.entries(groups)){ const r={};for(const k of ["base","s0","final","d5","d7"]){let sa=0,sb=0;for(let i=a;i<b;i++){sa+=rows[k][i][0]**2;sb+=rows[k][i][1]**2;}r[k]=[Math.sqrt(sa),Math.sqrt(sb)];}
 for(const m of [0,1]){const d5=r.d5[m],d7=r.d7[m];out.push([head,g,m?"all dirs":"+-20 deg of 43.5",r.base[m].toFixed(2),r.s0[m].toFixed(2),r.final[m].toFixed(2),d5.toFixed(2),d7.toFixed(2),(100*d7*d7/(d5*d5+d7*d7)).toFixed(0)+"%"].join(" | "));}}}
for(const l of t){ if(l.startsWith("###")){flush();head=l.slice(4);for(const k in rows)delete rows[k];continue;}
 const m=l.match(/^(base|s0|final|d5|d7)\s+(.*)$/); if(m){rows[m[1]]=[...m[2].matchAll(/([\d.]+)\(([\d.]+)\)/g)].map(x=>[+x[1],+x[2]]);} }
flush();console.log("place | band | dirs | B | S0 | B+L | d5 (S0-B) | d7 (K7) | K7 share of d5+d7 energy\n"+out.join("\n"));
