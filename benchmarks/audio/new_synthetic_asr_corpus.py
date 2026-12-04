"""Generate short local speech fixtures with eSpeak NG and FFmpeg."""

import argparse
import json
from pathlib import Path
import subprocess
import tempfile
import wave

import numpy as np

SAMPLE_RATE = 16_000
CORPUS = [
    ("English", [("en-gb", "What time is it now?")]),
    ("English", [("en-gb", "Open the calculator.")]),
    ("English", [("en-gb", "Set a reminder for tomorrow morning.")]),
    ("English", [("en-gb", "Find my notes from today.")]),
    ("English", [("en-gb", "I need to check the weather.")]),
    ("English", [("en-gb", "Save this note for later.")]),
    ("Tamil", [("ta", "வணக்கம் இன்று என்ன செய்யலாம்")]),
    ("Tamil", [("ta", "எனக்கு ஒரு நினைவூட்டல் வேண்டும்")]),
    ("Tamil", [("ta", "நாளை காலை என்னை எழுப்பு")]),
    ("Tamil", [("ta", "கோப்பைக் கண்டுபிடிக்க உதவி செய்")]),
    ("Tamil", [("ta", "இந்த குறிப்பை சேமி")]),
    ("Tamil", [("ta", "இப்போது நேரம் என்ன")]),
    ("Tanglish", [("en-gb", "calculator"), ("ta", "திறந்து விடு")]),
    ("Tanglish", [("ta", "நாளைக்கு"), ("en-gb", "meeting"), ("ta", "நினைவூட்டல் வை")]),
    ("Tanglish", [("ta", "இன்று"), ("en-gb", "weather"), ("ta", "எப்படி இருக்கும்")]),
    ("Tanglish", [("ta", "என்"), ("en-gb", "notes"), ("ta", "எங்கே இருக்கு")]),
    ("Tanglish", [("ta", "இந்த"), ("en-gb", "file"), ("ta", "எங்கே இருக்கு")]),
    ("Tanglish", [("en-gb", "timer"), ("ta", "வை பிறகு"), ("en-gb", "music"), ("ta", "போடு")]),
]


def synthesize(espeak, ffmpeg, raw, language, text, rate):
    # UTF-8 on standard input avoids Windows command-line encoding differences.
    subprocess.run([*espeak, "-v", language, "-b", "1", "-s", str(rate), "-w", str(raw), "--stdin"],
                   input=text.encode("utf-8"), check=True, timeout=15)
    completed = subprocess.run(
        [ffmpeg, "-hide_banner", "-loglevel", "error", "-i", str(raw),
         "-ac", "1", "-ar", str(SAMPLE_RATE), "-f", "s16le", "-"],
        capture_output=True, check=True, timeout=15,
    )
    samples = np.frombuffer(completed.stdout, dtype="<i2")
    active = np.flatnonzero(np.abs(samples.astype(np.int32)) > 200)
    if not active.size:
        raise ValueError("Speech synthesizer produced a silent clip.")
    padding = SAMPLE_RATE // 100
    return samples[max(0, active[0] - padding):active[-1] + padding + 1]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--espeak", required=True)
    parser.add_argument("--espeak-data", type=Path, help="Directory that contains espeak-ng-data")
    parser.add_argument("--ffmpeg", default="ffmpeg")
    parser.add_argument("--output", required=True, type=Path)
    args = parser.parse_args()
    espeak = [args.espeak]
    if args.espeak_data:
        espeak.append(f"--path={args.espeak_data.resolve()}")
    args.output.mkdir(parents=True, exist_ok=True)
    manifest = []
    silence = np.zeros(SAMPLE_RATE // 8, dtype="<i2")
    join_padding = np.zeros(SAMPLE_RATE // 33, dtype="<i2")
    with tempfile.TemporaryDirectory(prefix="sana-asr-speech-") as folder:
        raw = Path(folder) / "segment.wav"
        for rate in (150, 190):
            for label, segments in CORPUS:
                generated = [silence]
                for language, text in segments:
                    segment = synthesize(espeak, args.ffmpeg, raw, language, text, rate)
                    generated.extend((segment, join_padding))
                generated.append(silence)
                name = f"asr-{len(manifest):02}.wav"
                with wave.open(str(args.output / name), "wb") as audio:
                    audio.setparams((1, 2, SAMPLE_RATE, 0, "NONE", "not compressed"))
                    audio.writeframes(np.concatenate(generated).tobytes())
                manifest.append({"file": name, "language": label, "rate": rate,
                                 "text": " ".join(text for _, text in segments)})
    (args.output / "manifest.json").write_text(
        json.dumps(manifest, ensure_ascii=False, indent=2) + "\n", encoding="utf-8",
    )
    print(f"Generated {len(manifest)} synthetic clips.")


if __name__ == "__main__":
    main()
