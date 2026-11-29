// What a large chat app asked of sound and of the page's own face (tests/media_page/app.mote).
// The browser has a pretend microphone (it beeps), lets it be used unasked, and keeps its own
// rule about sound: none until the page was pressed.
export default async (page) => {
  const out = [];
  const q = (js) => page.eval(js);
  const text = (id) => q(`document.querySelector('#${id}')?.textContent ?? 'no #${id}'`);
  const press = async (id) => {
    await q(`document.querySelector('#${id}').scrollIntoView({block:'center'})`);
    await page.click(`#${id}`);
    await page.sleep(60);
  };
  // Waits until `js` is true (at most `ms`), and says whether it came to be.
  const until = async (js, ms = 4000) => {
    for (let t = 0; t < ms; t += 50) {
      if (await q(js)) return true;
      await page.sleep(50);
    }
    return false;
  };
  const words = async (id) => (await text(id)).split(" ");
  const player = (js) => q(`(p=>${js})(document.querySelector('#player'))`);

  // What the page asks the browser to sound, and to put on the app's icon, is written down as it
  // is asked: nobody can hear a test. (Where the browser has no badge, the list stands in for one.)
  await page.send("Page.addScriptToEvaluateOnNewDocument", {
    source: `(()=>{
      self.heard = [];
      const start = AudioBufferSourceNode.prototype.start, connect = AudioNode.prototype.connect;
      AudioBufferSourceNode.prototype.start = function (...a) {
        const one = { seconds: +this.buffer.duration.toFixed(2), loop: this.loop, volume: this.volume ?? 1, on: true };
        self.heard.push(one);
        this.addEventListener("ended", () => (one.on = false));
        return start.apply(this, a);
      };
      AudioNode.prototype.connect = function (to, ...a) {
        if (this instanceof AudioBufferSourceNode && to instanceof GainNode) this.volume = +to.gain.value.toFixed(2);
        return connect.call(this, to, ...a);
      };
      self.badges = [];
      navigator.setAppBadge = (n) => (self.badges.push(n), Promise.resolve());
      navigator.clearAppBadge = () => (self.badges.push("none"), Promise.resolve());
    })()`,
  });
  await page.reload();
  const heard = () => q(`heard.map(h=>\`\${h.seconds}s\${h.loop?' looping':''} at volume \${h.volume}: \${h.on?'sounding':'over'}\`).join('; ') || 'nothing'`);

  out.push("-- before anything was pressed");
  await page.sleep(500);
  out.push("`sound.ready`: " + (await text("ready")) + "; the page says so: " + (await text("enable")));
  out.push("`sound.play(\"ping\")`: {played, why} is " + (await text("first")));
  out.push("a ring asked to loop: " + (await text("ringing")) + "; sounding: " + (await heard()));
  out.push("an `audio` told to play: " + (await words("playing"))[0] + ", and the element is " + ((await player("p.paused")) ? "paused" : "playing"));
  out.push("how long it is, from the browser: " + (await words("playing"))[2] + " seconds");

  out.push("-- the page's title and the app's badge");
  out.push(`at first: "${await q("document.title")}", the badge ${await q("badges.join(' ')")}`);
  await press("more");
  await press("more");
  out.push(`two unread, from \`root title=… badge=…\`: "${await q("document.title")}", the badge ${await q("badges.join(' ')")}`);
  await press("read");
  out.push(`read (\`title("")\` is the app's own, \`badge(0)\` none): "${await q("document.title")}", the badge ${await q("badges.join(' ')")}`);
  await press("named");
  out.push(`\`title("Named by hand")\` and \`badge(7)\` in an action: "${await q("document.title")}", the badge ${await q("badges.join(' ')")}`);

  out.push("-- sounds, now that the page was pressed");
  await until(`heard.length > 0`, 2000);
  out.push("`sound.ready`: " + (await text("ready")) + "; the page's line about it: " + (await text("enable")));
  out.push("the ring that waited began by itself: " + (await heard()));
  await press("hush");
  await page.sleep(80);
  out.push("`sound.stop(\"call\")`: " + (await heard()));
  await q("heard.length = 0");
  await press("ping");
  await page.sleep(80);
  out.push("a tone: {played, why} is " + (await text("last")).trim() + "; " + (await heard()));
  await until(`heard.every(h => !h.on)`, 2000);
  out.push("and when it has rung out: " + (await heard()));
  await q("heard.length = 0");
  await press("ring");
  await press("ring");
  await page.sleep(80);
  out.push("the same id played twice is one sound, the second: " + (await heard()));
  await q("heard.length = 0");
  await press("bytes");
  await until(`heard.length > 0`, 2000);
  out.push("bytes (a WAV of two seconds): " + (await text("last")).trim() + "; " + (await heard()));
  await press("address");
  await until(`heard.length > 1`, 2000);
  out.push("an address, under the id the bytes play under: " + (await heard()));
  await press("hush-all");
  await page.sleep(80);
  out.push("`sound.stop()`: " + (await heard()) + "; `sound.error`: \"" + (await text("sound-error")) + "\"");
  await q("heard.length = 0");
  await press("nowhere");
  await until(`document.querySelector('#sound-error').textContent != ''`, 2000);
  out.push("an address with nothing at it: " + (await text("last")).trim() + " at once, then `sound.error`: " + (await text("sound-error")));
  await press("noise");
  await until(`document.querySelector('#sound-error').textContent.startsWith('sound: could')`, 2000);
  out.push("bytes that are no sound: `sound.error` begins \"" + (await text("sound-error")).slice(0, 29) + "\"; sounding: " + (await heard()));

  out.push("-- a microphone, recorded");
  await press("record");
  await until(`+document.querySelector('#rec').textContent.split(' ')[1] >= 1.2`);
  let [state, time] = await words("rec");
  out.push(`after a second and a bit: ${state}, time ${+time >= 1.2 && +time < 2.5 ? "runs" : time}, a level above 0 was seen: ${+(await text("loudest")) > 0}`);
  await press("pause");
  [state, time] = await words("rec");
  await page.sleep(400);
  let [, later, level] = await words("rec");
  out.push(`paused: ${state}, the time stands still: ${time === later}, level ${level}`);
  await press("resume");
  await until(`+document.querySelector('#rec').textContent.split(' ')[1] >= ${+time + 0.5}`);
  [state, later] = await words("rec");
  out.push(`resumed: ${state}, the time goes on from where it was: ${+later >= +time + 0.5 && +later < +time + 1.5}`);
  await press("stop");
  await until(`document.querySelector('#clip').textContent != 'no clip'`);
  let [size, type, length, peaks, top] = await words("clip");
  [state, time] = await words("rec");
  out.push(`stopped: ${state}; bytes: ${+size > 500}; type ${type}; as long as the time said: ${Math.abs(+length - +time) < 0.06 && Math.abs(+length - +later) < 0.4}; twenty peaks a second: ${Math.abs(+peaks - +length * 20) <= 4}; the loudest of them above 0: ${+top > 0}`);
  await q("heard.length = 0");
  await press("replay");
  await until(`heard.length > 0`, 2000);
  out.push("`sound.play(clip.bytes)`: " + (await text("last")).trim() + ", and what sounds is as long as the clip: " + (await q(`Math.abs(heard[0].seconds - ${+length}) < 0.3`)));
  await press("again");
  await page.sleep(100);
  out.push("`stop()` again gives the same clip: " + ((await text("clip")).startsWith(size + " ") && (await text("again-why")) === ""));
  await press("record");
  await page.sleep(300);
  await press("drop");
  out.push("let go with `cancel()`: " + (await words("rec"))[0]);
  await press("again");
  await page.sleep(100);
  out.push("and `stop()` then fails: " + (await text("again-why")));
  await press("as-nope");
  await until(`document.querySelector('#asked').textContent != ''`);
  out.push("asked for a kind nobody writes, it records as: " + (await text("asked")));

  out.push("-- a microphone, only measured");
  await press("listen");
  await until(`+document.querySelector('#heard').textContent > 0`, 3000);
  out.push("a level above 0 was seen: " + (+(await text("heard")) > 0));
  await press("deaf");
  await page.sleep(120);
  out.push("stopped: level " + (await text("ear")) + "");

  out.push("-- an `audio` led from the page");
  await press("play");
  await until(`+document.querySelector('#playing').textContent.split(' ')[1] > 0.3`);
  let [on, pos, , ends] = await words("playing");
  out.push(`pressed play: ${on}, the element plays: ${!(await player("p.paused"))}, \`at\` follows it: ${+pos > 0.3 && Math.abs(+pos - (await player("p.currentTime"))) < 0.2}`);
  await press("hold");
  [on, pos] = await words("playing");
  out.push(`held: ${on}, the element is paused: ${await player("p.paused")}, \`at\` is where it stopped: ${Math.abs(+pos - (await player("p.currentTime"))) < 1e-6}`);
  await press("seek");
  await page.sleep(100);
  out.push(`\`at = 1.5\`: the element is at ${await player("p.currentTime")}, and still paused: ${await player("p.paused")}`);
  await press("soft");
  await press("fast");
  out.push(`volume ${await player("p.volume")}, rate ${await player("p.playbackRate")}`);
  await press("play");
  await until(`document.querySelector('#playing').textContent.endsWith(' 1')`);
  [on, pos, , ends] = await words("playing");
  out.push(`played to its end: playing ${on}, at ${pos}, \`ended\` ran ${ends} time`);
  await press("play");
  await until(`document.querySelector('#playing').textContent.endsWith(' 2')`);
  [on, pos, , ends] = await words("playing");
  out.push(`played again from its end, it starts over: \`ended\` ran ${ends} times, playing ${on}`);
  // The browser's own controls are heard too.
  await player("(p.currentTime=0.5,p.play())");
  await page.sleep(150);
  [on, pos] = await words("playing");
  out.push(`started by the browser's own controls: playing ${on}, at past 0.5: ${+pos >= 0.5}`);
  await press("hold");

  out.push("-- uploads");
  await press("sign-in");
  await page.sleep(300);
  await press("plain");
  await until(`document.querySelector('#kept').textContent == '1'`);
  out.push(`\`files.upload(data, name)\` as before: \`files.progress\` ${await text("progress")}, rows that took a file: ${await text("kept")}`);
  // A megabyte a second, so that there is time to look.
  await page.send("Network.enable");
  await page.send("Network.emulateNetworkConditions", { offline: false, latency: 0, downloadThroughput: -1, uploadThroughput: 1048576 });
  await press("one");
  await press("two");
  await until(`+document.querySelector('#up-one').textContent.split(' ')[1] > 0.2 && +document.querySelector('#up-two').textContent.split(' ')[1] > 0.05`);
  const [oneState, oneSent] = await words("up-one");
  const [twoState, twoSent] = await words("up-two");
  out.push(`two at once (1 MB and 3 MB): the first ${oneState}, the second ${twoState}; each part way: ${+oneSent > 0 && +oneSent < 1 && +twoSent > 0 && +twoSent < 1}; the smaller is further: ${+oneSent > +twoSent}; \`files.progress\` was left alone: ${await text("progress")}`);
  await press("cancel-two");
  await page.sleep(100);
  out.push(`the second cancelled: ${(await words("up-two"))[0]}, its action failed with "${await text("two-why")}"`);
  await until(`document.querySelector('#up-one').textContent == 'done 1'`, 6000);
  out.push(`the first went on: ${await text("up-one")}; rows that took a file: ${await text("kept")}`);
  await page.send("Network.emulateNetworkConditions", { offline: false, latency: 0, downloadThroughput: -1, uploadThroughput: -1 });
  await press("too-early");
  await page.sleep(150);
  out.push("cancelled before it was sent: " + (await text("early")));
  return out;
};
