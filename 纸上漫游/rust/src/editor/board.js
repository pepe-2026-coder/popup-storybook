'use strict';
(() => {
  const $ = id => document.getElementById(id);
  const set = (el, value) => {
    const text = String(value ?? '');
    if (el.textContent !== text) el.textContent = text;
  };
  const put = (id, value) => set($(id), value);
  const show = (id, yes) => { $(id).hidden = !yes; };
  const number = value => typeof value === 'number' && Number.isFinite(value) && value >= 0;
  const n = value => number(value) ? value : 0;
  const parts = xs => xs.filter(Boolean).join(' · ');
  const digit = x => String(x).padStart(2, '0');
  const length = seconds => Math.floor(seconds / 60) + ' 分 ' + digit(Math.floor(seconds % 60)) + ' 秒';
  const when = date => date.toLocaleTimeString('zh-CN', { hour12:false });
  const message = (id, text) => { put(id, text); show(id, !!text); };
  const counts = (data, names) => parts(Object.entries(names).map(([key, label]) => n(data[key]) && (label + ' ' + data[key])));
  const voices = {
    record:['待录音','hold'], queued:['排队中','live'], recording:['录制中','live'],
    ready:['已就绪','ok'], repair:['需修复','issue'], refresh:['待复查','hold'],
    silent:['静音',''], timeline:['时间轴','']
  };
  const checks = {
    pending:['待听审','hold'], passed:['已通过','ok'],
    rejected:['已退回','issue'], repair:['记录异常','issue']
  };
  const clips = {pending:['待看片','hold'],passed:checks.passed,rejected:checks.rejected};
  const reviews = {
    accepted:'已签收', pending:'待签收', notRequired:'无需签收', blocked:'需处理'
  };
  const recordings = {
    queued:['排队中','hold'], running:['录制中','live'], recording:['录制中','live'],
    loading:['加载模型','live'], done:['批次完成','ok'], failed:['批次失败','issue'],
    interrupted:['已中断','issue'], cancelled:['已取消','']
  };
  const videoStates = {
    mixing:['音轨准备','live'], encoding:['编码中','live'], verifying:['校验音画','live'],
    done:['导出完成','ok'], failed:['导出失败','issue']
  };
  function badge(node, pair) {
    const [text, tone] = Array.isArray(pair) ? pair : ['—',''];
    set(node, text);
    const classes = 'pill' + (tone ? ' ' + tone : '');
    if (node.className !== classes) node.className = classes;
  }
  function meter(id, value, total) {
    const bar = $(id);
    const percent = total > 0 ? Math.min(100, 100 * value / total) : 0;
    if (bar.value !== percent) bar.value = percent;
    bar.hidden = !total;
    return total > 0 ? Math.floor(percent) + '%' : '';
  }
  function metric(key, value, total, unit) {
    put(key + 'N', total ? value : '—');
    put(key + 'Base', total ? '/ ' + total + ' ' + unit : '');
    put(key + 'Pct', meter(key + 'Bar', value, total));
  }
  function blockers(items) {
    const list = $('blockers');
    while (list.children.length > items.length) list.lastElementChild.remove();
    items.forEach((label, i) => {
      const node = list.children[i] || list.appendChild(document.createElement('li'));
      set(node, label);
    });
  }
  function overview(b) {
    const v = b.voice || {}, a = b.listening || {};
    const speakable = Math.max(0, n(b.total) - n(v.silent) - n(v.timeline));
    const heard = n(a.passed) + n(a.pending) + n(a.rejected) + n(a.repair);
    metric('voice', n(v.ready), speakable, '幕需配音');
    metric('listen', n(a.passed), heard, '幕可听审');
    put('voiceText', counts(v, {record:'待录', queued:'排队', recording:'录制中', repair:'需修复', refresh:'待复查', silent:'静音', timeline:'时间轴'})
      || (speakable && n(v.ready) === speakable ? '本稿配音已齐' : '暂无分幕配音'));
    put('listenText', counts(a, {pending:'待听审', rejected:'退回', repair:'记录异常'})
      || (heard ? '现有听审均通过' : '暂无可听审的录音'));
    put('gate', reviews[b.review] || '暂无记录');
    put('gateNote', b.review === 'blocked' ? '分镜或素材有待处理，请查看下方提示。' : '签收范围为图集、姿势和绑定，动画仍需单独验收。');
    const allowed = b.join?.canMix === true;
    $('next').classList.toggle('wait', !allowed);
    put('handoff', allowed ? '可进入混音预演' : b.join ? '混音前待处理' : '待核对交接条件');
    blockers(Array.isArray(b.blockers) ? b.blockers : []);
    const next = String(b.join?.next || '')
      .replaceAll(' proof --mix','做混音预演').replaceAll(' prepare','完成准备检查')
      .replaceAll(' accept','签收').replaceAll('审核员 Agent ','审核员')
      .replaceAll(' Agent ','成员').replaceAll(' build','制书');
    put('nextText', next);
  }
  function taskJob(j) {
    const finished = ['failed','done','interrupted','cancelled'].includes(j.state);
    badge($('jobPhase'), recordings[finished ? j.state : j.phase] || recordings[j.state]);
    put('jobCount', number(j.total) ? n(j.ready) + ' / ' + j.total + ' 段就绪' : '等待批次信息');
    meter('jobBar', n(j.ready), n(j.total));
    put('jobStats', parts([
      j.workers ? j.workers + ' 路' : '',
      ({cpu:'处理器',gpu:'显卡辅助'})[j.device],
      number(j.cachedTakes) && '复用 ' + j.cachedTakes,
      number(j.recorded) && '新录 ' + j.recorded,
      number(j.elapsedSec) && '用时 ' + length(j.elapsedSec)
    ]));
    const active = Object.entries(j.active || {}).map(([lane, item]) => {
      const scene = item?.scene || (typeof item === 'string' ? item : '');
      return scene && ('通道 ' + lane + ' 正在录制 ' + scene);
    });
    message('active', finished ? '' : parts(active));
    put('jobInfo', parts([j.job && '批次 ' + j.job, '仅统计本批次']));
    const issues = (Array.isArray(j.failed) ? j.failed : []).map(f =>
      typeof f === 'string' ? f : [f.scene || f.id, f.reason || f.error].filter(Boolean).join(' '));
    message('failures', issues.filter(Boolean).join('、') || j.reason);
  }
  function taskVideo(v) {
    const age = number(v.updatedAt) ? Math.floor(Date.now()/1000 - v.updatedAt) : 0;
    const stale = age > 45 && !['done','failed'].includes(v.phase);
    badge($('videoPhase'), stale ? ['进度暂未更新','hold'] : videoStates[v.phase]);
    put('videoCount', number(v.total) && v.total ? n(v.done).toLocaleString('zh-CN') + ' / ' + v.total.toLocaleString('zh-CN') + ' 帧' : '等待帧数');
    meter('videoBar', n(v.done), n(v.total));
    const codec = {h264_nvenc:'英伟达 H.264', hevc_nvenc:'英伟达 H.265', h264_qsv:'英特尔 H.264', libx264:'处理器 H.264'};
    put('videoStats', parts([({wide:'横屏',tall:'竖屏'})[v.view], codec[v.encoder] || v.encoder,
      number(v.elapsedSec) && '用时 ' + length(v.elapsedSec)]));
    put('videoInfo', parts([
      stale && '上次状态为' + (videoStates[v.phase]?.[0] || '未知'),
      !stale && v.phase === 'encoding' && number(v.etaSeconds) && '当前画幅编码约剩 ' + length(v.etaSeconds),
      v.phase === 'verifying' && '校验结束后再确认成片',
      v.phase === 'failed' && v.reason,
      number(v.updatedAt) && '上报于 ' + new Date(v.updatedAt*1000).toLocaleString('zh-CN', {hour12:false})
    ]));
  }
  for (const [id, values] of [['byVoice',voices],['byListen',checks],['byVideo',clips]]) {
    for (const [key, [label]] of Object.entries(values)) $(id).add(new Option(label, key));
  }
  const nodes = new Map();
  let human = false, showVideo = false, sceneIds = [];
  function filter() {
    const q = $('query').value.trim().toLowerCase();
    const state = $('byVoice').value, audit = $('byListen').value, clip = $('byVideo').value;
    let shown = 0;
    for (const item of nodes.values()) {
      const match = (!q || item.index.includes(q)) && (!state || item.state === state) &&
        (!audit || item.audit === audit) && (!clip || item.clip === clip);
      item.el.hidden = !match;
      if (match) shown++;
    }
    put('matches', shown === nodes.size ? shown + ' 幕' : '显示 ' + shown + ' / ' + nodes.size + ' 幕');
    show('noRows', shown === 0);
  }
  function createRow(key) {
    const el = document.createElement('tr');
    const hdr = el.appendChild(document.createElement('th'));
    hdr.scope = 'row';
    const text = el.insertCell(), duration = el.insertCell();
    const voice = el.insertCell().appendChild(document.createElement('span'));
    const listen = el.insertCell().appendChild(document.createElement('span'));
    listen.parentElement.className = 'listen';
    const video = el.insertCell().appendChild(document.createElement('span'));
    video.parentElement.className = 'clip';
    const notes = el.insertCell();
    notes.className = 'notes';
    const button = el.insertCell().appendChild(document.createElement('button'));
    button.type = 'button';
    button.className = 'openReview';
    button.setAttribute('aria-haspopup','dialog');
    button.setAttribute('aria-label','审核 ' + key);
    set(button,'审核');
    button.addEventListener('click', () => openScene(key));
    return {el,hdr,text,duration,voice,listen,video,notes,button};
  }
  function renderRows(rows) {
    sceneIds = rows.map((r,i) => String(r.id ?? i+1));
    const totals = {pending:0,passed:0,rejected:0};
    for (const r of rows) if (Object.hasOwn(totals, r.video)) totals[r.video]++;
    const total = totals.pending + totals.passed + totals.rejected;
    showVideo = human || total > 0;
    $('sceneTable').classList.toggle('withVideo',showVideo);
    show('clipColumn',showVideo);
    show('reviewColumn',human);
    show('byVideo',showVideo);
    if (!showVideo) $('byVideo').value = '';
    message('clipCount', total && parts(['视频通过 ' + totals.passed + ' / ' + total,
      counts(totals,{pending:'待看片',rejected:'退回'})]) || '');
    const tbody = $('rows'), scroll = $('scroll');
    const top = scroll.scrollTop, left = scroll.scrollLeft;
    const keep = new Set();
    rows.forEach((r, i) => {
      const key = sceneIds[i];
      const item = nodes.get(key) || createRow(key);
      nodes.set(key, item);
      keep.add(key);
      const line = Array.isArray(r.text) ? r.text.join('') : String(r.text || '');
      const notes = [r.reason, r.reviewer && '审核人　' + r.reviewer, r.rhythm && '节奏　' + r.rhythm,
        r.quality && '音质　' + r.quality, r.videoNote && '视频　' + r.videoNote].filter(Boolean).join('\n');
      set(item.hdr, key);
      set(item.text, line || '—');
      set(item.duration, number(r.duration) ? r.duration.toFixed(1) + ' 秒' : '—');
      badge(item.voice, voices[r.state]);
      badge(item.listen, checks[r.listening]);
      badge(item.video, clips[r.video]);
      item.video.parentElement.hidden = !showVideo;
      item.button.parentElement.hidden = !human;
      item.button.hidden = !human;
      set(item.notes, notes);
      item.notes.classList.toggle('red', !!r.reason || ['repair','rejected'].includes(r.listening) || r.video === 'rejected');
      item.index = (key + '\n' + line + '\n' + notes).toLowerCase();
      item.state = r.state;
      item.audit = r.listening;
      item.clip = r.video;
      if (tbody.children[i] !== item.el) tbody.insertBefore(item.el, tbody.children[i] || null);
    });
    for (const [key,item] of nodes) {
      if (!keep.has(key)) { item.el.remove(); nodes.delete(key); }
    }
    filter();
    scroll.scrollTop = top;
    scroll.scrollLeft = left;
  }
  function resetFilters() {
    for (const id of ['byVoice','byListen','byVideo','query']) $(id).value = '';
    $('scroll').scrollTop = 0;
    $('scroll').scrollLeft = 0;
    filter();
  }
  $('query').addEventListener('input', filter);
  for (const id of ['byVoice','byListen','byVideo']) $(id).addEventListener('change', filter);
  $('clear').addEventListener('click', resetFilters);

  // A review holds one immutable scene selection. Polling the table never replaces its players.
  const modal = $('review');
  const media = {audio:$('rawAudio'),video:$('reviewVideo')};
  const names = {audio:'录音',video:'视频'};
  const tabs = {audio:$('pickAudio'),video:$('pickVideo')};
  let active = null;
  function current(s) {
    return human && displayed === s.project && sceneIds.includes(s.scene);
  }
  function releaseScene() {
    if (!active) return;
    const s = active;
    active = null;
    s.request.abort();
    for (const [kind, player] of Object.entries(media)) {
      player.pause();
      player.hidden = true;
      player.removeAttribute('src');
      player.load();
      if (s[kind].url) URL.revokeObjectURL(s[kind].url);
    }
  }
  modal.addEventListener('cancel', e => { if (active?.busy) e.preventDefault(); });
  modal.addEventListener('close', releaseScene);
  $('reviewClose').addEventListener('click', () => { if (!active?.busy) modal.close(); });
  function query(s) {
    return '?project=' + encodeURIComponent(s.project) + '&scene=' + encodeURIComponent(s.scene);
  }
  async function api(s, path, options = {}) {
    const response = await fetch('./' + path, {...options,cache:'no-store',signal:s.request.signal});
    if (!response.ok) {
      const detail = await response.json().catch(() => null);
      throw new Error(detail?.error || '服务暂时无法处理此请求，请重新载入本幕。');
    }
    return response;
  }
  function reviewInfo(s, info) {
    if (String(info?.id) !== s.scene || !info.audio || !info.video) throw new Error('分幕信息不匹配，请重新载入本幕。');
    s.info = info;
    put('reviewText', (Array.isArray(info.text) ? info.text.join('') : info.text) || '本幕无台词');
    for (const kind of ['audio','video']) {
      const item = info[kind], local = s[kind];
      if (local.stamp && local.stamp !== item.stamp) {
        local.error = '此' + names[kind] + '版本已过期，请重新载入本幕并重新审核。';
      }
      badge($(kind === 'audio' ? 'audioBadge' : 'clipBadge'),
        (kind === 'audio' ? checks : clips)[item.state] || [item.available ? '待审核' : '暂无','']);
    }
  }
  function updateActions() {
    const s = active;
    if (!s) return;
    const kind = s.kind, local = s[kind], info = s.info?.[kind];
    const valid = current(s), index = sceneIds.indexOf(s.scene);
    const problem = !valid ? '工程或审核权限已变化，请关闭后重新选择。' :
      s.error || local.error || (info && !info.available && (info.reason || '当前没有可审核的' + names[kind] + '。'));
    const editable = !!(valid && !problem && !s.busy && info?.available && !local.saved);
    const allowed = editable && !!local.url && !!local.stamp && !!$('reviewer').value.trim();
    const needsAudio = kind === 'video' && info?.canPass === false;
    const needsRetake = kind === 'audio' && info?.state === 'rejected';
    $('pass').disabled = !allowed || !local.complete || needsAudio || needsRetake;
    $('reject').disabled = !allowed || !local.played || !$('reviewNote').value.trim();
    $('reviewNote').disabled = !editable;
    $('reviewer').disabled = $('reviewClose').disabled = s.busy;
    $('reviewReload').disabled = !valid || s.busy;
    $('previousScene').disabled = !valid || s.busy || index <= 0;
    $('nextScene').disabled = !valid || s.busy || index >= sceneIds.length - 1;
    for (const tab of Object.values(tabs)) tab.disabled = s.busy || !s.info;
    let prompt = '正在读取本幕审核记录…';
    if (s.info) {
      if (!local.url) prompt = kind === 'audio' ? '正在读取原声…' : '正在生成本幕视频，可能需要十几秒。';
      else if (local.complete) prompt = kind === 'audio' ? '已听完整段录音。' : '已看完整段视频。';
      else if (kind === 'audio') prompt = '请打开声音听完整段录音后再通过。发现问题可填写原因后驳回。';
      else prompt = '请看完整段视频后再通过。发现问题可填写原因后驳回。';
    }
    if (needsAudio) prompt += ' 请先通过本幕原声，再通过视频。现在可以看片并驳回。';
      if (needsRetake) prompt = '这段录音已退回。请修正或补录后，重新载入本幕复听。';
    put('mediaInfo', problem || prompt);
    $('mediaInfo').classList.toggle('problem', !!problem);
    const previous = info?.note || (info?.state === 'rejected' && info.reason);
    message('lastNote', previous ? '上次意见　' + previous : '');
    $('result').className = s.busy ? 'live' : local.saved ? 'ok' : 'issue';
    message('result', s.busy ? '正在提交' + names[kind] + '审核…' : local.result);
  }
  async function loadMedia(s, kind) {
    const info = s.info[kind], local = s[kind], player = media[kind];
    if (!info.available || local.stamp || local.error) return;
    local.stamp = info.stamp;
    try {
      if (!local.stamp) throw new Error('缺少' + names[kind] + '版本信息，请重新载入本幕。');
      const path = (kind === 'audio' ? 'audio' : 'clip') + query(s) + '&stamp=' + encodeURIComponent(local.stamp);
      const response = await api(s, path);
      const blob = await response.blob();
      if (active !== s || local.error) return;
      if (!blob.size) throw new Error(names[kind] + '文件为空，请重新载入本幕。');
      local.url = URL.createObjectURL(blob);
      player.src = local.url;
      player.hidden = s.kind !== kind;
    } catch (e) {
      if (active !== s) return;
      local.error = e instanceof TypeError ? '连接中断，请重新载入本幕。' : e.message;
    }
    updateActions();
  }
  function choose(kind) {
    const s = active;
    if (!s || s.busy) return;
    const previous = s.kind;
    if (previous !== kind) {
      media[previous].pause();
      s[previous].draft = $('reviewNote').value;
      s.kind = kind;
      $('reviewNote').value = s[kind].draft;
    }
    for (const [key, player] of Object.entries(media)) {
      player.hidden = key !== kind || !s[key].url;
      tabs[key].setAttribute('aria-pressed', String(key === kind));
    }
    put('decisionTitle', names[kind] + '审核');
    put('pass','通过' + names[kind]);
    put('reject','驳回' + names[kind]);
    updateActions();
    if (s.info && current(s)) loadMedia(s, kind);
  }
  async function openScene(scene, kind = 'audio') {
    if (!human || !sceneIds.includes(scene) || active?.busy) return;
    releaseScene();
    const s = active = {project:displayed,scene,kind,busy:false,request:new AbortController(),
      audio:{draft:''},video:{draft:''}};
    put('reviewTitle','逐幕审核 · ' + scene);
    put('reviewProject',$('title').textContent + ' · 第 ' + (sceneIds.indexOf(scene)+1) + ' / ' + sceneIds.length + ' 幕');
    put('reviewText',nodes.get(scene).text.textContent);
    $('reviewNote').value = '';
    badge($('audioBadge'));
    badge($('clipBadge'));
    choose(kind);
    if (!modal.open) modal.showModal();
    modal.scrollTop = 0;
    try {
      const info = await (await api(s,'review' + query(s))).json();
      if (active !== s) return;
      reviewInfo(s, info);
      choose(kind);
    } catch (e) {
      if (active !== s) return;
      s.error = e instanceof TypeError ? '未能连接审核服务，请重新载入本幕。' : e.message;
      updateActions();
    }
  }
  for (const [kind, player] of Object.entries(media)) {
    tabs[kind].addEventListener('click', () => choose(kind));
    // Use real played ranges. Dragging the playhead to the end does not constitute a review.
    function progress() {
      const s = active, local = s?.[kind];
      if (!local?.url || s.kind !== kind || player.currentSrc !== local.url) return;
      const ranges = player.played;
      if (!ranges.length) return;
      if (kind === 'audio' && (player.muted || player.volume === 0)) return;
      const first = ranges.start(0);
      let end = ranges.end(0);
      // Some media engines leave tiny gaps between adjacent pause/resume ranges.
      for (let i = 1; i < ranges.length && ranges.start(i) - end < .05; i++) end = ranges.end(i);
      const played = end > first;
      const complete = played && first < .05 && player.duration > 0 && end >= player.duration - .05;
      if (played && !local.played || complete && !local.complete) {
        local.played = true;
        if (complete) local.complete = true;
        updateActions();
      }
    }
    for (const evt of ['timeupdate','pause','ended']) player.addEventListener(evt, progress);
    player.addEventListener('error', () => {
      const local = active?.[kind];
      if (!player.error || !local?.url || player.src !== local.url) return;
      local.error = names[kind] + '无法播放，请重新载入本幕或检查浏览器对媒体格式的支持。';
      updateActions();
    });
  }
  $('reviewReload').addEventListener('click', () => openScene(active.scene, active.kind));
  $('previousScene').addEventListener('click', () => openScene(sceneIds[sceneIds.indexOf(active.scene)-1]));
  $('nextScene').addEventListener('click', () => openScene(sceneIds[sceneIds.indexOf(active.scene)+1]));
  for (const id of ['reviewer','reviewNote']) $(id).addEventListener('input', updateActions);
  async function decide(decision) {
    const s = active;
    if (!s || s.busy || !current(s) || $(decision).disabled) return;
    const {project,scene,kind} = s, local = s[kind], stamp = local.stamp;
    if (!stamp || stamp !== s.info[kind].stamp) return;
    if (decision === 'pass' && kind === 'video' && s.info.video.canPass === false) return;
    const reviewer = $('reviewer').value.trim(), note = $('reviewNote').value.trim();
    if (!reviewer || !local.played || (decision === 'reject' ? !note : !local.complete)) return;
    s.busy = true;
    media[kind].pause();
    updateActions();
    const timeout = setTimeout(() => s.request.abort(), 60000);
    try {
      const response = await api(s, 'decision', {
        method:'POST', headers:{'Content-Type':'application/json','X-PBook':'1'},
        body:JSON.stringify({project,scene,stamp,kind,decision,reviewer,note})
      });
      const info = await response.json();
      if (active !== s) return;
      reviewInfo(s,info);
      if (local.error) throw new Error(local.error);
      local.saved = true;
      local.result = names[kind] + (decision === 'pass' ? '已通过' : '已驳回') + '，审核记录已保存。';
      $('reviewNote').value = '';
      refresh();
    } catch (e) {
      if (active !== s) return;
      const interrupted = e instanceof TypeError || e.name === 'AbortError';
      local.result = interrupted ? '未确认是否保存，请重新载入本幕核对。' : e.message;
      if (s.request.signal.aborted) s.error = '提交超时，请重新载入本幕。';
      if (interrupted || /版本|过期|改变|变化|不一致|已更新|stamp/i.test(e.message)) {
        local.error = '请重新载入本幕，核对最新版本后再审核。';
      }
    } finally {
      clearTimeout(timeout);
      s.busy = false;
      if (active === s) updateActions();
    }
  }
  for (const id of ['pass','reject']) $(id).addEventListener('click', () => decide(id));

  const roles = {writer:'编剧',art:'美术',voice:'配音',listen:'听审',prepare:'准备签收',
    animate:'动画',edit:'对位剪辑',video:'看片',mix:'混音验收',publish:'发布',html:'网页导出',export:'视频导出'};
  const stages = {waiting:['待前序',''],ready:['可领取','hold'],assigned:['已分派','live'],
    running:['进行中','live'],done:['已完成','ok']};
  const studioStates = {proposed:['待确认','hold'],active:['已开工','live'],complete:['已完成','ok']};
  const operations = {plan:'提交方案',bind:'登记分镜',take:'领取',recover:'接管',progress:'保存断点',
    verified:'核实交付',proof:'生成校样',submit:'交稿',usage:'登记用量',propose:'提交方案',confirm:'确认方案',assign:'分派',claim:'领取',start:'开始',
    checkpoint:'保存断点',handoff:'交接',resume:'继续',finish:'完成',done:'完成',return:'退回',
    rework:'返工',sample:'资源采样',review:'审核',sync:'同步',release:'释放任务',complete:'完成'};
  const panels = {dispatch:'tabDispatch',usage:'tabUsage',history:'tabHistory',plan:'tabPlan'};
  const taskNodes = new Map(), views = new Map(), drafts = new Map();
  const list = v => Array.isArray(v) ? v : [];
  const roleName = id => Object.hasOwn(roles,id) ? roles[id] : id;
  const amount = x => number(x) ? x.toLocaleString('zh-CN',{maximumFractionDigits:1}) : '未知';
  function duration(s) {
    if (!number(s)) return '未知';
    if (s < 60) return amount(s) + ' 秒';
    if (s < 3600) return length(s);
    return Math.floor(s/3600) + ' 小时 ' + Math.floor(s%3600/60) + ' 分';
  }
  function dateTime(t) {
    if (!number(t) || !t) return '未知';
    const d = new Date(t*1000);
    return (d.getMonth()+1) + ' 月 ' + d.getDate() + ' 日 ' + digit(d.getHours()) + ':' + digit(d.getMinutes());
  }
  let studio, operation, currentPanel = '', taskKey = '', eventKey = '', noticeTimer;
  for (const [id, [name]] of Object.entries(stages)) $('byTask').add(new Option(name,id));
  $('byTask').add(new Option('有返工记录','rework'));
  function panel(name) {
    currentPanel = name;
    for (const [id,button] of Object.entries(panels)) {
      show(id, id === name);
      $(button).setAttribute('aria-pressed',String(id === name));
    }
  }
  for (const [name,id] of Object.entries(panels)) $(id).addEventListener('click', () => panel(name));
  function planInfo(s) {
    const b = s.brief || {};
    const scenes = list(b.scenes).map(scene => [scene.id,scene.label].filter(Boolean).join(' '));
    const included = k => k === 'video' ? b.humanVideoReview : k === 'html' ? list(b.exports).includes('html') :
      k === 'export' ? list(b.exports).includes('mp4') : true;
    const team = Object.entries(b.team || {}).filter(([k]) => included(k)).map(([k,members]) => {
      const names = Array.isArray(members) ? members.join('、') : members;
      return roleName(k) === names ? names : roleName(k) + '　' + (names || '待定');
    });
    put('planTitle', b.title || s.title || s.project);
    put('planFormat',parts([({wide:'横屏',tall:'竖屏',both:'横竖双版'})[b.format],
      b.minutes && b.minutes + ' 分钟', scenes.length && scenes.length + ' 幕']) || '待定');
    for (const field of ['Audience','Story','Style','Voice']) {
      put('plan'+field, b[field.toLowerCase()] || '待定');
    }
    const extra = list(b.exports).map(v=>v === 'html' ? '离线网页' : v.toUpperCase()).filter(x=>!(b.delivery || '').includes(x));
    put('planDelivery',parts([b.delivery,...extra]) || '待定');
    put('planReview',parts([({agent:'智能体审核',human:'人工审核',hybrid:'人工与智能体协作审核'})[b.review] || b.review,
      '配音逐段实听', b.humanVideoReview ? '逐幕视频必须人工通过' : '可在看板上人工看片']) || '待定');
    const baselines = Object.entries(b.estimates || {}).filter(([,v])=>number(v));
    show('baseline',baselines.length > 0);
    put('planEstimates',parts(baselines.map(([id,v])=>roleName(id)+' '+duration(v))));
    const grid=$('planScenes'), signature=JSON.stringify(scenes);
    if (signature!==grid.dataset.plan) {
      grid.dataset.plan=signature;
      grid.replaceChildren();
      for (const scene of list(b.scenes)) {
        const item=child(grid,'div');
        set(child(item,'span'),scene.id);
        set(child(item,'strong'),scene.label);
      }
    }
    put('planTeam',parts(team) || '待定');
  }
  function schedule(s) {
    const st = s.stats || {}, f = s.forecast || {}, r = s.resources || {};
    const pending = list(f.unknown);
    const complete = s.status === 'complete';
    const total = number(st.total) ? st.total : list(s.tasks).length;
    const known = number(st.done) && total > 0;
    put('taskCount', '已完成 ' + amount(st.done) + ' / ' + total + ' 项');
    put('taskPercent',meter('taskBar', st.done, known ? total : 0));
    put('taskStats',counts(st,{running:'进行中',assigned:'已分派',ready:'可领取',reworks:'返工'}) ||
      (complete ? '全部任务已完成' : '等待任务更新'));
    put('estimate', complete ? '本次制作已完成' : number(f.remainingSec) ? '预计还需 ' + duration(f.remainingSec) : '剩余时间待估');
    put('estimateNote',complete ? '可查看用量和工作记录' : parts([
      number(f.finishAt) && f.finishAt > 0 && '预计 ' + dateTime(f.finishAt) + ' 完成',
      pending.length && pending.length + ' 项缺少估时'
    ]) || '等待更多耗时样本');
    put('wallTime','实际用时 ' + duration(st.wallSec));
    put('workTime',parts(['累计工时 ' + duration(st.workSec),number(st.reworkSec) && st.reworkSec > 0 && '返工 ' + duration(st.reworkSec)]));
    put('workTotal',duration(st.workSec) + '（并行任务分别累计）');
    put('reworkTotal',parts([number(st.reworks) && st.reworks + ' 次',duration(st.reworkSec)]));
    for (const id of ['inputTokens','outputTokens']) put(id,st.tokenReports > 0 ? amount(st[id]) : '未上报');
    put('tokenNote', st.tokenReports > 0 ? '共 ' + st.tokenReports + ' 条上报，仅累计有记录的用量。' + (number(st.reworkInputTokens) ? ' 返工用量为输入 ' + amount(st.reworkInputTokens) + '，输出 ' + amount(st.reworkOutputTokens) + '。' : '') : '尚无词元用量记录。');
    const pct = v => number(v) ? amount(v) + '%' : '未知';
    put('gpuLoad',r.samples > 0 ? parts(['平均 ' + pct(r.gpuAvgPct),'峰值 ' + pct(r.gpuPeakPct)]) : '未采样');
    put('gpuMemory',r.samples > 0 && number(r.vramPeakMiB) ? amount(r.vramPeakMiB) + ' MiB' : '未知');
    put('gpuSamples',number(r.samples) ? r.samples + ' 次' : '未知');
    put('engineTime',duration(r.engineSec));
    put('forecastBasis',parts([f.basis,number(f.samples) && f.samples + ' 个样本',
      number(f.knownSec) && '已知部分 ' + duration(f.knownSec)]) || '尚无样本');
    put('criticalPath',list(f.critical).join(' → ') || '暂无');
    put('unestimated',pending.join('、') || (s.forecast ? '无' : '未知'));
  }
  function canReturn(s,t) {
    return !!(t && ['active','complete'].includes(s?.status) && ['done','running'].includes(t.status) &&
      ['writer','art','animate','edit','mix'].includes(t.role) && number(t.rev));
  }
  function filterTasks() {
    const q = $('taskSearch').value.trim().toLowerCase();
    const role = $('byRole').value, status = $('byTask').value;
    let shown = 0;
    for (const row of taskNodes.values()) {
      const t = row.task;
      const state = status === 'rework' ? t.reason || t.attempts > 1 : !status || status === t.status;
      row.el.hidden = !state || (role && role !== t.role) || !row.search.includes(q);
      if (!row.el.hidden) shown++;
    }
    put('taskMatches','显示 ' + shown + ' / ' + taskNodes.size + ' 项');
    show('taskEmpty',!shown);
  }
  for (const id of ['byRole','byTask']) $(id).addEventListener('change',filterTasks);
  $('taskSearch').addEventListener('input',filterTasks);
  function child(parent,tag,css) {
    const node = parent.appendChild(document.createElement(tag));
    if (css) node.className = css;
    return node;
  }
  function newTask(id) {
    const el = document.createElement('li');
    const head = child(el,'div'), role = child(head,'strong'), code = child(head,'small');
    const state = child(el,'span');
    const owner = child(el,'div','owner'), person = child(owner,'span'), cost = child(owner,'small');
    const detail = child(el,'div','details'), problem = child(detail,'b');
    const handoff = child(detail,'div'), deps = child(detail,'span');
    const button = child(el,'button','sendBack');
    button.type = 'button';
    button.setAttribute('aria-haspopup','dialog');
    button.setAttribute('aria-label','退回任务 ' + id);
    set(button,'退回');
    button.addEventListener('click', () => startOperation(id));
    return {el,role,code,state,person,cost,problem,handoff,deps,button};
  }
  function taskPerson(t) {
    if (t.status === 'done' && t.role === 'listen') {
      if (t.reviewedBy) return '听审人 ' + t.reviewedBy;
      if (t.stamp === 'silent') return '静默幕，免听审';
    }
    const owner = t.assignee || (t.preferred ? '原负责人 ' + t.preferred : t.status === 'done' ? '已核验' : '待分派');
    return t.reason && t.assignee ? '返工人 ' + owner : owner;
  }
  function taskRows(s) {
    const tasks = list(s.tasks), ordered = $('taskList'), ids = new Set(tasks.map(t=>t.id));
    const top = ordered.scrollTop;
    const labels = new Map(list(s.brief?.scenes).map(scene=>[scene.id,scene.label]));
    const done = new Set(tasks.filter(t=>t.status === 'done').map(t=>t.id));
    const rolesInUse = Array.from(new Set(tasks.map(t=>t.role)));
    const select = $('byRole'), signature = JSON.stringify(rolesInUse);
    if (select.dataset.roles !== signature) {
      const before = select.value;
      select.replaceChildren(new Option('全部工种',''));
      for (const id of rolesInUse) select.add(new Option(roleName(id),id));
      select.value = rolesInUse.includes(before) ? before : '';
      select.dataset.roles = signature;
    }
    for (const [id,row] of taskNodes) {
      if (!ids.has(id)) { row.el.remove(); taskNodes.delete(id); }
    }
    tasks.forEach((t,i) => {
      const row = taskNodes.get(t.id) || newTask(t.id);
      taskNodes.set(t.id,row);
      const scene = labels.get(t.scene);
      set(row.role,parts([roleName(t.role),scene || t.scene]));
      set(row.code,t.id);
      badge(row.state,stages[t.status]);
      set(row.person,taskPerson(t));
      set(row.cost,parts([t.attempts > 0 && '第 ' + t.attempts + ' 次',number(t.spentSec) && duration(t.spentSec)]));
      set(row.problem,t.reason ? '退回原因　' + t.reason : '');
      const waiting = list(t.deps).filter(d=>!done.has(d));
      const prior = t.reviewedBy && t.assignee && t.reviewedBy !== t.assignee ? '原派工　' + t.assignee : '';
      const handoff = [prior,t.checkpoint && '接手断点　' + t.checkpoint, t.output && '交付　' + t.output].filter(Boolean).join('\n');
      set(row.handoff,handoff);
      set(row.deps,waiting.length ? '等待　' + waiting.join('、') : !handoff && !t.reason ? '暂无交接记录' : '');
      row.button.hidden = !canReturn(s,t);
      row.task = t;
      row.search = parts([t.id,t.role,roleName(t.role),scene,t.scene,t.assignee,t.preferred,t.reason,handoff,...list(t.deps)]).toLowerCase();
      if (ordered.children[i] !== row.el) ordered.insertBefore(row.el,ordered.children[i] || null);
    });
    filterTasks();
    ordered.scrollTop = top;
  }
  function eventRows(events) {
    const log = $('events'), top = log.scrollTop, rows = list(events).slice().reverse();
    while (log.children.length > rows.length) log.lastElementChild.remove();
    rows.forEach((evt,i) => {
      const li = log.children[i] || child(log,'li');
      const text = [dateTime(evt.at),evt.classification==='firstRecording' ? '首次录音' : operations[evt.op] || evt.op,evt.who || '—',parts([evt.task,evt.note])];
      text.forEach((value,j)=>set(li.children[j] || child(li,j===0?'time':'span'),value));
    });
    log.scrollTop = top;
    show('eventsEmpty',!rows.length);
  }
  function renderStudio(s) {
    const switched = studio?.project !== s?.project;
    if (switched) {
      if (studio) views.set(studio.project,{tab:currentPanel,role:$('byRole').value,state:$('byTask').value,
        q:$('taskSearch').value,top:$('taskList').scrollTop,log:$('events').scrollTop});
      taskKey = eventKey = '';
      show('studioNotice',false);
    }
    const opened = studio?.status === 'proposed' && s?.status !== 'proposed';
    studio = s;
    show('studio',!!s);
    if (operation) updateOperation();
    if (!s) return;
    const proposed = s.status === 'proposed';
    const view = views.get(s.project);
    show('planAction',proposed);
    show('studioNav',!proposed);
    show('schedule',!proposed);
    if (proposed) panel('plan');
    else if (switched || opened || !currentPanel) panel(opened && !switched ? 'dispatch' : view?.tab || 'dispatch');
    badge($('studioStatus'),studioStates[s.status]);
    put('studioVersion',number(s.revision) ? '版本 ' + s.revision : '');
    planInfo(s);
    if (proposed) return;
    schedule(s);
    const tasks = JSON.stringify([s.status,s.tasks,s.brief?.scenes]);
    const events = JSON.stringify(s.events || []);
    if (tasks !== taskKey) { taskRows(s); taskKey = tasks; }
    if (events !== eventKey) { eventRows(s.events); eventKey = events; }
    if (switched || opened) {
      $('taskSearch').value = view?.q || '';
      $('byRole').value = view?.role || '';
      $('byTask').value = view?.state || '';
      filterTasks();
      $('taskList').scrollTop = view?.top || 0;
      $('events').scrollTop = view?.log || 0;
    }
  }

  // Keep the version that the user actually saw, even if polling replaces the task underneath.
  const opDialog = $('operation');
  function opValid(a) {
    if (!studio || a.project !== studio.project || a.project !== displayed || requested !== displayed) return false;
    if (a.op === 'confirm') return studio.status === 'proposed' && studio.revision === a.revision;
    const t = list(studio.tasks).find(t=>t.id === a.task);
    return canReturn(studio,t) && t.rev === a.rev;
  }
  function updateOperation() {
    const a = operation;
    if (!a) return;
    const valid = opValid(a), returning = a.op === 'return';
    $('returnNote').disabled = a.busy;
    $('cancelOperation').disabled = a.busy;
    $('submitOperation').disabled = !valid || a.busy || (returning && !$('returnNote').value.trim());
    put('submitOperation',a.busy ? '正在提交…' : returning ? '确认退回' : '确认开工');
    message('operationError', valid ? a.error : '方案或任务已更新，请取消后核对最新版本再操作。');
  }
  function startOperation(id) {
    const s = studio;
    if (!s || operation || requested !== displayed || displayed !== s.project) return;
    const t = id && list(s.tasks).find(t=>t.id===id);
    if (id ? !canReturn(s,t) : s.status !== 'proposed' || !number(s.revision)) return;
    operation = {op:id?'return':'confirm',project:s.project,revision:s.revision,task:id,rev:t?.rev,busy:false,
      key:JSON.stringify([s.project,id])};
    put('operationTitle',id ? '退回任务' : '确认这份制片方案？');
    const project = s.title || s.brief?.title || s.project;
    const detail = id ? parts([project,t.id,roleName(t.role),taskPerson(t)]) +
      '\n退回后，本任务需要返工，后续依赖任务也可能需要重新核对。' :
      parts([project,'版本 ' + s.revision]) + '\n确认后生成任务分工，仅确认调度。不会自动生成内容、开录或发布。';
    put('operationContext',detail);
    show('returnField',!!id);
    $('submitOperation').className = id ? 'destructive' : 'primary';
    $('returnNote').value = id ? drafts.get(operation.key) || '' : '';
    updateOperation();
    opDialog.showModal();
    if (id) $('returnNote').focus();
  }
  $('confirmPlan').addEventListener('click', () => startOperation());
  $('cancelOperation').addEventListener('click', () => { if (!operation?.busy) opDialog.close(); });
  opDialog.addEventListener('cancel', e => { if (operation?.busy) e.preventDefault(); });
  opDialog.addEventListener('close', () => { operation = null; });
  $('returnNote').addEventListener('input', () => {
    if (!operation) return;
    drafts.set(operation.key,$('returnNote').value);
    updateOperation();
  });
  $('submitOperation').addEventListener('click',async () => {
    const a = operation;
    if (!a || a.busy || !opValid(a)) return;
    const {op,project,task,revision,rev} = a;
    const note = op === 'confirm' ? '用户在看板确认方案' : $('returnNote').value.trim();
    if (!note) return;
    const payload = {op,project,who:'用户',note,...(task ? {task,rev} : {revision})};
    a.busy = true;
    a.error = '';
    updateOperation();
    const ctrl = new AbortController();
    const timeout = setTimeout(()=>ctrl.abort(),30000);
    try {
      const response = await fetch('./studio',{method:'POST',headers:{'Content-Type':'application/json','X-PBook':'1'},
        body:JSON.stringify(payload),signal:ctrl.signal,cache:'no-store'});
      const result = await response.json();
      if (!response.ok || result.error) throw new Error(result.error || '提交失败，请核对最新进度后再试。');
      if (result.project !== project || !result.status) throw new Error('返回的方案与当前工程不一致，请刷新核对。');
      drafts.delete(a.key);
      opDialog.close();
      if (displayed === project && requested === project) {
        if (!studio || result.revision >= studio.revision) renderStudio(result);
        message('studioNotice',task ? '任务 ' + task + ' 已退回，原因已保存。' : '已确认方案，任务分工已生成。');
        clearTimeout(noticeTimer);
        noticeTimer = setTimeout(()=>show('studioNotice',false),7000);
      }
      refresh();
    } catch (e) {
      a.busy = false;
      a.error = e instanceof TypeError || e.name === 'AbortError' ? '无法确认提交结果，请核对最新进度。' : e.message;
      updateOperation();
      refresh();
    } finally {
      clearTimeout(timeout);
    }
  });

  let requested = '', displayed = '', lastProjects = '', lastRows = '', timer, controller;
  let lastUpdate;
  function render(data) {
    const current = String(data.project || '');
    $('rigLab').href = 'rig-lab?project=' + encodeURIComponent(current);
    $('rigLab').hidden = !current;
    const projects = Array.isArray(data.projects) ? data.projects.slice() : [];
    if (current && !projects.includes(current)) projects.unshift(current);
    const signature = JSON.stringify(projects);
    const select = $('project');
    if (signature !== lastProjects) {
      select.replaceChildren();
      if (!projects.length) select.add(new Option('暂无工程',''));
      for (const id of projects) select.add(new Option(id, id));
      select.disabled = !projects.length;
      lastProjects = signature;
    }
    if (current && select.value !== current) select.value = current;
    if (current !== displayed) {
      resetFilters();
      lastRows = '';
      displayed = current;
    }
    requested = current;
    const b = data.board;
    const batch = data.source === '最近录音批次';
    const t = b?.timing;
    const name = data.title || data.studio?.title || current || (projects.length ? '请选择工程' : '制片看板');
    put('title', name);
    if (document.title !== name + ' · 纸上漫游') document.title = name + ' · 纸上漫游';
    put('meta', parts([data.source, current && current !== name && current,
      batch ? '仅显示最近批次，无法推断全片进度' : number(b?.total) && '共 ' + b.total + ' 幕',
      !batch && number(t?.seconds) && (t.provisional ? '暂定 ' : '') + length(t.seconds),
      !batch && number(t?.frames) && t.frames.toLocaleString('zh-CN') + ' 帧']));
    message('error', data.error);
    renderStudio(data.studio);
    show('overview', b && !batch);
    if (b && !batch) overview(b);
    const j = data.job?.state === 'none' ? null : data.job;
    show('tasks', j || data.video);
    show('job', j);
    show('video', data.video);
    if (j) taskJob(j);
    if (data.video) taskVideo(data.video);
    const rows = Array.isArray(b?.rows) ? b.rows : [];
    show('sheet', rows.length > 0);
    human = data.human === true;
    put('mode', (human ? '本机人工审核' : studio ? '本机制片管理' : '本机只读') + ' · 每 3 秒自动刷新');
    const changed = JSON.stringify([human,rows]);
    if (changed !== lastRows) {
      renderRows(rows);
      lastRows = changed;
      if (active) updateActions();
    }
    show('empty', !studio && !(b && !batch) && !rows.length && !j && !data.video && !data.error);
    put('emptyTitle', projects.length ? '尚无可显示的进度' : '暂无工程');
    put('emptyText', projects.length ? '工程更新后会自动读取，也可以切换到其他工程。' : '在编辑器中创建工程或发起录音后，这里会自动更新。');
  }
  async function refresh() {
    clearTimeout(timer);
    controller?.abort();
    const request = controller = new AbortController();
    const timeout = setTimeout(() => request.abort(), 20000);
    const url = requested ? './state?project=' + encodeURIComponent(requested) : './state';
    $('refresh').setAttribute('aria-busy','true');
    try {
      const response = await fetch(url,{cache:'no-store',signal:request.signal});
      if (!response.ok) throw new Error();
      const data = await response.json();
      if (request !== controller) return;
      if (!data || !Array.isArray(data.projects)) throw new Error();
      render(data);
      lastUpdate = new Date();
      $('network').className = 'good';
      put('network','同步正常');
      put('updated','更新于 ' + when(lastUpdate));
      show('offline',false);
    } catch {
      if (request !== controller) return;
      $('network').className = 'lost';
      put('network','已失联');
      const previous = lastUpdate ? '以下是 ' + (displayed || '看板') + ' 在 ' + when(lastUpdate) + ' 的数据。' : '';
      if (!lastUpdate) put('title','暂时无法连接');
      message('offline', '无法获取最新进度。' + previous + '每 3 秒自动重试。');
    } finally {
      clearTimeout(timeout);
      if (request === controller) {
        $('refresh').removeAttribute('aria-busy');
        timer = setTimeout(refresh,3000);
      }
    }
  }
  $('project').addEventListener('change', () => { requested = $('project').value; refresh(); });
  $('refresh').addEventListener('click', refresh);
  refresh();
})();
