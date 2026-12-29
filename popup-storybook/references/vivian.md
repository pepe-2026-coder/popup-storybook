# Vivian 普通话讲述

在普通话立体绘本里直接用 B 款 Vivian。沿用已选定的 Qwen3-TTS-12Hz-1.7B-CustomVoice 预设 `vivian`、CPU int4、种子 326、采样温度 0.78。每段自动加上“用标准普通话，像妈妈在床边轻声给孩子讲故事，语气温柔亲切，语速稍慢，自然连贯。” 无需采集录音或创建音色。配音时文本留在本机。

## 录制

将以下格式的 UTF-8 文件写入故事目录下的 `sound/Vivian/takes.json`。用完整的自然段，保留引号和标点。可选的 `direction` 只补充当前段落的表演，避免把某个故事的人名或情绪带到下一段。

```json
{
  "takes": [
    {"id":"01-key","text":"城堡里，连一盏灯都没有。她举起了那把小钥匙。“灯亮啦！”","direction":"开头放轻，最后一句带着惊喜。"}
  ]
}
```

```powershell
$run = Join-Path $HOME '.codex/skills/popup-storybook/scripts/run.ps1'
powershell.exe -NoProfile -ExecutionPolicy RemoteSigned -File $run --narrate story/sound/Vivian/takes.json
```

录音和参数写在同目录的 `01-key.wav` 与 `01-key.voice.json` 中。单声道 24 kHz。追加 `--take 01-key` 可只录一段。相同参数和音频会复用。改词、补录或换表演使用新 ID，保留原始录音。优先选择能在约 10 至 20 秒内说完的段落，单段超过 43 秒未结束时拆成两个意群重录。

## 剪辑

- 逐段回听，检查字音、轻声、换气和句尾。结尾收得急时连下一句一起录，剪在完整停顿中。过长的静音只在工作副本中缩短，不在每个字幕处硬切。保留自然气口，单独调低突出的吸气或尖叫声。
- 根据实际语音而非字数标出每一句的开始和结束。用 [工程格式](format.md) 的 `narration` 拼接多段或放入编辑好的整轨。字幕行使用 `id/text/speaker/at/end`。明确无声文字才用 `captionOnly`。先核对每句都听得到，特别是结尾，再做两版画面。
- 已认可的混音参考为旁白 `db:-0.5`、器乐 `db:-23` 与 `duck:6`、轻铃约 -35.5 dB、翻页约 -33 dB。按实际素材微调。角色对白靠语气区分，说话人姓名只作字幕资料。

## 换电脑或修复缓存

当前机器缓存位于 `~/.cache/popup-storybook/vivian-v1`，可用环境变量 `STORYBOOK_VOICE_HOME` 改位置。先运行 `python scripts/voice_model.py` 检查本地文件。音色资源缺失时明确说明，保留已确认的音轨，勿自动改成系统朗读。可在相同平台和 Python 版本间移植缓存。压缩包不含模型。

新机器上使用与渲染一致的 Python，参考版本 3.12。仅在需要配置新电脑且可下载依赖时，在技能目录用该 Python 执行下列命令。最后一条从指定版本的 Qwen 和 onnx-community 仓库下载约 1.74 GB 的模型数据并逐文件校验。正常讲述不会触发下载。

```powershell
python -m pip install numpy==2.3.5 onnxruntime==1.29.0 tokenizers==0.23.3
python scripts/voice_model.py --fetch
```
