"""Verify the pinned preset voice locally. Only --fetch contacts the model host."""
import argparse
import hashlib
import os
from pathlib import Path
from tempfile import NamedTemporaryFile
from urllib.request import urlopen

BASE = Path(os.environ.get('STORYBOOK_VOICE_HOME', Path.home()/'.cache/popup-storybook/vivian-v1')).expanduser()
PIN = {
    "Qwen": {
        "source": "https://huggingface.co/Qwen/Qwen3-TTS-12Hz-1.7B-CustomVoice/resolve/0c0e3051f131929182e2c023b9537f8b1c68adfe/",
        "files": {
            "config.json": "17a07f527a1c25ea30b4e023a184482a23d3e279d697b1dc81b1bde498d29cf9",
            "generation_config.json": "f1b90b4513f3b34c62851049e2492d7b4c5940daf1276f89c82b8ef04127f3aa",
            "merges.txt": "599bab54075088774b1733fde865d5bd747cbcc7a547c5bc12610e874e26f5e3",
            "tokenizer_config.json": "dc3c31c3bdaedd5016382bb3cbe07323026775ad51f5a4fb564505992ae4a670",
            "vocab.json": "ca10d7e9fb3ed18575dd1e277a2579c16d108e32f27439684afa0e10b1440910"
        }
    },
    "onnx-community": {
        "source": "https://huggingface.co/onnx-community/Qwen3-TTS-12Hz-1.7B-CustomVoice/resolve/b7c9117ef8ef762236b304723fd1980ee4369cf8/cpu_int4/",
        "files": {
            "code_predictor.onnx": "5f134a8cdb4b68fceca2791d7cde3584dd1a5692a3ce8fb4c9d9f644a67ffec1",
            "codec_embed.onnx": "c268d24060a87ad790cbd56206a7eac2b9c6878d3cb11ac518997e84b51669d2",
            "manifest.json": "2ac606d0d464ba149ebdb697ef64a4a45a52282e4d1240125d068a93ca6857c1",
            "residual_embed.onnx": "e21df5b0160784e642910d2038931da782d56c234b8ad5da50f2f3d647e4960d",
            "talker_cache.onnx": "fa3de5daa36a7a1b9859b02f1536fda37d3f2479caba23930ec754d3009ef5bc",
            "text_embed.onnx": "7af915442cfb3912fd9d66ed0881a45f9d35c559b34f016cfb113f073e459942",
            "tok_decoder.onnx": "8ec10051735029f6e08b04834128c9108428885c39384f443e49a6790ccb129f"
        }
    }
}


def matches(path, checksum):
    if not path.is_file():
        return False
    h = hashlib.sha256()
    with path.open('rb') as src:
        while data := src.read(1024*1024):
            h.update(data)
    return h.hexdigest() == checksum


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--fetch', action='store_true', help='Download missing weights (1.74 GB for a fresh cache)')
    args = parser.parse_args()
    for group, entry in PIN.items():
        for name, checksum in entry['files'].items():
            dst = BASE / 'qwen17' / group / name
            if not matches(dst, checksum):
                if dst.exists():
                    raise SystemExit(f'Unexpected contents at {dst}. Preserve it and use a fresh cache.')
                if not args.fetch:
                    raise SystemExit(f'Missing {dst}. Pass --fetch to download the model.')
                dst.parent.mkdir(parents=True, exist_ok=True)
                with NamedTemporaryFile(dir=dst.parent, delete=False) as f:
                    tmp = Path(f.name)
                try:
                    with urlopen(entry['source']+name, timeout=90) as src, tmp.open('wb') as stream:
                        while data := src.read(1024*1024):
                            stream.write(data)
                    if not matches(tmp, checksum):
                        raise ValueError(f'Download verification failed: {name}')
                    tmp.replace(dst)
                finally:
                    tmp.unlink(missing_ok=True)
            print('Verified', name, flush=True)


if __name__ == '__main__':
    main()
