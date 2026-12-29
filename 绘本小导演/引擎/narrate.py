"""Generate continuous Mandarin narration with the local narrator presets."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import sys
import time
import wave
sys.path.insert(0,str(Path(__file__).resolve().parent))
from voice_profiles import BASE, STYLE

HOME = Path(os.environ.get('STORYBOOK_VOICE_HOME', Path.home()/'.cache/popup-storybook/vivian-v1')).expanduser()

MODEL = 'Qwen3-TTS-12Hz-1.7B-CustomVoice/cpu_int4'
VOICE = 'vivian'
SEED = 326
TEMPERATURE = .78

sys.path.insert(0, str(HOME / 'libs'))
try:
    import numpy as np
    import onnxruntime as ort
    from tokenizers import Tokenizer, models, pre_tokenizers
except ImportError as exc:
    raise SystemExit(f'Voice dependencies unavailable: {exc}. See references/vivian.md.') from exc


def pick(logits, rng, k, temperature):
    top = np.argpartition(logits, -k)[-k:]
    z = logits[top].astype('float64')
    p = np.exp((z-z.max()) / temperature)
    return int(rng.choice(top,p=p/p.sum()))


class Reader:
    def __init__(self, threads=6):
        cfgdir = HOME / 'qwen17/Qwen'
        self.cfg = json.loads((cfgdir / 'config.json').read_text(encoding='utf-8'))
        self.tc = self.cfg['talker_config']
        self.tok = Tokenizer(models.BPE.from_file(str(cfgdir/'vocab.json'),str(cfgdir/'merges.txt')))
        self.tok.pre_tokenizer = pre_tokenizers.ByteLevel(add_prefix_space=False)
        self.sessions = {}
        for part in ['text_embed','codec_embed','talker_cache','code_predictor','residual_embed','tok_decoder']:
            opt=ort.SessionOptions()
            opt.intra_op_num_threads = threads if part!='code_predictor' else min(threads,5)
            opt.add_session_config_entry('session.intra_op.allow_spinning','0')
            opt.log_severity_level=3
            providers=['CPUExecutionProvider']
            self.sessions[part]=ort.InferenceSession(str(HOME/'qwen17/onnx-community'/(part+'.onnx')),
                                                    sess_options=opt,providers=providers)

    def prompt(self, words, name, direction):
        c,t=self.cfg,self.tc
        text=lambda ids:self.sessions['text_embed'].run(None,{'text_ids':np.array([ids],np.int64)})[0]
        audio=lambda ids:self.sessions['codec_embed'].run(None,{'codec_ids':np.array([ids],np.int64)})[0]
        def tokens(line):
            return self.tok.encode(line).ids
        begin,end=c['im_start_token_id'],c['im_end_token_id']
        newline=tokens('\n')
        pieces=[]
        if direction:
            pieces.append(text([begin]+tokens('user\n')+tokens(direction)+[end]+newline))
        pieces.append(text([begin,c['assistant_token_id']]+newline))
        lang=[t['codec_think_id'],t['codec_think_bos_id'],t['codec_language_id']['chinese'],
              t['codec_think_eos_id'],t['spk_id'][name]]
        body=tokens(words)+[c['tts_eos_token_id']]
        pad=c['tts_pad_token_id']
        pieces.append(text([pad]*len(lang)+[c['tts_bos_token_id']]+body+[pad])+
                      audio(lang+[t['codec_pad_id']]*(1+len(body))+[t['codec_bos_id']]))
        return np.concatenate(pieces,axis=1),text([pad])

    def encode(self, words, name, direction, seed, temperature, maxframes):
        now=time.perf_counter()
        x,pad=self.prompt(words,name,direction)
        rng=np.random.default_rng(seed)
        decoder=self.sessions['talker_cache']
        state=[np.zeros((1,8,0,128),dtype=np.float32)]*(len(decoder.get_inputs())-3)
        keys=[v.name for v in decoder.get_inputs()]
        seq,seen=[],set()
        offset=0
        for n in range(maxframes):
            pos=np.tile(np.arange(offset,offset+x.shape[1],dtype=np.int64),(3,1,1))
            offset+=x.shape[1]
            attn=np.ones((1,offset),np.int64)
            logits,hidden,*state=decoder.run(None,dict(zip(keys,[x,pos,attn,*state])))
            scores=logits[0,-1].copy()
            stop=self.tc['codec_eos_token_id']
            eos=scores[stop]
            scores[-1024:]=-np.inf
            scores[stop]=eos
            if seen:
                prev=list(seen)
                s=scores[prev]
                scores[prev]=np.where(s>0,s/1.05,s*1.05)
            first=pick(scores,rng,40,temperature)
            if first==stop:
                if not seq:
                    raise RuntimeError("Empty performance")
                return np.concatenate(seq,axis=0)
            seen.add(first)
            ids=np.zeros((1,16),dtype=np.int64)
            ids[0,0]=first
            feed={'codec_ids':ids,'talker_hidden':hidden[:,-1,:]}
            for g in range(1,16):
                probs=self.sessions['code_predictor'].run(None,feed)[0]
                ids[0,g]=pick(probs[0,g-1],rng,45,.87)
            seq.append(ids)
            x=pad+self.sessions['residual_embed'].run(None,{'codec_ids':ids})[0][:,None]
            if (n+1)%25==0:
                print(name,'%.1fs / elapsed %.1fs'%((n+1)*.08,time.perf_counter()-now),flush=True)
        raise ValueError("Stopped before the end of the utterance")

    def waveform(self, codes):
        # The decoder consumes 25 frames. Carry left context across joins and
        # overlap only audio decoded from the very same speech frames.
        step,window,hop=1920,25,17
        count=len(codes)
        out=np.zeros(count*step,np.float32)
        for start in range(0,count,hop):
            stop=min(count,start+window)
            block=codes[start:stop]
            block=np.pad(block,((0,window-len(block)),(0,0)),mode='edge')
            wave2=self.sessions['tok_decoder'].run(None,{'audio_codes':block[None]})[0].reshape(-1)
            size=(stop-start)*step
            dst=out[start*step:stop*step]
            if start:
                n=min((window-hop)*step,size)
                ramp=np.clip(np.arange(n)/(n-1)*3-1,0,1)
                w=.5-.5*np.cos(np.pi*ramp)
                dst[:n]=dst[:n]*(1-w)+wave2[:n]*w
                dst[n:]=wave2[n:size]
            else:
                dst[:]=wave2[:size]
            if stop==count:
                break
        return out


def plan(job):
    rows = job['takes']
    if not isinstance(rows, list) or not rows:
        raise ValueError('Expected a nonempty list of takes')
    seen = set()
    for row in rows:
        name = row['id']
        if not re.fullmatch(r'[\w-]{1,96}', name) or name.casefold() in seen:
            raise ValueError(f'Invalid or duplicate take id: {name}')
        seen.add(name.casefold())
        voice=row.get('voice',job.get('voice',VOICE)).lower()
        if voice not in BASE:raise ValueError('Unknown local voice')
        style=row.get('style',job.get('style',BASE[voice][4]))
        text = row['text'].strip()
        if not text:
            raise ValueError(f'Empty text: {name}')
        direction = row.get('direction', job.get('direction', '')).strip()
        if not direction.startswith(style):
            direction = style + direction
        seed = int(row.get('seed', SEED))
        temp = float(row.get('temperature', TEMPERATURE))
        if seed < 0 or not 0 < temp <= 2:
            raise ValueError(f'Invalid seed or temperature: {name}')
        yield dict(id=name, model=MODEL, voice=voice, text=text, direction=direction,
                   seed=seed, temperature=temp)


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('job', type=Path, help='JSON with takes containing id, text and optional direction')
    parser.add_argument('--take', help='Only render this take id')
    parser.add_argument('--threads', type=int, default=6)
    args = parser.parse_args()
    rows = list(plan(json.loads(args.job.read_text(encoding='utf-8-sig'))))
    if args.take:
        rows = [row for row in rows if row['id'] == args.take]
        if not rows:
            parser.error(f'Unknown take: {args.take}')
    pending = []
    for row in rows:
        target = args.job.parent / (row['id'] + '.wav')
        meta = target.with_suffix('.voice.json')
        if target.exists() or meta.exists():
            if target.is_file() and meta.is_file():
                prior = json.loads(meta.read_text(encoding='utf-8'))
                if prior.get('take') == row and prior.get('sha256') == digest(target):
                    print('Reusing audio:', target, flush=True)
                    continue
            parser.error(f'Existing recording or settings differ: {target}. Use a new take id.')
        pending.append((row, target, meta))
    if not pending:
        return
    if not (HOME/'qwen17/Qwen/config.json').is_file():
        parser.error(f'No voice model under {HOME}. See references/vivian.md.')
    print('Local TTS |', MODEL, '|', HOME, flush=True)
    reader = Reader(args.threads)
    for row, target, meta in pending:
        print('Recording', target, flush=True)
        codes = reader.encode(row['text'], row['voice'], row['direction'], row['seed'], row['temperature'], 540)
        pcm = reader.waveform(codes)
        if not np.isfinite(pcm).all() or np.max(np.abs(pcm)) < .001:
            raise ValueError(f'Invalid audio: {target}')
        pcm *= .89 / np.max(np.abs(pcm))
        with target.open('xb') as raw, wave.open(raw, 'wb') as out:
            out.setparams((1, 2, 24000, 0, 'NONE', 'NONE'))
            out.writeframes((pcm*32767).astype('<i2').tobytes())
        info = dict(take=row, seconds=len(pcm)/24000, sha256=digest(target))
        with meta.open('x', encoding='utf-8') as f:
            json.dump(info, f, indent=2, ensure_ascii=False)
        print(target, info['seconds'], 's', flush=True)


if __name__ == '__main__':
    main()
