;(() => {
  'use strict';
  const $ = id => document.getElementById(id);
  const audio = $('audio'), canvas = $('canvas'), player = $('player');
  const seek = $('seek'), volume = $('volume'), drawer = $('drawer');
  const paths = {
    play: 'M6 4Q6 2.5 7.5 3.5L20 11Q21.5 12 20 13L7.5 20.5Q6 21.5 6 20Z',
    pause: 'M5.5 4h4v16h-4zM14.5 4h4v16h-4z',
    replay: 'M4 10a8.2 8.2 0 1 1 1.8 7.4M4 4v6h6',
    prev: 'M5 5v14m14-14L9 12l10 7Z', next: 'M19 5v14M5 5l10 7-10 7Z',
    sound: 'M3 9h4l5-4v14l-5-4H3Zm13-1a5.8 5.8 0 0 1 0 8m3-11a10 10 0 0 1 0 14',
    mute: 'M3 9h4l5-4v14l-5-4H3Zm13 0 6 6m0-6-6 6',
    cc: 'M4 5h16q2 0 2 2v10q0 2-2 2H4q-2 0-2-2V7q0-2 2-2ZM10 10c-5-4-5 8 0 4m8-4c-5-4-5 8 0 4',
    chapters: 'M4 5h1m4 0h11M4 12h1m4 0h11M4 19h1m4 0h11',
    full: 'M3 9V4h6m6 0h6v5m0 6v5h-6M9 20H3v-5',
    exit: 'M3 9h6V4m6 0v5h6m0 6h-6v5m-6 0v-5H3',
    close: 'M6 6l12 12M6 18 18 6'
  };
  function icon(id, name, label) {
    const button = $(id);
    const ns = 'http://www.w3.org/2000/svg';
    const svg = document.createElementNS(ns, 'svg');
    svg.setAttribute('viewBox','0 0 24 24');
    svg.setAttribute('aria-hidden','true');
    const path = document.createElementNS(ns, 'path');
    path.setAttribute('d', paths[name]);
    if (name === 'replay') path.setAttribute('style','fill:none');
    svg.appendChild(path);
    button.replaceChildren(svg);
    button.title = label;
    button.setAttribute('aria-label',label);
  }
  const clamp = (x,min,max) => Math.max(min, Math.min(max,x));
  const time = s => String(Math.floor(s/60)).padStart(2,'0') + ':' + String(Math.floor(s%60)).padStart(2,'0');
  const clock = el => el.style.setProperty('--pos', 100 * el.valueAsNumber / Math.max(1, +el.max) + '%');
  let data, draw, last = -1, shot = -1, cc = true, ready = false;
  let raf = 0, idle, toast, dragging = false, resumeDrag = false, resumeMenu = false;
  let blobUrl;
  const entries = [];
  function notify(label) {
    clearTimeout(toast);
    $('notice').textContent = label;
    $('notice').hidden = false;
    toast = setTimeout(() => { $('notice').hidden = true; }, 1550);
  }
  function fail(message, error) {
    if (error) console.error(error);
    ready = false;
    audio.pause();
    cancelAnimationFrame(raf);
    clearTimeout(idle);
    $('heading').hidden = $('controls').hidden = true;
    $('info').textContent = message;
    $('retry').hidden = false;
    $('message').hidden = false;
  }
  $('retry').onclick = () => location.reload();
  function reveal() {
    player.classList.remove('quiet');
    clearTimeout(idle);
    if (!audio.paused && !dragging && !drawer.open) {
      idle = setTimeout(() => {
        if (!$('controls').querySelector(':focus-visible')) player.classList.add('quiet');
      }, 2500);
    }
  }
  function shotAt(frame) {
    let lo = 0, hi = data.shots.length;
    while (lo+1 < hi) {
      const mid = (lo+hi) >> 1;
      if (data.shots[mid]._first <= frame) lo = mid;
      else hi = mid;
    }
    return lo;
  }
  const frameAt = seconds => clamp(Math.floor(seconds * data.fps + .001), 0, data.frames - 1);
  function paint(frame, force = false) {
    if (!ready || (!force && last === frame)) return;
    try { draw(frame, cc); }
    catch (error) { fail('这一帧未能显示。请重新打开完整的动画文件。', error); return; }
    last = frame;
    seek.value = frame;
    clock(seek);
    const stamp = time(frame / data.fps);
    if ($('elapsed').textContent !== stamp) {
      $('elapsed').textContent = stamp;
      seek.setAttribute('aria-valuetext', stamp + ' / ' + $('duration').textContent);
    }
    const next = shotAt(frame);
    if (next !== shot) {
      entries[shot]?.removeAttribute('aria-current');
      shot = next;
      entries[shot].setAttribute('aria-current','true');
      $('now').textContent = '第 ' + (shot+1) + ' 幕 · ' + (data.shots[shot].label || '未命名');
      $('prev').disabled = shot === 0;
      $('next').disabled = shot === entries.length - 1;
    }
  }
  // The audio timeline owns playback. Never advance the frame on a timer.
  function tick() {
    if (!ready || audio.paused || dragging) return;
    paint(frameAt(audio.currentTime));
    if (ready) raf = requestAnimationFrame(tick);
  }
  function playback() {
    cancelAnimationFrame(raf);
    if (!ready) return;
    if (audio.ended) {
      paint(data.frames - 1);
      icon('play','replay','重新播放');
    } else if (audio.paused) {
      if (!dragging) paint(frameAt(audio.currentTime));
      icon('play','play','播放（空格）');
    } else {
      icon('play','pause','暂停（空格）');
      tick();
    }
    reveal();
  }
  function jump(frame) {
    if (!ready) return;
    frame = clamp(Math.round(frame), 0, data.frames - 1);
    audio.currentTime = frame / data.fps;
    paint(frame);
    reveal();
  }
  function chapter(index) {
    jump(data.shots[clamp(index,0,data.shots.length - 1)]._first);
  }
  async function play() {
    if (!ready) return;
    try {
      if (audio.ended) jump(0);
      await audio.play();
    } catch (err) {
      if (err.name === 'AbortError') return;
      if (err.name === 'NotAllowedError') notify('请点击播放按钮开始');
      else fail('语音未能播放，请用新版浏览器打开完整的动画文件。',err);
    }
  }
  function toggle() {
    if (!ready) return;
    if (audio.paused) play();
    else audio.pause();
  }
  for (const evt of ['play','pause','ended']) audio.addEventListener(evt, playback);
  audio.onseeked = () => {
    if (ready && !dragging && !audio.ended) paint(frameAt(audio.currentTime));
  };
  audio.ontimeupdate = () => {
    if (ready && !audio.paused && !dragging && document.visibilityState === 'visible') paint(frameAt(audio.currentTime));
  };
  document.addEventListener('visibilitychange', () => {
    if (!document.hidden && ready && !audio.paused) playback();
  });
  $('play').onclick = toggle;
  $('prev').onclick = () => chapter(shot - 1);
  $('next').onclick = () => chapter(shot + 1);
  canvas.onclick = e => {
    if (e.pointerType === 'touch' && player.classList.contains('quiet')) reveal();
    else toggle();
  };
  player.addEventListener('pointermove', e => { if (e.pointerType === 'mouse') reveal(); });
  $('controls').addEventListener('focusin', reveal);
  $('controls').addEventListener('focusout', reveal);
  function preview(frame) {
    const tip = $('preview');
    tip.textContent = time(frame/data.fps) + ' · ' + (data.shots[shotAt(frame)].label || '第 ' + (shotAt(frame)+1) + ' 幕');
    tip.style.left = clamp(100*frame/(data.frames-1 || 1), 10, 90) + '%';
    tip.hidden = false;
  }
  seek.addEventListener('pointerdown', () => {
    if (!ready || dragging) return;
    dragging = true;
    resumeDrag = !audio.paused;
    audio.pause();
    reveal();
  });
  seek.addEventListener('pointermove', e => {
    if (dragging || !ready || e.pointerType !== 'mouse') return;
    const box = seek.getBoundingClientRect();
    preview(Math.round(clamp((e.clientX - box.left) / box.width,0,1) * (data.frames-1)));
  });
  seek.onpointerleave = () => { if (!dragging) $('preview').hidden = true; };
  seek.oninput = () => {
    if (!ready) return;
    if (dragging) { paint(seek.valueAsNumber); preview(seek.valueAsNumber); }
    else jump(seek.valueAsNumber);
  };
  function finishDrag() {
    if (!dragging) return;
    dragging = false;
    $('preview').hidden = true;
    jump(seek.valueAsNumber);
    if (resumeDrag) play();
  }
  for (const evt of ['pointerup','pointercancel','blur']) window.addEventListener(evt, finishDrag);
  function sound() {
    const silent = audio.muted || audio.volume === 0;
    volume.value = silent ? 0 : audio.volume;
    clock(volume);
    volume.setAttribute('aria-valuetext', Math.round(volume.valueAsNumber*100) + '%');
    icon('mute', silent ? 'mute' : 'sound', silent ? '打开声音（M）' : '静音（M）');
  }
  function mute() {
    if (!audio.volume) { audio.volume = .6; audio.muted = false; }
    else audio.muted = !audio.muted;
  }
  audio.onvolumechange = sound;
  volume.oninput = () => { audio.muted = false; audio.volume = volume.valueAsNumber; };
  $('mute').onclick = mute;
  function captions() {
    $('cc').setAttribute('aria-pressed',String(cc));
    icon('cc','cc',cc ? '关闭字幕（C）' : '开启字幕（C）');
  }
  $('cc').onclick = () => { cc = !cc; captions(); paint(last,true); notify(cc ? '字幕已开启' : '字幕已关闭'); };
  const expanded = () => !!(document.fullscreenElement || document.webkitFullscreenElement);
  function fullIcon() {
    icon('full',expanded() ? 'exit' : 'full',expanded() ? '退出全屏（F）' : '全屏（F）');
  }
  async function fullscreen() {
    try {
      if (expanded()) await (document.exitFullscreen || document.webkitExitFullscreen).call(document);
      else await (player.requestFullscreen || player.webkitRequestFullscreen).call(player);
    } catch { notify('此浏览器无法切换全屏'); }
  }
  $('full').onclick = fullscreen;
  for (const evt of ['fullscreenchange','webkitfullscreenchange']) document.addEventListener(evt,fullIcon);
  function buildChapters() {
    $('count').textContent = '共 ' + data.shots.length + ' 幕';
    data.shots.forEach((s,i) => {
      const li = document.createElement('li');
      const button = li.appendChild(document.createElement('button'));
      button.type = 'button';
      button.appendChild(document.createElement('small')).textContent = String(i+1).padStart(2,'0');
      button.appendChild(document.createElement('span')).textContent = s.label || '第 ' + (i+1) + ' 幕';
      button.appendChild(document.createElement('time')).textContent = time(s._first / data.fps);
      button.onclick = () => { chapter(i); drawer.close(); };
      entries.push(button);
      $('scenes').appendChild(li);
    });
  }
  $('chapters').onclick = () => {
    resumeMenu = !audio.paused;
    audio.pause();
    drawer.showModal();
    entries[shot]?.scrollIntoView({block:'center'});
  };
  $('close').onclick = () => drawer.close();
  drawer.onclick = e => { if (e.target === drawer && e.clientX < drawer.getBoundingClientRect().left) drawer.close(); };
  drawer.onclose = () => { if (resumeMenu) play(); };
  document.addEventListener('keydown', e => {
    if (!ready || drawer.open || e.altKey || e.ctrlKey || e.metaKey || dragging) return;
    reveal();
    const key = e.key.toLowerCase();
    if (key === ' ' && e.target instanceof HTMLButtonElement) return;
    if (e.target === volume && ['arrowleft','arrowright','arrowup','arrowdown','home','end'].includes(key)) return;
    switch (key) {
      case ' ': case 'k': if (!e.repeat) toggle(); break;
      case 'arrowleft': case 'arrowright': jump(last + (key === 'arrowleft' ? -10 : 10) * data.fps); break;
      case 'home': jump(0); break;
      case 'end': audio.pause(); jump(data.frames - 1); break;
      case ',': case '.': audio.pause(); jump(last + (key === ',' ? -1 : 1)); break;
      case 'arrowup': case 'arrowdown':
        audio.muted = false;
        audio.volume = clamp(audio.volume + (key === 'arrowup' ? .05 : -.05), 0, 1);
        notify('音量 ' + Math.round(audio.volume * 100) + '%');
        break;
      case '[': chapter(shot - 1); break;
      case ']': chapter(shot + 1); break;
      case 'm': if (!e.repeat) mute(); break;
      case 'c': if (!e.repeat) $('cc').click(); break;
      case 'f': if (!e.repeat) fullscreen(); break;
      default: return;
    }
    e.preventDefault();
  });
  function bytes(id) {
    const tag = $(id);
    const encoded = tag.textContent.trim();
    tag.remove();
    if (Uint8Array.fromBase64) return Uint8Array.fromBase64(encoded);
    const binary = atob(encoded), output = new Uint8Array(binary.length);
    for (let i = 0; i < binary.length; ++i) output[i] = binary.charCodeAt(i);
    return output;
  }
  async function start() {
    if (!window.DecompressionStream || !window.WebAssembly || !drawer.showModal) {
      fail('浏览器版本较旧，请使用新版 Edge、Chrome 或 Firefox 打开。');
      return;
    }
    let stage = '分镜数据';
    try {
      const stream = new Blob([bytes('storyBytes')]).stream().pipeThrough(new DecompressionStream('gzip'));
      data = await new Response(stream).json();
      if (!data.shots?.length || !(data.frames > 0) || !(data.fps > 0)) throw new Error('时间轴无效');
      document.title = $('title').textContent = data.title || '纸上漫游';
      seek.max = data.frames - 1;
      seek.step = 1;
      $('duration').textContent = time(data.frames/data.fps);
      stage = '声音';
      audio.onerror = () => fail('无法读取内嵌的 Opus 配音。请用新版 Edge、Chrome 或 Firefox 打开完整文件。');
      blobUrl = URL.createObjectURL(new Blob([bytes('voiceBytes')],{type:'audio/ogg; codecs=opus'}));
      audio.src = blobUrl;
      stage = '动画引擎';
      const {instance} = await WebAssembly.instantiate(bytes('moduleBytes'), {});
      const wasm = instance.exports;
      const payload = new TextEncoder().encode(JSON.stringify({shots:data.shots, fps:data.fps, ratios:data.ratios}));
      const ptr = wasm.alloc(payload.length);
      if (!ptr) throw new Error('分配内存失败');
      new Uint8Array(wasm.memory.buffer,ptr,payload.length).set(payload);
      const reply = wasm.init(ptr,payload.length);
      const size = wasm.len();
      if (!reply || !size) throw new Error('初始化结果为空');
      const result = JSON.parse(new TextDecoder().decode(new Uint8Array(wasm.memory.buffer, reply, size)));
      if (!result.ok) throw new Error(result.error || '初始化失败');
      stage = '画面';
      draw = await window.createRenderer(canvas, data, wasm);
      if (audio.error) return;
      icon('prev','prev','上一幕（[）');
      icon('next','next','下一幕（]）');
      icon('chapters','chapters','选择分幕');
      icon('close','close','关闭选幕');
      seek.title = '左右键跳转 10 秒，逗号和句号逐帧查看';
      buildChapters();
      sound();
      fullIcon();
      captions();
      ready = true;
      $('controls').hidden = $('heading').hidden = false;
      $('message').hidden = true;
      paint(0);
      playback();
    } catch (error) {
      fail(stage + '加载失败，请用新版浏览器重新打开完整的动画文件。',error);
    }
  }
  start();
})();
