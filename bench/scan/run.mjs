// Runs the Mote scanner and a hand-written JavaScript one on the same text.
//   mote build bench/scan/app.mote --out /tmp/x --single && node tests/real.mjs /tmp/x/index.html bench/scan/run.mjs
export default async (page) => {
  const line = `const total = items.reduce((sum, it) => sum + it.price * 1.0825, 0); // tax "included" 'here'\n`;
  const text = line.repeat(50000);
  await page.eval(`(()=>{self.__text=${JSON.stringify(line)}.repeat(50000);const e=document.querySelector('#in');e.value=self.__text;e.dispatchEvent(new Event('change',{bubbles:true}))})()`);
  for (let i = 0; i < 200 && !(await page.eval(`document.querySelector('#took').textContent != ''`)); i++) await page.sleep(100);
  const mote = Number(await page.eval(`document.querySelector('#took').textContent`)), hc = await page.eval(`document.querySelector('#counts').textContent`);
  const js = await page.eval(`(()=>{const W=c=>(c>="a"&&c<="z")||(c>="A"&&c<="Z")||c=="_"||c=="$",D=c=>c>="0"&&c<="9";const scan=s=>{let w=0,nu=0,st=0,no=0,m=0,i=0;const n=s.length;while(i<n){const c=s[i];if(c==" "||c=="\\n"||c=="\\t")i++;else if(W(c)){i++;while(i<n&&(W(s[i])||D(s[i])))i++;w++}else if(D(c)){i++;while(i<n&&(D(s[i])||s[i]=="."))i++;nu++}else if(c=='"'||c=="'"){i++;while(i<n&&s[i]!=c){if(s[i]=="\\\\")i++;i++}i++;st++}else if(c=="/"&&i+1<n&&s[i+1]=="/"){while(i<n&&s[i]!="\\n")i++;no++}else{i++;m++}}return[w,nu,st,no,m]};let best=1e9,got;for(let k=0;k<7;k++){const t0=performance.now();got=scan(self.__text);best=Math.min(best,performance.now()-t0)}return [best,got.join(",")]})()`);
  return [`text: ${text.length} characters, ${50000} lines`, `same counts: ${hc == js[1]} (${hc})`, `Mote ${mote.toFixed(1)} ms, hand-written JavaScript ${js[0].toFixed(1)} ms: ${(mote / js[0]).toFixed(2)} times`];
};
