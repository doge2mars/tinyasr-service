use axum::{
    Json, Router,
    extract::{
        DefaultBodyLimit, Multipart, Query, State,
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    http::{HeaderMap, StatusCode, header},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{
    collections::HashMap,
    env,
    net::SocketAddr,
    path::{Path, PathBuf},
    process::Stdio,
    sync::Arc,
    time::{Duration, Instant},
};
use tinyasr::{
    DEFAULT_BEAM, DEFAULT_CONTEXT_SCORE, Event, Models, Options, SAMPLE_RATE, Session,
    Transcription, Word,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::Command,
    sync::{Semaphore, mpsc},
    time::timeout,
};

const FAVICON_ICO: &[u8] = include_bytes!("assets/favicon.ico");
const FAVICON_SVG: &[u8] = include_bytes!("assets/favicon.svg");
const ICON_PNG: &[u8] = include_bytes!("assets/icon-192.png");
const APPLE_TOUCH_ICON_PNG: &[u8] = include_bytes!("assets/apple-touch-icon.png");

const INDEX_HTML: &str = r##"<!doctype html>
<html lang="zh-CN">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1,maximum-scale=1">
<title>TinyASR 语音识别测试台</title>
<link rel="icon" type="image/png" sizes="192x192" href="/icon.png">
<link rel="icon" type="image/svg+xml" href="/favicon.svg">
<link rel="shortcut icon" href="/favicon.ico">
<link rel="apple-touch-icon" sizes="180x180" href="/apple-touch-icon.png">
<meta name="theme-color" content="#0b1020">
<style>
  :root{--bg:#0b1020;--card:#131b31;--line:rgba(148,163,184,.2);--text:#eef2ff;--muted:#94a3b8;--pri:#6366f1;--ok:#10b981;--warn:#f59e0b;--err:#ef4444;}
  *{box-sizing:border-box}
  body{margin:0;min-height:100vh;background:radial-gradient(900px 420px at 50% -10%,rgba(99,102,241,.22),transparent),var(--bg);color:var(--text);font:15px/1.6 system-ui,-apple-system,"PingFang SC","Microsoft YaHei",sans-serif;padding:20px 14px 48px}
  .wrap{max-width:720px;margin:0 auto;display:flex;flex-direction:column;gap:14px}
  .card{background:var(--card);border:1px solid var(--line);border-radius:16px;padding:18px}
  h1{margin:0;font-size:1.35rem;display:flex;align-items:center;gap:8px;flex-wrap:wrap}
  .pill{font-size:.76rem;padding:3px 10px;border-radius:999px;background:rgba(16,185,129,.16);color:#34d399;border:1px solid rgba(16,185,129,.35);font-weight:600}
  .pill.err{background:rgba(239,68,68,.15);color:#f87171;border-color:rgba(239,68,68,.35)}
  .sub{color:var(--muted);font-size:.86rem;margin-top:6px}
  .row{display:flex;gap:10px;flex-wrap:wrap;align-items:center}
  .seg{display:inline-flex;background:rgba(15,23,42,.7);border:1px solid var(--line);border-radius:10px;padding:3px}
  .seg button{border:0;background:transparent;color:var(--muted);padding:6px 13px;border-radius:7px;font-weight:600;cursor:pointer;font-size:.86rem;transition:background .15s,color .15s}
  .seg button.active{background:var(--pri);color:#fff}
  input[type=text],input[type=password]{width:100%;background:rgba(15,23,42,.75);border:1px solid var(--line);border-radius:10px;color:var(--text);padding:9px 12px;font-size:.9rem;outline:none}
  input[type=text]:focus,input[type=password]:focus{border-color:var(--pri)}
  label.lbl{display:block;font-size:.8rem;color:var(--muted);margin-bottom:4px;font-weight:600}
  .btn{border:1px solid var(--line);background:rgba(255,255,255,.06);color:var(--text);padding:11px 16px;border-radius:12px;font-size:.95rem;font-weight:700;cursor:pointer;display:inline-flex;align-items:center;justify-content:center;gap:8px;transition:transform .1s,opacity .15s}
  .btn:active{transform:scale(.98)}
  .btn:disabled{opacity:.45;cursor:not-allowed}
  .btn-rec{background:linear-gradient(135deg,#6366f1,#4f46e5);border-color:transparent;color:#fff;flex:1;min-width:190px}
  .btn-rec.recording{background:linear-gradient(135deg,#ef4444,#dc2626);box-shadow:0 0 0 4px rgba(239,68,68,.25)}
  .meter{height:10px;background:rgba(15,23,42,.8);border:1px solid var(--line);border-radius:999px;overflow:hidden;margin-top:8px}
  .meter>div{height:100%;width:0%;background:linear-gradient(90deg,#10b981,#f59e0b,#ef4444);transition:width .06s linear}
  .tip{margin-top:10px;padding:9px 12px;border-radius:10px;background:rgba(245,158,11,.12);border:1px solid rgba(245,158,11,.35);color:#fcd34d;font-size:.82rem;display:none}
  .status-line{font-size:.85rem;color:var(--muted);margin-top:8px;min-height:1.3em}
  .live-box{display:none;margin-bottom:10px;padding:12px 14px;border-radius:12px;background:rgba(15,23,42,.92);border:1px solid rgba(99,102,241,.4);min-height:66px;font-size:1.06rem;line-height:1.7;word-break:break-word}
  .live-box.active{display:block}
  .live-legend{display:flex;gap:12px;flex-wrap:wrap;font-size:.74rem;color:var(--muted);margin-bottom:6px}
  .live-committed{color:#f8fafc;font-weight:500}
  .live-open{color:#a5b4fc}
  .live-tail{color:#94a3b8;font-style:italic}
  .live-dot{display:inline-block;width:7px;height:7px;border-radius:50%;background:#ef4444;margin-right:5px;animation:pulse 1s infinite}
  @keyframes pulse{0%,100%{opacity:1}50%{opacity:.25}}
  textarea{width:100%;min-height:132px;background:rgba(15,23,42,.8);border:1px solid var(--line);border-radius:12px;color:var(--text);padding:12px;font-size:1.02rem;line-height:1.65;resize:vertical}
  .metrics{display:flex;gap:12px;flex-wrap:wrap;font-size:.8rem;color:var(--muted);margin-top:8px}
  .metrics strong{color:#e2e8f0}
  .small-btn{padding:6px 12px;font-size:.82rem;border-radius:8px}
</style>
</head>
<body>
<div class="wrap">
  <div class="card">
    <h1>🎤 TinyASR 语音测试台 <span id="health-pill" class="pill">检查中…</span></h1>
    <div class="sub" id="health-sub">局域网独立语音转写服务 · 支持 WebSocket 实时边说边出字 &amp; 文件整段识别</div>
  </div>

  <div class="card" style="display:flex;flex-direction:column;gap:12px;">
    <div class="row" style="justify-content:space-between;align-items:flex-end;">
      <div>
        <div class="lbl" style="margin-bottom:5px;">识别语言</div>
        <div class="seg">
          <button type="button" id="lang-zh" class="active" onclick="setLang('zh')">中文 (zh)</button>
          <button type="button" id="lang-en" onclick="setLang('en')">English (en)</button>
        </div>
      </div>
      <div>
        <div class="lbl" style="margin-bottom:5px;">录音模式</div>
        <div class="seg">
          <button type="button" id="mode-stream" class="active" onclick="setMode('stream')">⚡ 实时边说边出字</button>
          <button type="button" id="mode-upload" onclick="setMode('upload')">📦 录完整段识别</button>
        </div>
      </div>
    </div>
    <div>
      <label class="lbl" for="hotwords">热词提示（可选，逗号分隔，如：振动,无色,无味,占据空间）</label>
      <input type="text" id="hotwords" placeholder="留空即可；可填本课专有名词提升命中">
    </div>
    <div id="token-box" style="display:none;">
      <label class="lbl" for="api-token">API Token（服务已启用鉴权）</label>
      <input type="password" id="api-token" placeholder="输入 ASR_API_TOKEN">
    </div>

    <div class="row" style="margin-top:4px;">
      <button type="button" id="rec-btn" class="btn btn-rec" onclick="toggleRecord()">⚡ 开始实时口述</button>
      <label class="btn" style="cursor:pointer;">
        📁 上传音频文件
        <input type="file" id="file-input" accept="audio/*,.m4a,.mp3,.wav,.webm,.ogg,.aac" style="display:none;" onchange="handleFile(this)">
      </label>
    </div>

    <div class="meter"><div id="vol-bar"></div></div>
    <div id="status-line" class="status-line">就绪。默认「实时边说边出字」模式，边说边出草稿，停顿自动精修定稿。</div>
    <div id="https-tip" class="tip">当前页面不是 HTTPS（或 localhost），浏览器会禁用麦克风权限。请通过 HTTPS 域名（如 <code>https://asr.example.com</code>）访问以使用直录；当前仍可使用「上传音频文件」测试。</div>
    <div id="ws-tip" class="tip">WebSocket 实时流连接失败。如果你是通过 Nginx Proxy Manager 反代访问，请在代理主机「详情」页打开 <strong>Websockets 支持</strong> 开关后保存重试；当前也可切换到「录完整段识别」模式继续测试。</div>
  </div>

  <div class="card">
    <div class="row" style="justify-content:space-between;margin-bottom:8px;">
      <strong style="font-size:.95rem;">识别结果</strong>
      <div class="row">
        <button type="button" class="btn small-btn" onclick="copyResult()">📋 复制文字</button>
        <button type="button" class="btn small-btn" onclick="clearResult()">清空</button>
      </div>
    </div>
    <div id="live-stream-box" class="live-box">
      <div class="live-legend">
        <span><span class="live-dot"></span>实时字幕</span>
        <span class="live-committed">白字=已定稿</span>
        <span class="live-open">蓝字=精修中</span>
        <span class="live-tail">灰字=刚说出</span>
      </div>
      <div><span id="live-committed" class="live-committed"></span><span id="live-open" class="live-open"></span><span id="live-tail" class="live-tail"></span></div>
    </div>
    <textarea id="result-text" placeholder="转写文字会显示在这里…"></textarea>
    <div id="metrics" class="metrics"></div>
  </div>
</div>

<script>
const TARGET_SR = 16000;
const CHUNK_SAMPLES = 3200;

let curLang = 'zh';
let curMode = 'stream';
let maxAudioSec = 180;
let isRecording = false;
let stopping = false;

// Upload mode refs
let recorder = null;
let recStream = null;
let recChunks = [];
let analyser = null;

// Shared audio / timer refs
let audioCtx = null;
let rafId = null;
let timerId = null;
let maxTimerId = null;
let recStartMs = 0;

// Streaming mode refs
let ws = null;
let wsReady = false;
let wsStopping = false;
let wsFinalTimer = null;
let streamSource = null;
let streamNode = null;
let muteGain = null;
let workletUrl = null;
let dsFrac = 0;
let dsPrev = 0;
let dsHasPrev = false;
let outBuf = new Int16Array(CHUNK_SAMPLES);
let outLen = 0;
let streamCommitted = '';
let streamOpen = '';
let streamTail = '';
let streamFullText = '';
let streamClientStartMs = 0;

function setLang(l) {
  if (isRecording) return;
  curLang = l;
  document.getElementById('lang-zh').classList.toggle('active', l === 'zh');
  document.getElementById('lang-en').classList.toggle('active', l === 'en');
}

function setMode(m) {
  if (isRecording) return;
  curMode = m;
  document.getElementById('mode-stream').classList.toggle('active', m === 'stream');
  document.getElementById('mode-upload').classList.toggle('active', m === 'upload');
  document.getElementById('rec-btn').textContent = m === 'stream' ? '⚡ 开始实时口述' : '🎤 开始录音';
  document.getElementById('ws-tip').style.display = 'none';
  setStatus(m === 'stream'
    ? '就绪。默认「实时边说边出字」模式，边说边出草稿，停顿自动精修定稿。'
    : '就绪。点击「开始录音」，说完停止后整段上传识别。');
}

function setStatus(msg) {
  document.getElementById('status-line').textContent = msg;
}

function clearResult() {
  document.getElementById('result-text').value = '';
  document.getElementById('metrics').innerHTML = '';
  updateLiveView('', '', '');
  document.getElementById('live-stream-box').classList.remove('active');
}

function updateLiveView(committed, open, tail) {
  streamCommitted = committed || '';
  streamOpen = open || '';
  streamTail = tail || '';
  const needSpace = (a, b) => {
    if (!a || !b) return false;
    const lc = a.charAt(a.length - 1);
    const fc = b.charAt(0);
    if (/[.,!?;:)\]}。，！？；：、）】》”’%]/.test(fc)) return false;
    if (/[(\[{（【《“‘]/.test(lc)) return false;
    return /[A-Za-z0-9.,!?;:]/.test(lc) || /[A-Za-z0-9]/.test(fc);
  };
  document.getElementById('live-committed').textContent = streamCommitted;
  const oTxt = streamOpen ? ((needSpace(streamCommitted, streamOpen) ? ' ' : '') + streamOpen) : '';
  const prev = streamCommitted + oTxt;
  const tTxt = streamTail ? ((needSpace(prev, streamTail) ? ' ' : '') + streamTail) : '';
  document.getElementById('live-open').textContent = oTxt;
  document.getElementById('live-tail').textContent = tTxt;
}

function pickMime() {
  const cands = ['audio/webm;codecs=opus', 'audio/webm', 'audio/mp4', 'audio/ogg;codecs=opus'];
  if (!window.MediaRecorder) return '';
  for (const m of cands) {
    try { if (MediaRecorder.isTypeSupported(m)) return m; } catch (e) {}
  }
  return '';
}

function mimeExt(mime) {
  const s = String(mime || '').toLowerCase();
  if (s.includes('mp4') || s.includes('aac')) return 'm4a';
  if (s.includes('ogg')) return 'ogg';
  return 'webm';
}

function parseHotwordsList() {
  const raw = document.getElementById('hotwords').value.trim();
  if (!raw) return [];
  return raw.split(/[,，;；\n]+/).map(s => s.trim()).filter(Boolean).slice(0, 120);
}

function canStreamMic() {
  return Boolean(
    window.isSecureContext &&
    navigator.mediaDevices &&
    navigator.mediaDevices.getUserMedia &&
    (window.AudioContext || window.webkitAudioContext) &&
    window.WebSocket
  );
}

async function loadHealth() {
  const pill = document.getElementById('health-pill');
  const sub = document.getElementById('health-sub');
  try {
    const r = await fetch('/health');
    const d = await r.json();
    if (d.ok) {
      maxAudioSec = Number(d.max_audio_seconds || 180);
      pill.className = 'pill';
      pill.textContent = '在线 · ' + (d.languages || []).join('/');
      const wsTxt = d.ws_streaming ? ` · 实时流式(并发${d.max_concurrency || 1})` : '';
      sub.textContent = `TinyASR v${d.tinyasr_version} · ${d.threads} 线程 · 单次上限 ${maxAudioSec}s${wsTxt}` + (d.auth_enabled ? ' · 已开启 Token 鉴权' : ' · 局域网免鉴权');
      if (d.auth_enabled) document.getElementById('token-box').style.display = 'block';
    } else {
      pill.className = 'pill err';
      pill.textContent = '异常';
    }
  } catch (e) {
    pill.className = 'pill err';
    pill.textContent = '离线';
  }
  const canMic = Boolean(window.isSecureContext && navigator.mediaDevices && navigator.mediaDevices.getUserMedia);
  if (!canMic) {
    document.getElementById('https-tip').style.display = 'block';
    document.getElementById('rec-btn').disabled = true;
  }
}

function resetUiButton() {
  const btn = document.getElementById('rec-btn');
  btn.classList.remove('recording');
  btn.disabled = false;
  btn.textContent = curMode === 'stream' ? '⚡ 开始实时口述' : '🎤 开始录音';
}

function stopMeterAndTimers() {
  if (rafId) { cancelAnimationFrame(rafId); rafId = null; }
  if (timerId) { clearInterval(timerId); timerId = null; }
  if (maxTimerId) { clearTimeout(maxTimerId); maxTimerId = null; }
  if (wsFinalTimer) { clearTimeout(wsFinalTimer); wsFinalTimer = null; }
  analyser = null;
  document.getElementById('vol-bar').style.width = '0%';
}

function teardownStreamAudio() {
  if (streamNode) {
    try { streamNode.disconnect(); } catch (e) {}
    if (streamNode.port) { try { streamNode.port.onmessage = null; } catch (e) {} }
    try { streamNode.onaudioprocess = null; } catch (e) {}
    streamNode = null;
  }
  if (streamSource) { try { streamSource.disconnect(); } catch (e) {} streamSource = null; }
  if (muteGain) { try { muteGain.disconnect(); } catch (e) {} muteGain = null; }
  if (audioCtx) { try { audioCtx.close(); } catch (e) {} audioCtx = null; }
  if (recStream) { try { recStream.getTracks().forEach(t => t.stop()); } catch (e) {} recStream = null; }
  if (workletUrl) { try { URL.revokeObjectURL(workletUrl); } catch (e) {} workletUrl = null; }
}

function cleanupAllStream() {
  stopMeterAndTimers();
  teardownStreamAudio();
  if (ws) {
    try { ws.onopen = ws.onmessage = ws.onerror = ws.onclose = null; ws.close(); } catch (e) {}
    ws = null;
  }
  wsReady = false;
  wsStopping = false;
  isRecording = false;
  stopping = false;
  resetUiButton();
}

function toggleRecord() {
  if (isRecording) {
    if (curMode === 'stream') stopStreaming();
    else stopRecordingUpload();
  } else {
    if (curMode === 'stream') startStreaming();
    else startRecordingUpload();
  }
}

function flushOutBuf() {
  if (!outLen || !ws || ws.readyState !== WebSocket.OPEN) return;
  const packet = outBuf.slice(0, outLen);
  outLen = 0;
  try { ws.send(packet.buffer); } catch (e) {}
}

function pushFloatSamples(samples, inputSr) {
  if (!samples || !samples.length) return;
  // Volume meter (RMS)
  let sumSq = 0;
  for (let i = 0; i < samples.length; i++) sumSq += samples[i] * samples[i];
  const rms = Math.sqrt(sumSq / samples.length);
  const pct = Math.min(100, Math.round(rms * 420));
  document.getElementById('vol-bar').style.width = pct + '%';

  if (!ws || ws.readyState !== WebSocket.OPEN) return;

  if (inputSr === TARGET_SR) {
    for (let i = 0; i < samples.length; i++) {
      const v = Math.max(-1, Math.min(1, samples[i]));
      outBuf[outLen++] = v < 0 ? Math.round(v * 32768) : Math.round(v * 32767);
      if (outLen >= CHUNK_SAMPLES) flushOutBuf();
    }
    return;
  }

  // Linear interpolation downsampler with continuous phase accumulator
  const ratio = inputSr / TARGET_SR;
  let pos = dsFrac;
  const len = samples.length;
  while (pos < len) {
    const idx = Math.floor(pos);
    const frac = pos - idx;
    const s0 = idx === 0 ? (dsHasPrev ? dsPrev : samples[0]) : samples[idx - 1];
    const s1 = samples[idx];
    const interp = s0 + (s1 - s0) * frac;
    const v = Math.max(-1, Math.min(1, interp));
    outBuf[outLen++] = v < 0 ? Math.round(v * 32768) : Math.round(v * 32767);
    if (outLen >= CHUNK_SAMPLES) flushOutBuf();
    pos += ratio;
  }
  dsFrac = pos - len;
  dsPrev = samples[len - 1];
  dsHasPrev = true;
}

function renderMetrics(data, clientMs, modeLabel) {
  const durS = ((data.audio_duration_ms || 0) / 1000).toFixed(1);
  const speed = data.rtf > 0 ? (1 / data.rtf).toFixed(1) : '-';
  document.getElementById('metrics').innerHTML =
    `<span>模式：<strong>${modeLabel}</strong></span>` +
    `<span>语言：<strong>${data.lang || curLang}</strong></span>` +
    `<span>音频：<strong>${durS}s</strong></span>` +
    `<span>推理累计：<strong>${data.elapsed_ms || 0} ms</strong></span>` +
    (clientMs !== null ? `<span>总时长：<strong>${clientMs} ms</strong></span>` : '') +
    `<span>倍率：<strong>${speed}x 实时 (RTF ${data.rtf || 0})</strong></span>` +
    (data.hotwords_count ? `<span>热词：<strong>${data.hotwords_count}</strong></span>` : '');
}

async function setupStreamNode(ctx, stream) {
  const src = ctx.createMediaStreamSource(stream);
  streamSource = src;
  const gain = ctx.createGain();
  gain.gain.value = 0;
  muteGain = gain;
  const inputSr = ctx.sampleRate || 48000;

  let usedWorklet = false;
  if (ctx.audioWorklet && typeof AudioWorkletNode !== 'undefined') {
    try {
      const code =
        'class PcmCap extends AudioWorkletProcessor{' +
        'process(inputs){const ch=inputs[0]&&inputs[0][0];if(ch&&ch.length){this.port.postMessage(ch.slice(0));}return true;}' +
        '}registerProcessor("tinyasr-pcm-cap",PcmCap);';
      const blob = new Blob([code], { type: 'application/javascript' });
      workletUrl = URL.createObjectURL(blob);
      await ctx.audioWorklet.addModule(workletUrl);
      const node = new AudioWorkletNode(ctx, 'tinyasr-pcm-cap');
      node.port.onmessage = ev => {
        if (!isRecording) return;
        pushFloatSamples(ev.data, inputSr);
      };
      src.connect(node);
      node.connect(gain);
      gain.connect(ctx.destination);
      streamNode = node;
      usedWorklet = true;
    } catch (e) {
      usedWorklet = false;
    }
  }

  if (!usedWorklet) {
    const sp = ctx.createScriptProcessor(4096, 1, 1);
    sp.onaudioprocess = ev => {
      if (!isRecording) return;
      const ch = ev.inputBuffer.getChannelData(0);
      pushFloatSamples(ch, inputSr);
    };
    src.connect(sp);
    sp.connect(gain);
    gain.connect(ctx.destination);
    streamNode = sp;
  }
}

function startStreaming() {
  if (stopping) return;
  if (!canStreamMic()) {
    document.getElementById('https-tip').style.display = 'block';
    return;
  }
  document.getElementById('ws-tip').style.display = 'none';
  const AC = window.AudioContext || window.webkitAudioContext;
  // Create AudioContext synchronously inside user click handler (iOS Safari)
  let ctx;
  try {
    ctx = new AC();
    if (ctx.state === 'suspended') ctx.resume().catch(() => {});
  } catch (e) {
    setStatus('无法初始化音频上下文：' + (e.message || e));
    return;
  }
  audioCtx = ctx;

  const btn = document.getElementById('rec-btn');
  btn.disabled = true;
  setStatus('正在连接实时语音流并请求麦克风…');

  navigator.mediaDevices.getUserMedia({ audio: { echoCancellation: true, noiseSuppression: true, autoGainControl: true } })
    .then(async stream => {
      recStream = stream;
      if (ctx.state === 'suspended') {
        try { await ctx.resume(); } catch (e) {}
      }
      dsFrac = 0;
      dsPrev = 0;
      dsHasPrev = false;
      outLen = 0;
      streamFullText = '';
      streamClientStartMs = performance.now();
      updateLiveView('', '', '');
      document.getElementById('live-stream-box').classList.add('active');
      document.getElementById('result-text').value = '';
      document.getElementById('metrics').innerHTML = '';

      const proto = location.protocol === 'https:' ? 'wss:' : 'ws:';
      const params = new URLSearchParams({ lang: curLang, format: 'i16' });
      const tok = document.getElementById('api-token').value.trim();
      if (tok) params.set('token', tok);
      const sock = new WebSocket(`${proto}//${location.host}/ws/transcribe?${params.toString()}`);
      sock.binaryType = 'arraybuffer';
      ws = sock;
      wsReady = false;
      wsStopping = false;

      let streamAudioStarted = false;
      const startMicPipe = async () => {
        if (streamAudioStarted || !recStream) return;
        streamAudioStarted = true;
        await setupStreamNode(ctx, recStream);
      };

      sock.onopen = () => {
        const hw = parseHotwordsList();
        if (hw.length) {
          sock.send(JSON.stringify({ type: 'config', hotwords: hw }));
        }
      };

      sock.onmessage = async ev => {
        let msg;
        try { msg = JSON.parse(ev.data); } catch (e) { return; }
        if (msg.type === 'ready') {
          wsReady = true;
          isRecording = true;
          recStartMs = Date.now();
          await startMicPipe();
          btn.disabled = false;
          btn.classList.add('recording');
          btn.textContent = '⏹ 停止并定稿';
          setStatus('⚡ 实时聆听中… 0 秒（边说边出字，停顿自动定稿）');
          timerId = setInterval(() => {
            const s = Math.floor((Date.now() - recStartMs) / 1000);
            setStatus(`⚡ 实时聆听中… ${s} 秒（说完点「停止并定稿」）`);
          }, 250);
          maxTimerId = setTimeout(() => { if (isRecording) stopStreaming(); }, Math.max(10, maxAudioSec) * 1000);
        } else if (msg.type === 'update') {
          updateLiveView(msg.committed, msg.open, msg.tail);
          streamFullText = msg.text || '';
          document.getElementById('result-text').value = streamFullText;
        } else if (msg.type === 'final') {
          updateLiveView(msg.committed || msg.text || '', '', '');
          streamFullText = msg.text || '';
          document.getElementById('result-text').value = streamFullText;
          renderMetrics(msg, Math.round(performance.now() - streamClientStartMs), 'WebSocket 实时流式');
          cleanupAllStream();
          setStatus('✅ 实时转写完成并已定稿');
        } else if (msg.type === 'error') {
          const errMsg = msg.error || '流式服务异常';
          cleanupAllStream();
          setStatus('❌ ' + errMsg);
        }
      };

      sock.onerror = () => {
        if (!wsReady) {
          document.getElementById('ws-tip').style.display = 'block';
          cleanupAllStream();
          setStatus('❌ WebSocket 连接失败，请检查代理是否开启 Websockets 支持，或切换整段模式。');
        }
      };

      sock.onclose = () => {
        if (isRecording || wsStopping || !wsReady) {
          if (!wsReady) {
            document.getElementById('ws-tip').style.display = 'block';
            setStatus('❌ WebSocket 连接未建立，请检查代理是否开启 Websockets 支持。');
          } else if (wsStopping) {
            setStatus('✅ 连接已结束');
          } else {
            setStatus('连接已断开');
          }
          cleanupAllStream();
        }
      };
    })
    .catch(err => {
      cleanupAllStream();
      setStatus('无法开启麦克风：' + (err && err.message ? err.message : err));
    });
}

function stopStreaming() {
  if (!isRecording || stopping) return;
  stopping = true;
  wsStopping = true;
  const btn = document.getElementById('rec-btn');
  btn.disabled = true;
  setStatus('缓冲收尾并精修定稿中…');
  if (timerId) { clearInterval(timerId); timerId = null; }
  if (maxTimerId) { clearTimeout(maxTimerId); maxTimerId = null; }

  setTimeout(() => {
    flushOutBuf();
    teardownStreamAudio();
    document.getElementById('vol-bar').style.width = '0%';
    if (ws && ws.readyState === WebSocket.OPEN) {
      try { ws.send(JSON.stringify({ type: 'stop' })); } catch (e) {}
      wsFinalTimer = setTimeout(() => {
        cleanupAllStream();
        setStatus('✅ 已结束（定稿超时，已保留当前文字）');
      }, 5000);
    } else {
      cleanupAllStream();
      setStatus('✅ 已结束');
    }
  }, 250);
}

// === Legacy Upload Mode (100% compatible) ===
function startMeter(stream) {
  try {
    const AC = window.AudioContext || window.webkitAudioContext;
    if (!AC) return;
    audioCtx = new AC();
    const src = audioCtx.createMediaStreamSource(stream);
    analyser = audioCtx.createAnalyser();
    analyser.fftSize = 256;
    src.connect(analyser);
    const data = new Uint8Array(analyser.frequencyBinCount);
    const tick = () => {
      if (!analyser) return;
      analyser.getByteFrequencyData(data);
      let sum = 0;
      for (let i = 0; i < data.length; i++) sum += data[i];
      const pct = Math.min(100, Math.round((sum / data.length) * 1.4));
      document.getElementById('vol-bar').style.width = pct + '%';
      rafId = requestAnimationFrame(tick);
    };
    tick();
  } catch (e) {}
}

function startRecordingUpload() {
  if (stopping) return;
  if (!(navigator.mediaDevices && navigator.mediaDevices.getUserMedia && window.MediaRecorder)) {
    document.getElementById('https-tip').style.display = 'block';
    return;
  }
  const btn = document.getElementById('rec-btn');
  navigator.mediaDevices.getUserMedia({ audio: { echoCancellation: true, noiseSuppression: true, autoGainControl: true } })
    .then(stream => {
      recStream = stream;
      recChunks = [];
      const mime = pickMime();
      recorder = mime ? new MediaRecorder(stream, { mimeType: mime }) : new MediaRecorder(stream);
      const actualMime = recorder.mimeType || mime || 'audio/webm';
      recorder.ondataavailable = ev => { if (ev.data && ev.data.size > 0) recChunks.push(ev.data); };
      recorder.onstop = () => {
        const blob = new Blob(recChunks, { type: actualMime });
        if (recStream) { recStream.getTracks().forEach(t => t.stop()); recStream = null; }
        stopMeterAndTimers();
        if (audioCtx) { try { audioCtx.close(); } catch (e) {} audioCtx = null; }
        isRecording = false;
        stopping = false;
        resetUiButton();
        if (blob.size < 200) { setStatus('录音太短，请重试。'); return; }
        uploadAndTranscribe(blob, 'record.' + mimeExt(actualMime));
      };
      recorder.start();
      isRecording = true;
      recStartMs = Date.now();
      btn.classList.add('recording');
      btn.textContent = '⏹ 停止并识别';
      document.getElementById('live-stream-box').classList.remove('active');
      startMeter(stream);
      timerId = setInterval(() => {
        const s = Math.floor((Date.now() - recStartMs) / 1000);
        setStatus(`正在录音… ${s} 秒（说完点「停止并识别」）`);
      }, 250);
      maxTimerId = setTimeout(() => { if (isRecording) stopRecordingUpload(); }, Math.max(10, maxAudioSec) * 1000);
      setStatus('正在录音… 0 秒（说完点「停止并识别」）');
    })
    .catch(err => {
      setStatus('无法开启麦克风：' + (err.message || err));
    });
}

function stopRecordingUpload() {
  if (!isRecording || stopping || !recorder) return;
  stopping = true;
  const btn = document.getElementById('rec-btn');
  btn.disabled = true;
  setStatus('缓冲收尾中…');
  setTimeout(() => {
    try {
      if (recorder && recorder.state !== 'inactive') recorder.stop();
    } catch (e) {
      stopping = false;
      isRecording = false;
      resetUiButton();
    }
  }, 300);
}

function handleFile(input) {
  const f = input.files && input.files[0];
  input.value = '';
  if (!f) return;
  document.getElementById('live-stream-box').classList.remove('active');
  uploadAndTranscribe(f, f.name || 'audio.m4a');
}

async function uploadAndTranscribe(blob, filename) {
  setStatus('正在上传并识别…');
  const fd = new FormData();
  fd.append('file', blob, filename);
  fd.append('lang', curLang);
  const hw = document.getElementById('hotwords').value.trim();
  if (hw) fd.append('hotwords', hw);
  const headers = {};
  const tok = document.getElementById('api-token').value.trim();
  if (tok) headers['Authorization'] = 'Bearer ' + tok;
  const t0 = performance.now();
  try {
    const resp = await fetch('/transcribe', { method: 'POST', headers, body: fd });
    const data = await resp.json().catch(() => ({}));
    const clientMs = Math.round(performance.now() - t0);
    if (!resp.ok || !data.ok) {
      setStatus('识别失败：' + (data.error || ('HTTP ' + resp.status)));
      return;
    }
    document.getElementById('result-text').value = data.text || '';
    renderMetrics(data, clientMs, 'POST 整段识别');
    setStatus('✅ 识别完成');
  } catch (e) {
    setStatus('请求异常：' + (e.message || e));
  }
}

async function copyResult() {
  const txt = document.getElementById('result-text').value || '';
  if (!txt) { setStatus('没有可复制的文字'); return; }
  if (navigator.clipboard && window.isSecureContext) {
    try { await navigator.clipboard.writeText(txt); setStatus('✅ 已复制到剪贴板'); return; } catch (e) {}
  }
  const ta = document.createElement('textarea');
  ta.value = txt;
  ta.style.position = 'fixed';
  ta.style.left = '-9999px';
  document.body.appendChild(ta);
  ta.focus(); ta.select();
  let ok = false;
  try { ok = document.execCommand('copy'); } catch (e) {}
  document.body.removeChild(ta);
  setStatus(ok ? '✅ 已复制到剪贴板' : '请手动选中文本框按 Ctrl/Cmd+C 复制');
}

loadHealth();
</script>
</body>
</html>
"##;

struct LoadedPack {
    models: Models,
    lang_code: String,
    model_langs: Vec<String>,
}

struct AppState {
    packs: HashMap<String, LoadedPack>,
    queue: Arc<Semaphore>,
    api_token: Option<String>,
    max_audio_seconds: u32,
    max_concurrency: usize,
    threads: usize,
}

#[derive(Serialize)]
struct HealthResponse {
    ok: bool,
    service: &'static str,
    tinyasr_version: u32,
    languages: Vec<String>,
    model_langs: HashMap<String, Vec<String>>,
    threads: usize,
    max_concurrency: usize,
    ws_streaming: bool,
    auth_enabled: bool,
    max_audio_seconds: u32,
}

#[derive(Serialize)]
struct SegmentOut {
    text: String,
    start_ms: u32,
    end_ms: u32,
}

#[derive(Serialize)]
struct TranscribeResponse {
    ok: bool,
    text: String,
    lang: String,
    audio_duration_ms: u32,
    elapsed_ms: u64,
    rtf: f64,
    hotwords_count: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    segments: Option<Vec<SegmentOut>>,
}

#[derive(Serialize)]
struct ErrorResponse {
    ok: bool,
    error: String,
}

#[derive(Deserialize)]
struct WsQuery {
    #[serde(default)]
    lang: Option<String>,
    #[serde(default)]
    hotwords: Option<String>,
    #[serde(default)]
    token: Option<String>,
    #[serde(default)]
    format: Option<String>,
}

enum WsCmd {
    SetHotwords(Vec<String>),
    Audio(Vec<f32>),
    Finish,
}

fn err_resp(status: StatusCode, msg: impl Into<String>) -> Response {
    (
        status,
        Json(ErrorResponse {
            ok: false,
            error: msg.into(),
        }),
    )
        .into_response()
}

fn env_str(key: &str, default: &str) -> String {
    env::var(key)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| default.to_string())
}

fn resolve_lang_key(raw: &str) -> String {
    let low = raw.trim().to_lowercase();
    if low.starts_with("en") {
        "en".to_string()
    } else if low.starts_with("zh") || low == "cmn" || low == "cn" || low.is_empty() {
        "zh".to_string()
    } else {
        low
    }
}

fn check_auth_with_query(
    headers: &HeaderMap,
    query_token: Option<&str>,
    expected: &Option<String>,
) -> bool {
    let Some(exp) = expected.as_deref() else {
        return true;
    };
    if let Some(auth) = headers.get("authorization").and_then(|v| v.to_str().ok()) {
        if let Some(tok) = auth
            .strip_prefix("Bearer ")
            .or_else(|| auth.strip_prefix("bearer "))
        {
            if tok.trim() == exp {
                return true;
            }
        }
    }
    if let Some(key) = headers.get("x-api-key").and_then(|v| v.to_str().ok()) {
        if key.trim() == exp {
            return true;
        }
    }
    if let Some(qt) = query_token {
        if qt.trim() == exp {
            return true;
        }
    }
    false
}

fn check_auth(headers: &HeaderMap, expected: &Option<String>) -> bool {
    check_auth_with_query(headers, None, expected)
}

fn parse_hotwords(raw: &str) -> Vec<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let items: Vec<String> = if trimmed.starts_with('[') {
        serde_json::from_str::<Vec<String>>(trimmed).unwrap_or_default()
    } else {
        trimmed
            .split([',', '，', ';', '；', '\n', '\r'])
            .map(|s| s.trim().to_string())
            .collect()
    };
    let mut out = Vec::new();
    for item in items {
        let s = item.trim();
        if s.is_empty() || s.chars().count() > 32 {
            continue;
        }
        if !out.iter().any(|x: &String| x == s) {
            out.push(s.to_string());
        }
        if out.len() >= 120 {
            break;
        }
    }
    out
}

fn parse_hotwords_json_value(v: &serde_json::Value) -> Vec<String> {
    match v {
        serde_json::Value::Array(arr) => {
            let mut out = Vec::new();
            for item in arr {
                if let Some(s) = item.as_str() {
                    let t = s.trim();
                    if !t.is_empty() && t.chars().count() <= 32 && !out.iter().any(|x: &String| x == t) {
                        out.push(t.to_string());
                        if out.len() >= 120 {
                            break;
                        }
                    }
                }
            }
            out
        }
        serde_json::Value::String(s) => parse_hotwords(s),
        _ => Vec::new(),
    }
}

fn is_closing_punct(s: &str) -> bool {
    s.chars().next().is_some_and(|c| {
        matches!(
            c,
            '.' | ',' | '!' | '?' | ';' | ':' | ')' | ']' | '}' | '。' | '，' | '！' | '？' | '；' | '：' | '、' | '）' | '】' | '》' | '”' | '’' | '%'
        )
    })
}

fn is_opening_punct(s: &str) -> bool {
    s.chars()
        .last()
        .is_some_and(|c| matches!(c, '(' | '[' | '{' | '（' | '【' | '《' | '“' | '‘'))
}

fn assemble_words(words: &[Word]) -> String {
    assemble_word_slices(&[words])
}

fn assemble_word_slices(slices: &[&[Word]]) -> String {
    let mut out = String::new();
    for words in slices {
        for w in *words {
            let t = w.text.trim();
            if t.is_empty() {
                continue;
            }
            if out.is_empty() {
                out.push_str(t);
                continue;
            }
            if w.join || is_closing_punct(t) || is_opening_punct(&out) {
                out.push_str(t);
            } else {
                let prev_ascii = out
                    .chars()
                    .last()
                    .is_some_and(|c| c.is_ascii_alphanumeric() || c.is_ascii_punctuation());
                let next_ascii = t.chars().next().is_some_and(|c| c.is_ascii_alphanumeric());
                if prev_ascii || next_ascii {
                    out.push(' ');
                }
                out.push_str(t);
            }
        }
    }
    out.trim().to_string()
}

fn decode_pcm_bytes(bytes: &[u8], pcm_f32: bool) -> Vec<f32> {
    if pcm_f32 {
        let usable = bytes.len() - (bytes.len() % 4);
        let mut out = Vec::with_capacity(usable / 4);
        for c in bytes[..usable].chunks_exact(4) {
            let v = f32::from_le_bytes([c[0], c[1], c[2], c[3]]);
            out.push(if v.is_finite() { v.clamp(-1.0, 1.0) } else { 0.0 });
        }
        out
    } else {
        let usable = bytes.len() - (bytes.len() % 2);
        let mut out = Vec::with_capacity(usable / 2);
        for c in bytes[..usable].chunks_exact(2) {
            let s = i16::from_le_bytes([c[0], c[1]]);
            out.push((s as f32) / 32768.0);
        }
        out
    }
}

async fn decode_audio_to_f32_pcm(audio_bytes: Vec<u8>, max_seconds: u32) -> Result<Vec<f32>, String> {
    if audio_bytes.is_empty() {
        return Err("音频文件为空".to_string());
    }
    let mut child = Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-i",
            "pipe:0",
            "-t",
            &max_seconds.to_string(),
            "-ar",
            &SAMPLE_RATE.to_string(),
            "-ac",
            "1",
            "-f",
            "f32le",
            "pipe:1",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("无法启动 ffmpeg：{e}"))?;

    let mut stdin = child.stdin.take().ok_or("ffmpeg stdin unavailable")?;
    let mut stdout = child.stdout.take().ok_or("ffmpeg stdout unavailable")?;
    let mut stderr = child.stderr.take().ok_or("ffmpeg stderr unavailable")?;

    let writer = tokio::spawn(async move {
        let _ = stdin.write_all(&audio_bytes).await;
        let _ = stdin.shutdown().await;
    });

    let read_fut = async {
        let mut pcm_bytes = Vec::new();
        let mut err_bytes = Vec::new();
        let (r_out, r_err) = tokio::join!(
            stdout.read_to_end(&mut pcm_bytes),
            stderr.read_to_end(&mut err_bytes)
        );
        let _ = writer.await;
        let status = child
            .wait()
            .await
            .map_err(|e| format!("等待 ffmpeg 失败：{e}"))?;
        r_out.map_err(|e| format!("读取音频流失败：{e}"))?;
        r_err.map_err(|e| format!("读取 ffmpeg 错误输出失败：{e}"))?;
        if !status.success() {
            let err_msg = String::from_utf8_lossy(&err_bytes);
            return Err(format!("音频解码失败：{}", err_msg.trim()));
        }
        Ok(pcm_bytes)
    };

    let pcm_bytes = timeout(Duration::from_secs(30), read_fut)
        .await
        .map_err(|_| "音频解码超时（>30s）".to_string())??;

    if pcm_bytes.len() < 4 {
        return Err("音频中未解码出有效采样".to_string());
    }
    Ok(decode_pcm_bytes(&pcm_bytes, true))
}

async fn index_handler() -> Html<&'static str> {
    Html(INDEX_HTML)
}

async fn health_handler(State(state): State<Arc<AppState>>) -> Json<HealthResponse> {
    let mut languages: Vec<String> = state.packs.keys().cloned().collect();
    languages.sort();
    let mut model_langs = HashMap::new();
    for (k, v) in &state.packs {
        model_langs.insert(k.clone(), v.model_langs.clone());
    }
    Json(HealthResponse {
        ok: true,
        service: "tinyasr-service",
        tinyasr_version: tinyasr::version(),
        languages,
        model_langs,
        threads: state.threads,
        max_concurrency: state.max_concurrency,
        ws_streaming: true,
        auth_enabled: state.api_token.is_some(),
        max_audio_seconds: state.max_audio_seconds,
    })
}

async fn ws_transcribe_handler(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(query): Query<WsQuery>,
    ws: WebSocketUpgrade,
) -> Response {
    if !check_auth_with_query(&headers, query.token.as_deref(), &state.api_token) {
        return err_resp(StatusCode::UNAUTHORIZED, "Invalid or missing API token");
    }

    let lang_key = resolve_lang_key(query.lang.as_deref().unwrap_or("zh"));
    if !state.packs.contains_key(&lang_key) {
        let mut avail: Vec<String> = state.packs.keys().cloned().collect();
        avail.sort();
        return err_resp(
            StatusCode::BAD_REQUEST,
            format!("未加载语言包 '{lang_key}'（可用：{}）", avail.join(", ")),
        );
    }

    let initial_hotwords = query
        .hotwords
        .as_deref()
        .map(parse_hotwords)
        .unwrap_or_default();
    let pcm_f32 = query
        .format
        .as_deref()
        .map(|s| s.trim().eq_ignore_ascii_case("f32"))
        .unwrap_or(false);

    ws.max_message_size(4 * 1024 * 1024)
        .on_upgrade(move |socket| {
            handle_ws_session(socket, state, lang_key, initial_hotwords, pcm_f32)
        })
}

async fn handle_ws_session(
    mut socket: WebSocket,
    state: Arc<AppState>,
    lang_key: String,
    initial_hotwords: Vec<String>,
    pcm_f32: bool,
) {
    let permit = match timeout(Duration::from_secs(10), state.queue.clone().acquire_owned()).await {
        Ok(Ok(p)) => p,
        _ => {
            let msg = json!({ "type": "error", "error": "识别队列繁忙，请稍后重试" }).to_string();
            let _ = socket.send(Message::Text(msg.into())).await;
            let _ = socket.send(Message::Close(None)).await;
            return;
        }
    };

    let max_audio_seconds = state.max_audio_seconds;
    let max_samples = (max_audio_seconds as usize) * (SAMPLE_RATE as usize);
    let (cmd_tx, mut cmd_rx) = mpsc::channel::<WsCmd>(64);
    let (evt_tx, mut evt_rx) = mpsc::unbounded_channel::<String>();
    let state_worker = Arc::clone(&state);
    let lang_worker = lang_key.clone();

    let worker = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let Some(pack) = state_worker.packs.get(&lang_worker) else {
            let _ = evt_tx.send(json!({ "type": "error", "error": "语言包未加载" }).to_string());
            return;
        };

        let mut session = match Session::new(&pack.models, &pack.lang_code, Options::default()) {
            Ok(s) => s,
            Err(e) => {
                let _ = evt_tx
                    .send(json!({ "type": "error", "error": format!("创建流式会话失败：{e}") }).to_string());
                return;
            }
        };

        let mut hw_count = initial_hotwords.len();
        if !initial_hotwords.is_empty() {
            let refs: Vec<&str> = initial_hotwords.iter().map(|s| s.as_str()).collect();
            session.set_context_phrases(&refs, DEFAULT_CONTEXT_SCORE);
        }

        let _ = evt_tx.send(
            json!({
                "type": "ready",
                "lang": lang_worker,
                "sample_rate": SAMPLE_RATE,
                "format": if pcm_f32 { "f32" } else { "i16" },
                "max_audio_seconds": max_audio_seconds,
                "hotwords_count": hw_count,
            })
            .to_string(),
        );

        let mut committed_words: Vec<Word> = Vec::new();
        let mut open_words: Vec<Word> = Vec::new();
        let mut tail_words: Vec<Word> = Vec::new();
        let mut total_samples: usize = 0;
        let mut infer_elapsed = Duration::ZERO;

        let apply_events = |events: Vec<Event>,
                            committed: &mut Vec<Word>,
                            open: &mut Vec<Word>,
                            tail: &mut Vec<Word>|
         -> bool {
            let mut changed = false;
            for ev in events {
                match ev {
                    Event::Commit(ws) => {
                        if !ws.is_empty() {
                            committed.extend(ws);
                            changed = true;
                        }
                    }
                    Event::Replace(ws) => {
                        *committed = ws;
                        open.clear();
                        tail.clear();
                        changed = true;
                    }
                    Event::Partial { open: o, tail: t } => {
                        *open = o;
                        *tail = t;
                        changed = true;
                    }
                    Event::Eou { .. } => {}
                }
            }
            changed
        };

        while let Some(cmd) = cmd_rx.blocking_recv() {
            match cmd {
                WsCmd::SetHotwords(hw) => {
                    hw_count = hw.len();
                    let refs: Vec<&str> = hw.iter().map(|s| s.as_str()).collect();
                    session.set_context_phrases(&refs, DEFAULT_CONTEXT_SCORE);
                }
                WsCmd::Audio(samples) => {
                    if samples.is_empty() {
                        continue;
                    }
                    let remain = max_samples.saturating_sub(total_samples);
                    if remain == 0 {
                        break;
                    }
                    let slice = if samples.len() > remain {
                        &samples[..remain]
                    } else {
                        &samples[..]
                    };
                    total_samples += slice.len();

                    let t0 = Instant::now();
                    let events = session.push(slice);
                    infer_elapsed += t0.elapsed();

                    if apply_events(events, &mut committed_words, &mut open_words, &mut tail_words)
                    {
                        let committed_text = assemble_words(&committed_words);
                        let open_text = assemble_words(&open_words);
                        let tail_text = assemble_words(&tail_words);
                        let full_text =
                            assemble_word_slices(&[&committed_words, &open_words, &tail_words]);
                        let dur_ms =
                            ((total_samples as f64) / (SAMPLE_RATE as f64) * 1000.0).round() as u32;
                        let _ = evt_tx.send(
                            json!({
                                "type": "update",
                                "committed": committed_text,
                                "open": open_text,
                                "tail": tail_text,
                                "text": full_text,
                                "is_final": false,
                                "audio_duration_ms": dur_ms,
                            })
                            .to_string(),
                        );
                    }
                    if total_samples >= max_samples {
                        break;
                    }
                }
                WsCmd::Finish => break,
            }
        }

        let t0 = Instant::now();
        let tail_events = session.finish();
        infer_elapsed += t0.elapsed();
        apply_events(
            tail_events,
            &mut committed_words,
            &mut open_words,
            &mut tail_words,
        );
        open_words.clear();
        tail_words.clear();

        let final_text = assemble_words(&committed_words);
        let audio_duration_ms =
            ((total_samples as f64) / (SAMPLE_RATE as f64) * 1000.0).round() as u32;
        let elapsed_ms = infer_elapsed.as_millis() as u64;
        let rtf = if audio_duration_ms > 0 {
            ((elapsed_ms as f64) / (audio_duration_ms as f64) * 1000.0).round() / 1000.0
        } else {
            0.0
        };

        let _ = evt_tx.send(
            json!({
                "type": "final",
                "committed": final_text,
                "open": "",
                "tail": "",
                "text": final_text,
                "is_final": true,
                "audio_duration_ms": audio_duration_ms,
                "elapsed_ms": elapsed_ms,
                "rtf": rtf,
                "hotwords_count": hw_count,
            })
            .to_string(),
        );
    });

    let mut finishing = false;
    loop {
        tokio::select! {
            maybe_out = evt_rx.recv() => {
                match maybe_out {
                    Some(text) => {
                        if socket.send(Message::Text(text.into())).await.is_err() {
                            break;
                        }
                    }
                    None => break,
                }
            }
            maybe_in = timeout(Duration::from_secs(60), socket.recv()), if !finishing => {
                match maybe_in {
                    Ok(Some(Ok(Message::Binary(bytes)))) => {
                        let samples = decode_pcm_bytes(&bytes, pcm_f32);
                        if !samples.is_empty() {
                            if cmd_tx.send(WsCmd::Audio(samples)).await.is_err() {
                                finishing = true;
                            }
                        }
                    }
                    Ok(Some(Ok(Message::Text(txt)))) => {
                        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&txt) {
                            let kind = val.get("type").and_then(|v| v.as_str()).unwrap_or("");
                            match kind {
                                "stop" | "finish" => {
                                    let _ = cmd_tx.send(WsCmd::Finish).await;
                                    finishing = true;
                                }
                                "config" => {
                                    if let Some(hw_val) = val.get("hotwords") {
                                        let hw = parse_hotwords_json_value(hw_val);
                                        let _ = cmd_tx.send(WsCmd::SetHotwords(hw)).await;
                                    }
                                }
                                "ping" => {
                                    let _ = socket.send(Message::Text(r#"{"type":"pong"}"#.into())).await;
                                }
                                _ => {}
                            }
                        }
                    }
                    Ok(Some(Ok(Message::Ping(p)))) => {
                        let _ = socket.send(Message::Pong(p)).await;
                    }
                    Ok(Some(Ok(Message::Close(_)))) | Ok(None) | Ok(Some(Err(_))) => {
                        break;
                    }
                    Err(_) => {
                        // 60s idle timeout: finalize cleanly
                        let _ = cmd_tx.send(WsCmd::Finish).await;
                        finishing = true;
                    }
                    _ => {}
                }
            }
        }
    }

    drop(cmd_tx);
    let _ = worker.await;
    let _ = socket.send(Message::Close(None)).await;
}

async fn transcribe_handler(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    mut multipart: Multipart,
) -> Response {
    if !check_auth(&headers, &state.api_token) {
        return err_resp(StatusCode::UNAUTHORIZED, "Invalid or missing API token");
    }

    let mut audio_bytes: Option<Vec<u8>> = None;
    let mut lang_raw = String::from("zh");
    let mut hotwords_raw = String::new();
    let mut include_segments = false;

    loop {
        let next = match multipart.next_field().await {
            Ok(f) => f,
            Err(e) => return err_resp(StatusCode::BAD_REQUEST, format!("无效的 multipart 请求：{e}")),
        };
        let Some(field) = next else { break };
        let name = field.name().unwrap_or("").to_string();
        match name.as_str() {
            "file" | "audio" => match field.bytes().await {
                Ok(b) => audio_bytes = Some(b.to_vec()),
                Err(e) => return err_resp(StatusCode::BAD_REQUEST, format!("读取上传音频失败：{e}")),
            },
            "lang" => {
                if let Ok(t) = field.text().await {
                    lang_raw = t;
                }
            }
            "hotwords" => {
                if let Ok(t) = field.text().await {
                    hotwords_raw = t;
                }
            }
            "include_segments" => {
                if let Ok(t) = field.text().await {
                    let v = t.trim().to_lowercase();
                    include_segments = matches!(v.as_str(), "1" | "true" | "yes");
                }
            }
            _ => {}
        }
    }

    let Some(raw_audio) = audio_bytes else {
        return err_resp(StatusCode::BAD_REQUEST, "缺少音频字段 file（或 audio）");
    };

    let lang_key = resolve_lang_key(&lang_raw);
    if !state.packs.contains_key(&lang_key) {
        let mut avail: Vec<String> = state.packs.keys().cloned().collect();
        avail.sort();
        return err_resp(
            StatusCode::BAD_REQUEST,
            format!("未加载语言包 '{lang_key}'（可用：{}）", avail.join(", ")),
        );
    }

    let hotwords = parse_hotwords(&hotwords_raw);
    let t0 = Instant::now();

    let pcm = match decode_audio_to_f32_pcm(raw_audio, state.max_audio_seconds).await {
        Ok(p) => p,
        Err(e) => return err_resp(StatusCode::BAD_REQUEST, e),
    };
    let raw_samples = pcm.len();
    let audio_duration_ms = ((raw_samples as f64) / (SAMPLE_RATE as f64) * 1000.0).round() as u32;

    let _permit = match state.queue.acquire().await {
        Ok(p) => p,
        Err(_) => return err_resp(StatusCode::SERVICE_UNAVAILABLE, "识别队列不可用"),
    };

    let state_clone = Arc::clone(&state);
    let lang_key_clone = lang_key.clone();
    let hw_count = hotwords.len();

    let decode_res = tokio::task::spawn_blocking(
        move || -> Result<(String, Option<Vec<SegmentOut>>), String> {
            let pack = state_clone
                .packs
                .get(&lang_key_clone)
                .ok_or_else(|| "语言包未加载".to_string())?;

            // 0.3s silence padding on both ends to prevent VAD head/tail clipping
            let pad = (SAMPLE_RATE as usize) * 3 / 10;
            let mut padded = Vec::with_capacity(pcm.len() + pad * 2);
            padded.resize(pad, 0.0);
            padded.extend_from_slice(&pcm);
            padded.resize(padded.len() + pad, 0.0);

            let mut tx = Transcription::new(&pack.models, &pack.lang_code, DEFAULT_BEAM)?;
            if !hotwords.is_empty() {
                let refs: Vec<&str> = hotwords.iter().map(|s| s.as_str()).collect();
                tx.set_context_phrases(&refs, DEFAULT_CONTEXT_SCORE);
            }
            tx.push(&padded);
            tx.finish();

            let mut all_words: Vec<Word> = Vec::new();
            let mut segments: Vec<SegmentOut> = Vec::new();
            let pad_s = (pad as f32) / (SAMPLE_RATE as f32);
            for piece in tx {
                if piece.is_empty() {
                    continue;
                }
                if include_segments {
                    let seg_text = assemble_words(&piece);
                    if !seg_text.is_empty() {
                        let s_ms =
                            ((piece.first().unwrap().start - pad_s).max(0.0) * 1000.0).round() as u32;
                        let e_ms =
                            ((piece.last().unwrap().end - pad_s).max(0.0) * 1000.0).round() as u32;
                        segments.push(SegmentOut {
                            text: seg_text,
                            start_ms: s_ms,
                            end_ms: e_ms,
                        });
                    }
                }
                all_words.extend(piece);
            }

            let text = assemble_words(&all_words);
            Ok((text, if include_segments { Some(segments) } else { None }))
        },
    )
    .await;

    let (text, segments) = match decode_res {
        Ok(Ok(pair)) => pair,
        Ok(Err(e)) => return err_resp(StatusCode::INTERNAL_SERVER_ERROR, format!("识别失败：{e}")),
        Err(e) => return err_resp(StatusCode::INTERNAL_SERVER_ERROR, format!("识别线程异常：{e}")),
    };

    let elapsed_ms = t0.elapsed().as_millis() as u64;
    let rtf = if audio_duration_ms > 0 {
        ((elapsed_ms as f64) / (audio_duration_ms as f64) * 1000.0).round() / 1000.0
    } else {
        0.0
    };

    Json(TranscribeResponse {
        ok: true,
        text,
        lang: lang_key,
        audio_duration_ms,
        elapsed_ms,
        rtf,
        hotwords_count: hw_count,
        segments,
    })
    .into_response()
}

fn load_pack(
    models_dir: &Path,
    key: &str,
    asr_file: &str,
    vad_path: &Path,
    threads: usize,
) -> Option<LoadedPack> {
    let asr_path: PathBuf = models_dir.join(asr_file);
    if !asr_path.is_file() {
        eprintln!(
            "[tinyasr-service] WARN: model missing for '{key}': {}",
            asr_path.display()
        );
        return None;
    }
    let t0 = Instant::now();
    match Models::load_file(&asr_path, vad_path) {
        Ok(mut models) => {
            models.set_threads(threads);
            let model_langs: Vec<String> =
                models.langs().into_iter().map(|s| s.to_string()).collect();
            let lang_code = model_langs
                .iter()
                .find(|c| c.eq_ignore_ascii_case(key) || c.to_lowercase().starts_with(key))
                .cloned()
                .or_else(|| model_langs.first().cloned())
                .unwrap_or_else(|| key.to_string());
            eprintln!(
                "[tinyasr-service] Loaded '{key}' (lang={lang_code}, langs={model_langs:?}) from {} in {}ms",
                asr_path.display(),
                t0.elapsed().as_millis()
            );
            Some(LoadedPack {
                models,
                lang_code,
                model_langs,
            })
        }
        Err(e) => {
            eprintln!("[tinyasr-service] ERROR: failed to load '{key}': {e}");
            None
        }
    }
}

fn static_asset(content_type: &'static str, body: &'static [u8]) -> Response {
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, content_type),
            (header::CACHE_CONTROL, "public, max-age=86400"),
        ],
        body,
    )
        .into_response()
}

#[tokio::main]
async fn main() {
    let host = env_str("ASR_HOST", "0.0.0.0");
    let port: u16 = env_str("ASR_PORT", "8891").parse().unwrap_or(8891);
    let models_dir = PathBuf::from(env_str("ASR_MODELS_DIR", "/app/models"));
    let vad_file = env_str("ASR_VAD_MODEL", "silero_vad.onnx");
    let zh_file = env_str("ASR_ZH_MODEL", "zh.tzf");
    let en_file = env_str("ASR_EN_MODEL", "en-es-it-pt.tzf");
    let default_threads = std::thread::available_parallelism()
        .map(|n| n.get().min(4))
        .unwrap_or(2);
    let threads: usize = env_str("ASR_THREADS", &default_threads.to_string())
        .parse()
        .unwrap_or(default_threads)
        .max(1);
    let max_concurrency: usize = env_str("ASR_MAX_CONCURRENCY", "2")
        .parse()
        .unwrap_or(2)
        .max(1);
    let max_audio_seconds: u32 = env_str("ASR_MAX_AUDIO_SECONDS", "180")
        .parse()
        .unwrap_or(180)
        .max(10);
    let max_upload_mb: usize = env_str("ASR_MAX_UPLOAD_MB", "25")
        .parse()
        .unwrap_or(25)
        .max(1);
    let api_token = env::var("ASR_API_TOKEN")
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty());

    let vad_path = models_dir.join(&vad_file);
    if !vad_path.is_file() {
        eprintln!(
            "[tinyasr-service] FATAL: VAD model not found at {}",
            vad_path.display()
        );
        std::process::exit(1);
    }

    let mut packs = HashMap::new();
    if let Some(p) = load_pack(&models_dir, "zh", &zh_file, &vad_path, threads) {
        packs.insert("zh".to_string(), p);
    }
    if let Some(p) = load_pack(&models_dir, "en", &en_file, &vad_path, threads) {
        packs.insert("en".to_string(), p);
    }
    if packs.is_empty() {
        eprintln!(
            "[tinyasr-service] FATAL: no language models loaded from {}",
            models_dir.display()
        );
        std::process::exit(1);
    }

    let state = Arc::new(AppState {
        packs,
        queue: Arc::new(Semaphore::new(max_concurrency)),
        api_token,
        max_audio_seconds,
        max_concurrency,
        threads,
    });

    let app = Router::new()
        .route("/", get(index_handler))
        .route("/favicon.ico", get(|| async { static_asset("image/x-icon", FAVICON_ICO) }))
        .route("/favicon.svg", get(|| async { static_asset("image/svg+xml; charset=utf-8", FAVICON_SVG) }))
        .route("/icon.png", get(|| async { static_asset("image/png", ICON_PNG) }))
        .route("/logo.png", get(|| async { static_asset("image/png", ICON_PNG) }))
        .route("/apple-touch-icon.png", get(|| async { static_asset("image/png", APPLE_TOUCH_ICON_PNG) }))
        .route("/health", get(health_handler))
        .route("/transcribe", post(transcribe_handler))
        .route("/ws/transcribe", get(ws_transcribe_handler))
        .layer(DefaultBodyLimit::max(max_upload_mb * 1024 * 1024))
        .with_state(state);

    let addr: SocketAddr = format!("{host}:{port}").parse().expect("valid bind addr");
    eprintln!(
        "[tinyasr-service] Listening on http://{addr} (tinyasr v{}, threads={threads}, max_concurrency={max_concurrency}, ws=true)",
        tinyasr::version()
    );
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("bind failed");
    axum::serve(listener, app).await.expect("server error");
}
