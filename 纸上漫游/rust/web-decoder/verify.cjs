// Node-only integration tests for the exact binary embedded in exported HTML.
// Run with no arguments for fixtures, or provide an expanded JSON / timed book.
const assert = require('node:assert/strict')
const fs = require('node:fs')
const path = require('node:path')
const file = fs.readFileSync(path.join(__dirname, 'decoder.wasm'))
const mod = new WebAssembly.Module(file)
assert.deepEqual(WebAssembly.Module.imports(mod), [])
const wasm = new WebAssembly.Instance(mod).exports
const decode = new TextDecoder('utf-8', { fatal: true })
const read = ptr => JSON.parse(decode.decode(new Uint8Array(wasm.memory.buffer, ptr, wasm.len())))
function init(data) {
  const bytes = new TextEncoder().encode(typeof data === 'string' ? data : JSON.stringify(data))
  const ptr = wasm.alloc(bytes.length)
  assert.ok(ptr)
  new Uint8Array(wasm.memory.buffer, ptr, bytes.length).set(bytes)
  return read(wasm.init(ptr, bytes.length))
}
function frame(i, t) {
  const out = read(wasm.scene(i, t))
  assert.ok(!out.error, JSON.stringify({i, t, error: out.error}))
  assert.ok(Object.values(out.cam).every(Number.isFinite))
  for (const c of out.cards) {
    assert.ok(c.asset && Number.isFinite(c.a) && Number.isFinite(c.shadow))
    assert.ok(c.weld === null || (c.joint && typeof c.weld === 'string' && c.weld.length))
    assert.ok(c.floor.length === 4 && c.floor.every(Number.isFinite))
    assert.ok(c.q.length === 4 && c.sq.length === 4)
    for (const p of [...c.q, ...c.sq, ...(c.front || [])]) {
      assert.ok(p.length === 2 && p.every(Number.isFinite))
    }
  }
  return out
}

assert.ok(read(wasm.scene(0, 0)).error)
assert.equal(wasm.alloc(-1), 0)
assert.ok(read(wasm.init(0, 4)).error)
assert.ok(init('{').error)
assert.ok(init({shots: []}).error)

const camera = { x: 0, y: 0, pitch: 0, span: 6.75 }
const shot = { _seconds: 2, _anchors: { cue: 1 }, camera, layers: [
  { asset: '纸', x: [[0, 0], ['@cue', 1]], h: 1, opacity: 0.8, shadow: 0.5,
    pocket: { front: 9, lip: [[0, 0.5], [1, 0.5]] } },
] }
const rig = { skeleton: { nodes: [
  {name: '甲', asset: '纸', at: [0, 0], weld: '组'},
  {name: '乙', asset: '纸', at: [0, 1], parent: '甲', weld: '组'},
], tracks: { 甲: [[0, 0], [1, 90]] } } }
const sample = { fps: 24, ratios: { 纸: 1 }, shots: [
  shot, { _seconds: 2, camera: {...camera, x: 1}, turn: 0.8, layers: [rig, {...rig, x: 2}] },
] }
assert.ok(init(sample).ok)
for (const [i, t] of [[-1, 0], [2, 0], [0, NaN], [0, -1], [1, Infinity], [1, 3]]) {
  assert.ok(read(wasm.scene(i, t)).error)
}
const {cards: [back, front], turn} = frame(0, 0)
assert.equal(turn, null)
assert.deepEqual(back.q, [[880,380], [1040,380], [1040,540], [880,540]])
assert.deepEqual(back.floor.slice(0, 2), [960,539.68])
assert.ok(Math.abs(back.floor[2] - 76.8) < 1e-9)
assert.ok(Math.abs(back.floor[3] - 0.034) < 1e-9)
assert.equal(back.front, null)
assert.deepEqual(front.front, [[880,460], [1040,460], [1040,540], [880,540]])
assert.equal(front.shadow, 0)
assert.equal(frame(0, 0.5).cards[0].q[0][0], 960)
assert.equal(frame(0, 2).turn, 0.5)
assert.deepEqual(frame(0, 2).cam, frame(1, 0).cam)
const parts = frame(1, 1.2).cards
assert.equal(parts.length, 4)
assert.equal(parts[0].weld, parts[1].weld)
assert.notEqual(parts[0].weld, parts[2].weld)
assert.notDeepEqual(parts[1].q, frame(1, 1.5).cards[1].q)
assert.ok(init({...sample, ratios: {}}).ok)
assert.ok(read(wasm.scene(0, 0)).error)
assert.ok(init('null').error)
assert.ok(read(wasm.scene(0, 0)).error)
console.log(JSON.stringify({bytes: file.length, imports: 0, fixtures: 'ok'}))

if (process.argv[2]) {
  const book = JSON.parse(fs.readFileSync(process.argv[2], 'utf8').replace(/^\uFEFF/, ''))
  const { shots, fps } = book
  // Timed source books lack cropped vector bounds. Keep the input read-only
  // and use square placeholders for a motion-only smoke test in this mode.
  const ratios = book.ratios ?? Object.fromEntries(Object.keys(book.assets).map(id => [id, 1]))
  let first = 0
  for (const s of shots) {
    if (!s._seconds) {
      const lines = s.lines || []
      assert.ok(lines.every(l => Number.isFinite(l.at) && Number.isFinite(l.end)))
      const seconds = Math.max(s.duration || 0, (lines.at(-1)?.end || 0) + (s.tail ?? 0.4))
      s._seconds = Math.ceil(seconds * fps - 1e-8) / fps
      s._anchors = Object.fromEntries(lines.map(l => [l.id, l.at]))
      s._first = first
    }
    first += Math.round(s._seconds * fps)
  }
  assert.deepEqual(init({shots, fps, ratios}), {ok: true})
  let moving = 0, welded = 0, frames = 0, cards = 0
  const start = performance.now()
  for (const [i, s] of shots.entries()) {
    const poses = new Set()
    const count = Math.round(s._seconds * fps)
    const times = process.argv.includes('--all') ? Array.from({length: count}, (_, n) => n / fps)
      : [0, s._seconds * 0.25, s._seconds * 0.5, s._seconds * 0.75, (count - 1) / fps]
    for (const t of times) {
      const out = frame(i, t)
      const joints = out.cards.filter(c => c.joint && !c.front)
      if (joints.length) poses.add(JSON.stringify(joints.map(c => c.q)))
      welded += out.cards.filter(c => c.weld).length
      frames++
      cards += out.cards.length
    }
    if (poses.size > 1) moving++
  }
  console.log(JSON.stringify({shots: shots.length, timelineFrames: first, testedFrames: frames,
    movingJointShots: moving, welded, cards, ratios: book.ratios ? 'exported' : 'placeholder',
    elapsedMs: Math.round(performance.now() - start)}))
}
